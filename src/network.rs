//! 页面与媒体分开连接，访客会话只活到本次命令结束。
use crate::model::{MAX_IMAGE, MAX_VIDEO, original, playlist, video};
use anyhow::{Result, ensure};
use std::{fmt, sync::LazyLock, time::Duration};
use ureq::{Agent, Body, http::Response};

fn client() -> Agent {
    Agent::config_builder()
        .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15")
        .max_redirects(0).https_only(true).http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(8)))
        .timeout_global(Some(Duration::from_secs(35))).build().into()
}

static SITE: LazyLock<Agent> = LazyLock::new(client);
static CDN: LazyLock<Agent> = LazyLock::new(client);

#[derive(Debug)]
pub struct NetworkError {
    pub status: Option<u16>,
    pub reason: &'static str,
}

impl fmt::Display for NetworkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.reason)?;
        if let Some(code) = self.status {
            write!(f, " (HTTP {code})")?;
        }
        Ok(())
    }
}
impl std::error::Error for NetworkError {}

fn transfer(e: ureq::Error) -> NetworkError {
    let reason = match e {
        ureq::Error::BodyExceedsLimit(_) => "The response exceeds the size limit",
        ureq::Error::Timeout(_) => "The request timed out",
        ureq::Error::HostNotFound => "Could not resolve the hostname",
        ureq::Error::Rustls(_) | ureq::Error::Tls(_) => "Could not establish a TLS connection",
        _ => "The network request failed or the transfer was interrupted",
    };
    NetworkError {
        status: None,
        reason,
    }
}

fn request(
    mut send: impl FnMut() -> std::result::Result<Response<Body>, ureq::Error>,
    pause: impl Fn(),
) -> Result<Response<Body>> {
    for attempt in 0..2 {
        match send() {
            Ok(r) => {
                let code = r.status().as_u16();
                if code == 200 {
                    return Ok(r);
                }
                if attempt > 0 || !matches!(code, 502..=504) {
                    let reason = match code {
                        401 | 403 => "The server denied access. No further requests were sent",
                        429 => {
                            "The server is rate-limiting requests. No further requests were sent"
                        }
                        _ => "The server returned an unexpected response",
                    };
                    return Err(NetworkError {
                        status: Some(code),
                        reason,
                    }
                    .into());
                }
            }
            Err(e)
                if attempt == 0
                    && matches!(
                        e,
                        ureq::Error::Timeout(_)
                            | ureq::Error::Io(_)
                            | ureq::Error::ConnectionFailed
                    ) => {}
            Err(e) => return Err(transfer(e).into()),
        }
        pause();
    }
    unreachable!()
}

fn backoff() {
    std::thread::sleep(Duration::from_millis(800));
}

pub fn get_text(url: &str) -> Result<String> {
    if playlist(url) {
        let mut response = request(|| CDN.get(url).call(), backoff)?;
        return Ok(response
            .body_mut()
            .with_config()
            .limit(256 * 1024)
            .read_to_string()
            .map_err(transfer)?);
    }
    ensure!(
        url.starts_with("https://www.pinterest.com/") && !url.contains('\\'),
        "Expected a public Pinterest page URL"
    );
    let mut response = request(
        || {
            let mut r = SITE.get(url);
            if url.starts_with("https://www.pinterest.com/resource/") {
                r = r
                    .header("x-pinterest-pws-handler", "www/pin/[id].js")
                    .header("accept", "application/json");
            }
            r.call()
        },
        backoff,
    )?;
    Ok(response
        .body_mut()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_to_string()
        .map_err(transfer)?)
}

pub fn fetch(src: &str) -> Result<Vec<u8>> {
    let is_video = video(src);
    ensure!(is_video || original(src), "Expected a Pinterest media URL");
    let mut r = request(|| CDN.get(src).call(), backoff)?;
    let mime = r
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim();
    let limit = if is_video {
        ensure!(
            mime.eq_ignore_ascii_case("video/mp4"),
            "The server did not return an MP4 video"
        );
        MAX_VIDEO
    } else {
        ensure!(
            mime.to_ascii_lowercase().starts_with("image/"),
            "The server did not return an image"
        );
        MAX_IMAGE
    };
    Ok(r.body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(transfer)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn response(code: u16) -> std::result::Result<Response<Body>, ureq::Error> {
        Ok(Response::builder()
            .status(code)
            .body(Body::builder().data([]))
            .unwrap())
    }
    #[test]
    fn no_redirect_or_denied_retry() {
        for code in [302, 401, 403, 404, 429] {
            let err = request(
                || response(code),
                || panic!("This response must not trigger a retry"),
            )
            .unwrap_err();
            assert_eq!(
                err.downcast_ref::<NetworkError>().unwrap().status,
                Some(code)
            );
        }
    }
    #[test]
    fn retry_budget() {
        let mut n = 0;
        let r = request(
            || {
                n += 1;
                response(if n == 1 { 503 } else { 200 })
            },
            || {},
        )
        .unwrap();
        assert_eq!(r.status(), 200);
        assert_eq!(n, 2);
        let mut calls = 0;
        assert!(
            request(
                || {
                    calls += 1;
                    Err(ureq::Error::ConnectionFailed)
                },
                || {}
            )
            .is_err()
        );
        assert_eq!(calls, 2);
    }
    #[test]
    fn refuses_other_hosts() {
        assert!(get_text("https://www.pinterest.com.example.org/").is_err());
        assert!(fetch("https://localhost/a.jpg").is_err());
    }
}
