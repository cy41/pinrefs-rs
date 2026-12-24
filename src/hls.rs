//! 从公开 HLS 清单确认由一个完整文件承载的视频流。
use crate::model::{MAX_VIDEO, playlist, video};
use anyhow::Result;
use std::{collections::HashMap, str::FromStr};

#[derive(Debug, PartialEq, Eq)]
pub struct Stream {
    pub url: String,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
}

pub fn resolve(
    master: &str,
    get: &mut dyn FnMut(&str) -> Result<String>,
) -> Result<Option<Stream>> {
    if !playlist(master) {
        return Ok(None);
    }
    let Some(variant) = best_variant(master, &get(master)?) else {
        return Ok(None);
    };
    let media = get(&variant.url)?;
    Ok(file_range(&variant.url, &media).map(|(url, bytes)| Stream {
        url,
        width: variant.width,
        height: variant.height,
        bytes,
    }))
}

fn entries(text: &str) -> Option<impl DoubleEndedIterator<Item = &str>> {
    let mut lines = text.lines();
    (lines.next()? == "#EXTM3U").then(|| {
        lines
            .filter(|line| !line.is_empty() && (!line.starts_with('#') || line.starts_with("#EXT")))
    })
}

fn reference(base: &str, uri: &str, valid: fn(&str) -> bool) -> Option<String> {
    if valid(uri) {
        return Some(uri.to_owned());
    }
    if uri.contains('/') {
        return None;
    }
    let (directory, _) = base.rsplit_once('/')?;
    let url = format!("{directory}/{uri}");
    valid(&url).then_some(url)
}

fn attributes(mut text: &str) -> Option<HashMap<&str, &str>> {
    let mut attributes = HashMap::new();
    loop {
        let (name, rest) = text.split_once('=')?;
        if name.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-')
        {
            return None;
        }
        let end = match rest.strip_prefix('"') {
            Some(quoted) => quoted.find('"')? + 2,
            None => rest.find(',').unwrap_or(rest.len()),
        };
        let (value, tail) = rest.split_at(end);
        if value.is_empty()
            || (!value.starts_with('"') && value.contains(|c: char| c == '"' || c.is_whitespace()))
            || attributes.insert(name, value).is_some()
        {
            return None;
        }
        if tail.is_empty() {
            return Some(attributes);
        }
        text = tail.strip_prefix(',')?;
    }
}

fn unquote(value: &str) -> Option<&str> {
    value.strip_prefix('"')?.strip_suffix('"')
}

fn decimal<T: FromStr>(text: &str) -> Option<T> {
    text.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| text.parse().ok())?
}

struct Variant {
    url: String,
    width: u32,
    height: u32,
    bandwidth: u64,
}

impl Variant {
    fn score(&self) -> (u64, u64) {
        (
            u64::from(self.width) * u64::from(self.height),
            self.bandwidth,
        )
    }
}

fn avc(codec: &str) -> bool {
    match codec.split_once('.') {
        Some((name, profile)) => {
            matches!(name, "avc1" | "avc3")
                && profile.len() == 6
                && profile.bytes().all(|b| b.is_ascii_hexdigit())
        }
        None => matches!(codec, "avc1" | "avc3"),
    }
}

fn variant(base: &str, data: &str, uri: &str) -> Option<Variant> {
    let attrs = attributes(data)?;
    let (width, height) = attrs.get("RESOLUTION")?.split_once('x')?;
    let stream = Variant {
        url: reference(base, uri, playlist)?,
        width: decimal(width)?,
        height: decimal(height)?,
        bandwidth: decimal(attrs.get("BANDWIDTH")?)?,
    };
    ((1..=60_000_000).contains(&stream.score().0)
        && stream.bandwidth > 0
        && unquote(attrs.get("CODECS")?)?.split(',').any(avc))
    .then_some(stream)
}

