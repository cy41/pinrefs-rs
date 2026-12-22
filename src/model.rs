//! 访客检索、旧版 JSON 和本地清单共用的输入边界。
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use url::Url;

pub const SCHEMA: &str = "pinrefs/1";
pub const MAX_IMAGE: u64 = 32 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Item {
    pub id: String,
    pub pin_url: String,
    pub src: String,
    pub width: u32,
    pub height: u32,
    pub title: String,
    pub caption: String,
    pub alt: String,
    pub link: String,
    pub pinner: String,
    pub kind: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sha256: String,
    #[serde(skip)]
    pub recorded: bool,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Plan {
    pub title: String,
    pub source_url: String,
    pub items: Vec<Item>,
}

pub fn clean(text: &str, max: usize) -> String {
    let visible: String = text.chars().filter(|c| c.is_whitespace() || (
        !c.is_control() && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    )).collect();
    let single = visible.split_whitespace().collect::<Vec<_>>().join(" ");
    single
        .chars()
        .take(max)
        .collect::<String>()
        .trim_end()
        .to_owned()
}

fn outbound(text: &str) -> String {
    if text.len() > 2048
        || text.contains(|c: char| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return String::new();
    }
    if let Ok(u) = Url::parse(text)
        && matches!(u.scheme(), "http" | "https")
        && u.has_host()
        && u.username().is_empty()
        && u.password().is_none()
        && let Some((_, remainder)) = text.split_once("://")
        && !remainder
            .split(['/', '?', '#'])
            .next()
            .unwrap_or_default()
            .contains('@')
    {
        return text.to_owned();
    }
    String::new()
}

fn token(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn original(src: &str) -> bool {
    if src.len() > 2048 {
        return false;
    }
    let Some(path) = src.strip_prefix("https://i.pinimg.com/originals/") else {
        return false;
    };
    let Some((stem, suffix)) = path.rsplit_once('.') else {
        return false;
    };
    stem.split('/').all(token)
        && matches!(
            suffix.to_ascii_lowercase().as_str(),
            "jpg" | "jpeg" | "png" | "webp" | "gif"
        )
}

impl Item {
    pub fn parse(v: &Value) -> Result<Self> {
        let string = |key: &str| v[key].as_str().unwrap_or_default();
        let id = match v["id"].as_u64() {
            Some(n) if n > 0 => n.to_string(),
            _ => string("id").to_owned(),
        };
        let src = string("src");
        ensure!(
            id.len() <= 180 && token(&id) && original(src),
            "Expected a valid Pin ID and an original Pinterest image URL"
        );
        let dim = |key: &str, axis: &str| {
            v["resolution"]
                .get(axis)
                .unwrap_or(&v[key])
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(0)
        };
        let (width, height) = (dim("width", "x"), dim("height", "y"));
        ensure!(
            (1..=60_000_000).contains(&(u64::from(width) * u64::from(height))),
            "Image dimensions are missing or exceed 60 million pixels"
        );
        let cover = string("kind") == "video_cover"
            || v["media_stream"].as_object().is_some_and(|v| !v.is_empty());
        Ok(Self {
            pin_url: format!("https://www.pinterest.com/pin/{id}/"),
            id,
            src: src.into(),
            width,
            height,
            title: clean(string("title"), 500),
            caption: clean(string("caption"), 100),
            alt: clean(string("alt"), 500),
            pinner: clean(string("pinner"), 100),
            link: outbound(string("link")),
            kind: if cover { "video_cover" } else { "image" }.into(),
            ..Self::default()
        })
    }

    fn read_record(&mut self, v: &Value) {
        self.recorded = ["file", "bytes", "sha256"]
            .iter()
            .any(|key| v.get(key).is_some());
        self.file = v["file"].as_str().unwrap_or_default().to_owned();
        self.bytes = v["bytes"].as_u64();
        self.sha256 = v["sha256"].as_str().unwrap_or_default().to_owned();
    }

    pub fn valid_record(&self) -> bool {
        self.sha256.len() == 64
            && self
                .sha256
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            && self.bytes.is_some_and(|n| (1..=MAX_IMAGE).contains(&n))
            && ["jpg", "png", "webp", "gif"]
                .iter()
                .any(|ext| self.file == format!("images/{}.{ext}", self.sha256))
    }
}

impl Plan {
    pub fn parse(data: &Value, stored: bool) -> Result<Self> {
        let (title, source, items) = if !stored && data.get("results").is_some() {
            let groups = data["results"]
                .as_array()
                .context("Expected a results array in the imported JSON")?;
            ensure!(
                groups.len() == 1,
                "Import results for one search or source at a time"
            );
            let input = groups[0]["input"].as_str().unwrap_or_default();
            (input, input, &groups[0]["items"])
        } else {
            ensure!(
                !stored || data["schema"] == SCHEMA,
                "Expected a pinrefs/1 gallery manifest"
            );
            (
                data["title"].as_str().unwrap_or_default(),
                data["source_url"].as_str().unwrap_or_default(),
                &data["items"],
            )
        };
        let raw = items
            .as_array()
            .context("Expected an items array in the JSON")?;
        ensure!(
            (1..=100).contains(&raw.len()),
            "The JSON must contain 1 to 100 items"
        );
        let items = raw
            .iter()
            .enumerate()
            .map(|(n, v)| {
                let mut item =
                    Item::parse(v).with_context(|| format!("Item {} is invalid", n + 1))?;
                if stored {
                    item.read_record(v)
                }
                Ok(item)
            })
            .collect::<Result<_>>()?;
        let title = clean(title, 500);
        Ok(Self {
            title: if title.is_empty() {
                "Pinterest".into()
            } else {
                title
            },
            source_url: outbound(source),
            items,
        })
    }

    pub fn select(&mut self, pick: &str) -> Result<()> {
        let mut chosen = Vec::new();
        for s in pick.split(',') {
            let n = s
                .trim()
                .parse::<usize>()
                .context("Enter item numbers separated by commas")?;
            ensure!(
                (1..=self.items.len()).contains(&n) && !chosen.contains(&n),
                "Item numbers must be unique and within the preview range"
            );
            chosen.push(n);
        }
        self.items = chosen
            .into_iter()
            .map(|n| self.items[n - 1].clone())
            .collect();
        Ok(())
    }

    /// 标题便于辨认，选择和顺序的摘要避免不同图集混写。
    pub fn directory(&self) -> Result<String> {
        let slug = self
            .title
            .split(|ch: char| !ch.is_alphanumeric())
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        let slug: String = slug.chars().take(40).collect();
        let slug = if slug.is_empty() {
            "pins"
        } else {
            slug.trim_end_matches('-')
        };
        let digest = format!("{:x}", Sha256::digest(serde_json::to_vec(self)?));
        Ok(format!("{slug}-{}", &digest[..16]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn row() -> Value {
        json!({"id":991234567890123456u64,"src":"https://i.pinimg.com/originals/aa/A.png","resolution":{"x":10,"y":20},"alt":"中, 文"})
    }
    #[test]
    fn data_is_never_a_path() {
        let mut v = row();
        v["file"] = json!("../../fake");
        v["link"] = json!("javascript:alert(1)");
        let i = Item::parse(&v).unwrap();
        assert_eq!(i.id, "991234567890123456");
        assert!(i.file.is_empty() && i.link.is_empty());
        for k in [
            "file:///tmp/a.jpg",
            "https://i.pinimg.com/originals/../a.png",
            "https://i.pinimg.com/736x/img.jpg",
            "https://i.pinimg.com/originals/a.png?x=1",
            "https://i.pinimg.com.evil.org/originals/b.jpg",
        ] {
            assert!(!original(k));
        }
    }
    #[test]
    fn guard_dimensions_and_links() {
        let mut v = row();
        for dim in [json!(0), json!(4294967296u64), json!(60000001), json!(true)] {
            v["resolution"]["x"] = dim;
            assert!(Item::parse(&v).is_err());
        }
        for input in [
            "https://user:password@example.org",
            "javascript:alert(1)",
            "file:///tmp/secret",
            "https://example.org\na",
        ] {
            assert!(outbound(input).is_empty());
        }
    }
    #[test]
    fn authority_ends_before_query_or_fragment() {
        for url in ["https://example.org?from=a@b", "https://example.org#@demo"] {
            assert_eq!(outbound(url), url);
        }
    }

    #[test]
    fn stable_directory_reflects_the_selection() {
        let plan = Plan::parse(&json!({"title":"App · -设计","items":[row()]}), false).unwrap();
        let name = plan.directory().unwrap();
        assert!(name.starts_with("App-设计-"));
        let mut second = Plan::parse(&serde_json::to_value(&plan).unwrap(), false).unwrap();
        assert_eq!(name, second.directory().unwrap());
        second.items[0].caption = "字体".into();
        assert_ne!(name, second.directory().unwrap());
    }

    #[test]
    fn labels_survive_repeated_normalization() {
        for (text, max, expected) in [
            ("甲 \u{200b} 乙", 100, "甲 乙"),
            ("甲\t乙 丙", 4, "甲 乙"),
            ("\u{200b} 甲\n  乙\t", 5, "甲 乙"),
        ] {
            let once = clean(text, max);
            assert_eq!(once, expected);
            assert_eq!(once, clean(&once, max));
        }
    }

    #[test]
    fn selection_and_import() {
        let mut v = row();
        v["id"] = json!("e1_Test-1");
        v["media_stream"] = json!({"video":{}});
        let mut p = Plan::parse(
            &json!({"results":[{"input":"引导","items":[row(),v]}]}),
            false,
        )
        .unwrap();
        assert!(p.select("1,1").is_err());
        p.select("2,1").unwrap();
        assert_eq!(p.items[0].id, "e1_Test-1");
        assert_eq!(p.items[0].kind, "video_cover");
    }
}
