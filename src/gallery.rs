//! 把已下载的 Pinterest 图片、动图和视频渲染为离线图集。

use std::cmp::Ordering;

use anyhow::{Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use url::{Host, Url};

use crate::model::Item;

const STYLE: &str = include_str!("../assets/gallery.css");
const SCRIPT: &str = include_str!("../assets/gallery.js");
const SHAPES: [(&str, &str); 3] = [
    ("portrait", "Portrait"),
    ("landscape", "Landscape"),
    ("square", "Square"),
];

fn escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#x27;"),
            other => escaped.push(other),
        }
    }
    escaped
}

fn local_file_extension(path: &str) -> Option<&str> {
    let (hash, extension) = path
        .strip_prefix("images/")
        .and_then(|name| name.split_once('.'))?;
    (hash.len() == 64
        && hash
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')))
    .then_some(extension)
}

fn valid_domain(domain: &str) -> bool {
    domain.split('.').all(|label| {
        (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    })
}

fn web_url(value: &str) -> Option<(Url, &str)> {
    if value
        .bytes()
        .any(|byte| byte <= b' ' || matches!(byte, 127 | b'\\'))
    {
        return None;
    }

    let (scheme, remainder) = value.split_once("://")?;
    let (authority, suffix) =
        remainder.split_at(remainder.find(['/', '?', '#']).unwrap_or(remainder.len()));
    if authority.is_empty() || authority.contains(['@', '%']) {
        return None;
    }

    let mut url = Url::parse(value).ok()?;
    if !matches!(url.scheme(), "http" | "https") || !scheme.eq_ignore_ascii_case(url.scheme()) {
        return None;
    }
    if let Host::Domain(domain) = url.host()? {
        let host = domain.trim_end_matches('.');
        if !valid_domain(host) {
            return None;
        }
        if host.len() != domain.len() {
            let host = host.to_owned();
            url.set_host(Some(&host)).ok()?;
        }
    }

    // Pin 路径必须原样匹配，不能把解析器规范化过的路径当成有效输入。
    let path = suffix.split(['?', '#']).next().unwrap_or_default();
    Some((url, path))
}

fn pin_url(value: &str) -> Option<String> {
    let (url, path) = web_url(value)?;
    if url.scheme() != "https"
        || !matches!(url.host_str(), Some("pinterest.com" | "www.pinterest.com"))
        || url.port().is_some()
    {
        return None;
    }
    let id = path.strip_prefix("/pin/")?;
    let id = id.strip_suffix('/').unwrap_or(id);
    if !(1..=180).contains(&id.len())
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return None;
    }
    Some(format!("https://www.pinterest.com/pin/{id}/"))
}

fn link(url: &str, label: &str) -> String {
    let url = escape(url);
    let label = escape(label);
    format!(r#"<a href="{url}" target="_blank" rel="noreferrer noopener">{label}</a>"#)
}

fn first_text<'a>(values: &[&'a str]) -> &'a str {
    values
        .iter()
        .copied()
        .find(|value| !value.is_empty())
        .unwrap_or_default()
}