fn best_variant(base: &str, text: &str) -> Option<Variant> {
    let mut lines = entries(text)?;
    let mut best: Option<Variant> = None;
    while let Some(line) = lines.next() {
        let (tag, value) = line.split_once(':').unwrap_or((line, ""));
        match tag {
            "#EXT-X-STREAM-INF" => {
                let uri = lines.next()?;
                if uri.starts_with('#') {
                    return None;
                }
                if let Some(candidate) = variant(base, value, uri)
                    && best
                        .as_ref()
                        .is_none_or(|best| candidate.score() > best.score())
                {
                    best = Some(candidate);
                }
            }
            "#EXT-X-VERSION"
            | "#EXT-X-INDEPENDENT-SEGMENTS"
            | "#EXT-X-MEDIA"
            | "#EXT-X-I-FRAME-STREAM-INF"
            | "#EXT-X-SESSION-DATA"
            | "#EXT-X-START" => {}
            _ => return None,
        }
    }
    best
}

fn byte_range(value: &str, previous_end: Option<u64>) -> Option<(u64, u64)> {
    let (bytes, offset) = match value.split_once('@') {
        Some((bytes, offset)) => (bytes, decimal(offset)?),
        None => (value, previous_end?),
    };
    let bytes: u64 = decimal(bytes)?;
    let end = offset.checked_add(bytes)?;
    (bytes > 0 && end <= MAX_VIDEO).then_some((offset, end))
}