fn card(item: &Item) -> Result<(&'static str, String)> {
    let path = &item.file;
    let video = item.kind == "video";
    let extension = local_file_extension(path);
    if video {
        ensure!(
            extension == Some("mp4"),
            "Video files must be MP4s named by their SHA-256 hash under images/"
        );
    } else {
        ensure!(
            matches!(extension, Some("gif" | "jpg" | "jpeg" | "png" | "webp")),
            "Image files must be named by their SHA-256 hash under images/"
        );
    }
    let (width, height) = (item.width, item.height);
    ensure!(
        width > 0 && height > 0,
        "Image dimensions must be positive integers"
    );

    let shape = match width.cmp(&height) {
        Ordering::Less => "portrait",
        Ordering::Greater => "landscape",
        Ordering::Equal => "square",
    };
    let title = escape(first_text(&[
        &item.caption,
        &item.title,
        &item.alt,
        &item.pinner,
        "Untitled",
    ]));
    let alt = escape(first_text(&[&item.caption, &item.alt, &item.title]));
    let mut links = link(path, "Original");
    if let Some(pin) = pin_url(&item.pin_url) {
        links.push_str(&link(&pin, "Pin"));
    }
    if let Some((source, _)) = web_url(&item.link) {
        let host = source.host_str().unwrap_or_default();
        links.push_str(&link(
            source.as_str(),
            host.strip_prefix("www.").unwrap_or(host),
        ));
    }
    let (action, preview) = if video {
        (
            "Play video",
            format!(
                r#"<video src="{path}#t=0.001" width="{width}" height="{height}" preload="metadata" muted playsinline aria-hidden="true"></video>"#
            ),
        )
    } else {
        (
            "Enlarge image",
            format!(
                r#"<img src="{path}" width="{width}" height="{height}" alt="{alt}" loading="lazy" decoding="async">"#
            ),
        )
    };
    let badge = match item.kind.as_str() {
        "video" => r#"<span class="cover-label video-label">Video</span>"#,
        "video_cover" => r#"<span class="cover-label">Video cover</span>"#,
        kind if kind == "animation" || item.frames.is_some_and(|frames| frames > 1) => {
            r#"<span class="cover-label">Animation</span>"#
        }
        _ => "",
    };

    Ok((
        shape,
        format!(
            r#"<article class="card" data-shape="{shape}">
  <button class="image-button" type="button" aria-label="{action} · {title}">
    {preview}{badge}
  </button>
  <div class="card-details">
    <h2 class="card-title" title="{title}">{title}</h2>
    <span class="dimensions">{width} × {height}</span>
    <div class="card-links">{links}</div>
  </div>
</article>"#
        ),
    ))
}

fn filters(cards: &[(&str, String)]) -> String {
    let options = SHAPES
        .iter()
        .filter(|(key, _)| cards.iter().any(|(shape, _)| shape == key));
    if options.clone().take(2).count() < 2 {
        return String::new();
    }

    let mut filters = String::from(concat!(
        r#"<div class="filters" role="group" aria-label="Orientation">"#,
        r#"<button type="button" data-shape="all" aria-pressed="true">All</button>"#,
    ));
    for (key, label) in options {
        filters.push_str(&format!(
            r#"<button type="button" data-shape="{key}" aria-pressed="false">{label}</button>"#
        ));
    }
    filters.push_str("</div>");
    filters
}

fn csp_hash(content: &str) -> String {
    format!(
        "'sha256-{}'",
        STANDARD.encode(Sha256::digest(content.as_bytes()))
    )
}

/// 生成独立 HTML，媒体文件相对于 HTML 放在 images/ 目录。
pub fn render(title: &str, items: &[&Item]) -> Result<String> {
    let cards = items
        .iter()
        .map(|item| card(item))
        .collect::<Result<Vec<_>>>()?;
    let filters = filters(&cards);
    let heading = escape(title);
    let count = cards.len();
    let count_unit = if items.iter().any(|item| item.kind == "video") {
        "reference"
    } else {
        "image"
    };
    let plural = if count == 1 { "" } else { "s" };
    let contents = cards
        .into_iter()
        .map(|(_, html)| html)
        .collect::<Vec<_>>()
        .join("\n");
    let empty = if count == 0 {
        r#"<p class="empty">No images yet</p>"#
    } else {
        ""
    };
    let style_hash = csp_hash(STYLE);
    let script_hash = csp_hash(SCRIPT);

    Ok(format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="referrer" content="no-referrer">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; base-uri 'none'; form-action 'none'; img-src 'self' file: data:; media-src 'self' file:; style-src {style_hash}; script-src {script_hash}">
<link rel="icon" href="data:,">
<title>{heading} · Pinterest Design References</title>
<style>{STYLE}</style>
</head>
<body>
<main class="page">
  <header class="page-header">
    <div>
      <p class="eyebrow"><span>PINTEREST</span> / Design references</p>
      <h1>{heading}</h1>
    </div>
    <div class="header-tools" data-count-unit="{count_unit}">
      <p class="count" role="status">{count} {count_unit}{plural}</p>
      {filters}
    </div>
  </header>
  <div class="gallery">
{contents}
  </div>
  {empty}
</main>
<dialog id="viewer" aria-labelledby="viewer-title">
  <div class="viewer-panel">
    <div class="viewer-bar">
      <div>
        <h2 class="viewer-title" id="viewer-title"></h2>
        <p class="viewer-details" aria-live="polite"></p>
      </div>
      <div class="viewer-actions">
        <button class="size-button" type="button" aria-label="Show image at actual size" hidden>100%</button>
        <button class="icon-button viewer-close" type="button" aria-label="Close viewer" autofocus>×</button>
      </div>
    </div>
    <div class="viewer-stage">
      <button class="icon-button viewer-prev" type="button" aria-label="Previous item">‹</button>
      <div class="viewer-media" role="group" aria-label="Media" tabindex="-1">
        <img class="viewer-image" alt="" hidden>
        <video class="viewer-video" controls muted playsinline preload="metadata" aria-labelledby="viewer-title" tabindex="0" hidden></video>
      </div>
      <button class="icon-button viewer-next" type="button" aria-label="Next item">›</button>
    </div>
  </div>
</dialog>
<script>{SCRIPT}</script>
</body>
</html>
"#
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image() -> Item {
        Item {
            file: format!("images/{}.png", "a".repeat(64)),
            width: 24,
            height: 32,
            ..Item::default()
        }
    }

    fn video() -> Item {
        Item {
            file: format!("images/{}.mp4", "b".repeat(64)),
            kind: "video".into(),
            width: 1280,
            height: 720,
            ..Item::default()
        }
    }

    #[test]
    fn escapes_text_and_attribute_content() {
        let item = Item {
            caption: "参考 & \"引号\" '<图>'".into(),
            title: "忽略的标题".into(),
            alt: "忽略的替代文字".into(),
            ..image()
        };
        let html = render("\"><标记>", &[&item]).unwrap();
        let label = "参考 &amp; &quot;引号&quot; &#x27;&lt;图&gt;&#x27;";
        assert!(html.contains("<h1>&quot;&gt;&lt;标记&gt;</h1>"));
        assert!(html.contains(&format!("aria-label=\"Enlarge image · {label}\"")));
        assert!(html.contains(&format!("alt=\"{label}\"")));
        assert!(html.contains(&format!("title=\"{label}\">{label}</h2>")));
        assert!(!html.contains("忽略"));
    }

    #[test]
    fn drops_unsafe_urls() {
        for invalid in [
            "javascript:alert(1)",
            "file:///local.png",
            "https:example.org://example.org/",
            "https:///example.org",
            "https://@example.org/",
            "https://name:password@example.org/",
            "https://example.org\\another.org/",
            "https://example.org/\n",
            "https://_invalid.example/",
            "https://example.org:65536/",
        ] {
            assert!(web_url(invalid).is_none(), "意外接受外链 {invalid:?}");
        }
        for invalid in [
            "http://www.pinterest.com/pin/abc/",
            "https://pinterest.com.example.org/pin/abc/",
            "https://www.pinterest.com:444/pin/abc/",
            "https://www.pinterest.com/else/../pin/abc/",
            "https://www.pinterest.com/pin/%61bc/",
            "https://www.pinterest.com/pin/abc//",
        ] {
            assert!(pin_url(invalid).is_none(), "意外接受 Pin 链接 {invalid:?}");
        }
        let html = render(
            "参考",
            &[&Item {
                link: "javascript:alert(1)".into(),
                ..image()
            }],
        )
        .unwrap();
        assert_eq!(html.matches("<a href=").count(), 1);
        assert!(!html.contains("javascript:"));
    }

    #[test]
    fn preserves_pin_ids_and_clickable_sources() {
        let item = Item {
            pin_url: "https://pinterest.com:443/pin/e1_AfqPShy-Pin_0?tracking=true#fragment".into(),
            link: "https://www.example.org/art?a=1&b=2".into(),
            kind: "video_cover".into(),
            ..image()
        };
        let html = render("参考", &[&item]).unwrap();
        assert!(html.contains(r#"href="https://www.pinterest.com/pin/e1_AfqPShy-Pin_0/""#));
        assert!(!html.contains("tracking=true"));
        assert!(html.contains(r#"href="https://www.example.org/art?a=1&amp;b=2" target="_blank" rel="noreferrer noopener">example.org"#));
        assert!(html.contains(r#"<span class="cover-label">Video cover</span>"#));
    }

    #[test]
    fn rejects_paths_outside_the_image_layout_and_zero_dimensions() {
        for file in [
            "../../photo.png".to_owned(),
            format!("images/{}.png", "A".repeat(64)),
            format!("images/{}.svg", "a".repeat(64)),
            format!("images/{}.png?track=1", "a".repeat(64)),
            format!("images/sub/{}.png", "a".repeat(64)),
        ] {
            let error = render("参考", &[&Item { file, ..image() }]).unwrap_err();
            assert_eq!(
                error.to_string(),
                "Image files must be named by their SHA-256 hash under images/"
            );
        }
        let error = render(
            "参考",
            &[&Item {
                width: 0,
                ..image()
            }],
        )
        .unwrap_err();
        assert_eq!(
            error.to_string(),
            "Image dimensions must be positive integers"
        );
    }

    #[test]
    fn renders_local_videos_and_animated_images_with_their_original_links() {
        let video = video();
        let animation = Item {
            file: format!("images/{}.webp", "c".repeat(64)),
            frames: Some(2),
            ..image()
        };
        let cover = Item {
            kind: "video_cover".into(),
            ..animation.clone()
        };
        let html = render("参考", &[&video, &animation, &cover]).unwrap();
        assert!(html.contains(r#"role="status">3 references</p>"#));
        assert!(html.contains(r#"aria-label="Play video · Untitled""#));
        assert!(html.contains(&format!(
            r#"<video src="{}#t=0.001" width="1280" height="720" preload="metadata" muted playsinline aria-hidden="true"></video>"#,
            video.file
        )));
        assert!(html.contains(r#"<span class="cover-label video-label">Video</span>"#));
        assert!(html.contains(r#"<video class="viewer-video" controls muted playsinline"#));
        assert!(html.contains(&format!(r#"href="{}" target="_blank""#, video.file)));
        assert!(html.contains(&format!(r#"<img src="{}""#, animation.file)));
        assert_eq!(html.matches(r#"class="cover-label">Animation"#).count(), 1);
        assert_eq!(
            html.matches(r#"class="cover-label">Video cover"#).count(),
            1
        );
    }

    #[test]
    fn requires_video_kind_and_an_exact_local_mp4_path_together() {
        for file in [
            image().file,
            format!("https://example.com/images/{}.mp4", "a".repeat(64)),
            format!("images/{}.mp4#t=1", "a".repeat(64)),
            format!("images/{}.MP4", "a".repeat(64)),
            format!("images/{}.mp4", "A".repeat(64)),
            format!("images/sub/{}.mp4", "a".repeat(64)),
        ] {
            let error = render("参考", &[&Item { file, ..video() }]).unwrap_err();
            assert_eq!(
                error.to_string(),
                "Video files must be MP4s named by their SHA-256 hash under images/"
            );
        }
        assert!(
            render(
                "参考",
                &[&Item {
                    kind: "video_cover".into(),
                    ..video()
                }]
            )
            .is_err()
        );
    }

    #[test]
    fn shows_only_the_present_orientations() {
        let html = render(
            "参考",
            &[
                &image(),
                &Item {
                    width: 48,
                    ..image()
                },
            ],
        )
        .unwrap();
        assert!(html.contains(r#"data-shape="all" aria-pressed="true">All"#));
        assert!(html.contains(r#"data-shape="portrait" aria-pressed="false">Portrait"#));
        assert!(html.contains(r#"data-shape="landscape" aria-pressed="false">Landscape"#));
        assert!(!html.contains(r#"data-shape="square""#));
        assert!(html.contains(r#"role="status">2 images</p>"#));

        let single = render("参考", &[&image()]).unwrap();
        assert!(single.contains(r#"role="status">1 image</p>"#));
        assert!(!single.contains(r#"aria-label="Orientation""#));
    }

    #[test]
    fn renders_an_empty_gallery_with_csp_protected_assets() {
        let html = render("参考", &[]).unwrap();
        assert!(html.contains(r#"<html lang="en">"#));
        assert!(html.contains(r#"<p class="count" role="status">0 images</p>"#));
        assert!(html.contains(r#"<p class="empty">No images yet</p>"#));
        assert!(!html.contains("<article"));
        assert!(!html.contains(r#"aria-label="Orientation""#));
        assert!(html.contains("media-src 'self' file:;"));
        for (tag, directive) in [("style", "style-src"), ("script", "script-src")] {
            let (_, inline) = html.split_once(&format!("<{tag}>")).unwrap();
            let (inline, _) = inline.split_once(&format!("</{tag}>")).unwrap();
            assert!(html.contains(&format!("{directive} {}", csp_hash(inline))));
        }
    }
}