fn file_range(base: &str, text: &str) -> Option<(String, u64)> {
    let mut lines = entries(text)?;
    if lines.next_back()? != "#EXT-X-ENDLIST" {
        return None;
    }
    let mut init = None;
    let mut previous_end = None;
    let mut range = None;
    let mut segment = false;
    let mut vod = false;
    for line in lines {
        let (tag, value) = line.split_once(':').unwrap_or((line, ""));
        match tag {
            "#EXT-X-MAP" if init.is_none() => {
                let attrs = attributes(value)?;
                let uri = reference(base, unquote(attrs.get("URI")?)?, video)?;
                let (offset, end) = byte_range(unquote(attrs.get("BYTERANGE")?)?, None)?;
                if offset != 0 {
                    return None;
                }
                init = Some((uri, end));
            }
            "#EXTINF" if !segment => {
                let duration = value
                    .split_once(',')
                    .map_or(value, |(duration, _)| duration);
                let duration: f64 = duration.parse().ok()?;
                if !duration.is_finite() || duration <= 0.0 {
                    return None;
                }
                segment = true;
            }
            "#EXT-X-BYTERANGE" if range.is_none() => {
                range = Some(byte_range(value, previous_end)?);
            }
            "#EXT-X-PLAYLIST-TYPE" if value == "VOD" && !vod => vod = true,
            "#EXT-X-KEY" if value == "METHOD=NONE" => {}
            "#EXT-X-VERSION"
            | "#EXT-X-INDEPENDENT-SEGMENTS"
            | "#EXT-X-TARGETDURATION"
            | "#EXT-X-MEDIA-SEQUENCE"
            | "#EXT-X-PROGRAM-DATE-TIME"
            | "#EXT-X-DATERANGE"
            | "#EXT-X-START" => {}
            _ if !line.starts_with('#') => {
                let (url, init_end) = init.as_ref()?;
                let (offset, end) = range.take()?;
                // 初始化段后可能有文件索引，媒体段之间必须连续。
                if !segment
                    || previous_end.map_or(offset < *init_end, |previous| offset != previous)
                    || reference(base, line, video).as_ref()? != url
                {
                    return None;
                }
                previous_end = Some(end);
                segment = false;
            }
            _ => return None,
        }
    }
    let (url, _) = init?;
    (!segment && range.is_none()).then_some((url, previous_end?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MASTER: &str = "https://v1.pinimg.com/videos/test/master.m3u8";
    const VARIANT: &str = "https://v1.pinimg.com/videos/test/best.m3u8";
    const FILE: &str = "https://v1.pinimg.com/videos/test/video.cmfv";
    const PLAYLIST: &str = "#EXTM3U\n\
#EXT-X-VERSION:6\n\
#EXT-X-PLAYLIST-TYPE:VOD\n\
#EXT-X-MAP:URI=\"video.cmfv\",BYTERANGE=\"100@0\"\n\
#EXTINF:2\n\
#EXT-X-BYTERANGE:200@125\n\
video.cmfv\n\
#EXTINF:0.5,\n\
#EXT-X-BYTERANGE:25\n\
https://v1.pinimg.com/videos/test/video.cmfv\n\
#EXT-X-ENDLIST\n";

    #[test]
    fn chooses_by_pixels_then_bandwidth_and_ignores_external_audio() {
        let master = "#EXTM3U\n\
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"sound\",URI=\"separate.m3u8\"\n\
#EXT-X-STREAM-INF:RESOLUTION=1280x720,BANDWIDTH=3000,CODECS=\"avc1.64001f\"\n\
smaller.m3u8\n\
#EXT-X-STREAM-INF:RESOLUTION=1920x1080,BANDWIDTH=1500,CODECS=\"avc1.64001f\"\n\
lower-rate.m3u8\n\
#EXT-X-STREAM-INF:RESOLUTION=3840x2160,BANDWIDTH=5000,CODECS=\"hvc1.1.6.L93.B0\"\n\
unsupported-codec.m3u8\n\
#EXT-X-STREAM-INF:RESOLUTION=3840x2160,BANDWIDTH=5000,CODECS=\"avc1.64001f\"\n\
https://example.com/outside.m3u8\n\
#EXT-X-STREAM-INF:RESOLUTION=1920x1080,BANDWIDTH=2000,CODECS=\"avc1.64001f,mp4a.40.2\",AUDIO=\"sound\"\n\
best.m3u8\n";
        let mut requested = Vec::new();
        let stream = resolve(MASTER, &mut |url| {
            requested.push(url.to_owned());
            match url {
                MASTER => Ok(master.to_owned()),
                VARIANT => Ok(PLAYLIST.replace('\n', "\r\n")),
                _ => panic!("不应请求 {url}"),
            }
        })
        .unwrap();
        assert_eq!(requested, [MASTER, VARIANT]);
        assert_eq!(
            stream,
            Some(Stream {
                url: FILE.to_owned(),
                width: 1920,
                height: 1080,
                bytes: 350,
            })
        );
    }

    #[test]
    fn rejects_incomplete_or_unsupported_media() {
        for (from, to) in [
            ("#EXT-X-ENDLIST", ""),
            ("#EXT-X-ENDLIST", "#EXT-X-ENDLIST\n#EXTINF:2"),
            ("TYPE:VOD", "TYPE:EVENT"),
            (
                "#EXTINF:2",
                "#EXT-X-KEY:METHOD=AES-128,URI=\"key\"\n#EXTINF:2",
            ),
            ("#EXTINF:2", "#EXT-X-GAP\n#EXTINF:2"),
            ("#EXTINF:0.5,", ""),
            ("video.cmfv\n", "other.cmfv\n"),
            ("URI=\"video.cmfv\"", "URI=\"../video.cmfv\""),
            ("100@0", "100@1"),
            ("200@125", "200"),
            ("200@125", "200@99"),
            ("200@125", "200@18446744073709551615"),
            ("200@125", "134217728@125"),
            ("BYTERANGE:25", "BYTERANGE:25@326"),
        ] {
            assert!(
                file_range(VARIANT, &PLAYLIST.replacen(from, to, 1)).is_none(),
                "{to}"
            );
        }
    }

    #[test]
    fn rejects_untrusted_urls_and_propagates_the_request_error() {
        let mut never = |url: &str| panic!("不应请求 {url}");
        assert!(
            resolve("https://example.com/a.m3u8", &mut never)
                .unwrap()
                .is_none()
        );
        for uri in [
            "../best.m3u8",
            "sub/best.m3u8",
            "best.m3u8?x",
            "//v1.pinimg.com/videos/test/best.m3u8",
        ] {
            assert!(reference(MASTER, uri, playlist).is_none(), "{uri}");
        }

        let master = "#EXTM3U\n#EXT-X-STREAM-INF:RESOLUTION=1280x720,BANDWIDTH=3000,CODECS=\"avc1.64001f\"\nbest.m3u8\n";
        let mut requested = Vec::new();
        let err = resolve(MASTER, &mut |url| {
            requested.push(url.to_owned());
            if url == MASTER {
                return Ok(master.to_owned());
            }
            anyhow::bail!("HTTP 429");
        })
        .unwrap_err();
        assert_eq!(requested, [MASTER, VARIANT]);
        assert_eq!(err.to_string(), "HTTP 429");
    }
}
