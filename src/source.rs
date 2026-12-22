use anyhow::{Result, bail};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};
use url::Url;

use crate::{
    model::{Item, Plan, clean},
    network::{NetworkError, get_text},
};

const BASE: &str = "https://www.pinterest.com";
const PAGE_SIZE: usize = 50;
const QUERY_ESCAPE: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

enum Source {
    Query(String),
    Board { owner: String, slug: String },
    Pin(String),
}

pub fn search(input: &str, limit: usize) -> Result<Plan> {
    if !(1..=PAGE_SIZE).contains(&limit) {
        bail!("The result limit must be between 1 and {PAGE_SIZE}");
    }
    match parse_source(input)? {
        Source::Query(query) => search_query(query, limit),
        Source::Board { owner, slug } => read_board(&owner, &slug, limit),
        Source::Pin(id) => read_pin(&id),
    }
}

fn parse_source(input: &str) -> Result<Source> {
    let input = input.trim();
    if !input.contains("://") {
        return parse_query(input);
    }
    let Ok(url) = Url::parse(input) else {
        bail!("Invalid Pinterest URL");
    };
    if url.scheme() != "https"
        || !url.host_str().is_some_and(pinterest_host)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || input.chars().any(|ch| ch == '\\' || ch.is_control())
    {
        bail!("Use a Pinterest HTTPS URL for a search page, public board, or Pin");
    }

    let path = url.path().trim_end_matches('/');
    if path == "/search/pins" {
        let query = url.query_pairs().find(|(key, _)| key == "q");
        return parse_query(query.as_ref().map_or("", |(_, value)| value));
    }

    let segments: Vec<_> = path.trim_start_matches('/').split('/').collect();
    match segments.as_slice() {
        ["pin", token] => {
            // 分享链接可以把标题放在数字 ID 之前，原样保留搜索返回的加密 ID。
            let id = if token.starts_with("e1_") {
                token
            } else {
                token
                    .rsplit_once("--")
                    .filter(|(_, suffix)| {
                        !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit())
                    })
                    .map_or(*token, |(_, id)| id)
            };
            if !valid_id(id) {
                bail!("The Pin URL is missing a valid ID");
            }
            Ok(Source::Pin(id.to_owned()))
        }
        [owner, slug]
            if !matches!(*owner, "pin" | "search" | "resource" | "ideas" | "business") =>
        {
            Ok(Source::Board {
                owner: board_segment(owner)?,
                slug: board_segment(slug)?,
            })
        }
        _ => bail!("Use a Pinterest HTTPS URL for a search page, public board, or Pin"),
    }
}

fn pinterest_host(host: &str) -> bool {
    host == "pinterest.com"
        || host.strip_suffix(".pinterest.com").is_some_and(|label| {
            !label.is_empty()
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

fn parse_query(query: &str) -> Result<Source> {
    let query = clean(query, 301);
    if query.is_empty() || query.chars().count() > 300 {
        bail!("Search terms must be 1 to 300 characters long");
    }
    Ok(Source::Query(query))
}

fn board_segment(segment: &str) -> Result<String> {
    let Ok(decoded) = percent_decode_str(segment).decode_utf8() else {
        bail!("The board URL contains an invalid path encoding");
    };
    if decoded.is_empty()
        || decoded.chars().count() > 180
        || !decoded
            .chars()
            .all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '-'))
    {
        bail!("The board URL is missing a valid username or board name");
    }
    Ok(decoded.into_owned())
}

fn valid_id(id: &str) -> bool {
    (1..=180).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn search_query(query: String, limit: usize) -> Result<Plan> {
    let source_url = format!(
        "/search/pins/?q={}&rs=typed",
        utf8_percent_encode(&query, QUERY_ESCAPE)
    );
    let data = resource(
        "BaseSearchResource",
        &source_url,
        json!({
            "appliedProductFilters": "---",
            "auto_correction_disabled": false,
            "bookmarks": [],
            "page_size": PAGE_SIZE,
            "query": query,
            "redux_normalize_feed": true,
            "rs": "typed",
            "scope": "pins",
            "source_url": source_url,
        }),
    )?;
    let items = collect_pins(&data["results"], limit)?;
    Ok(Plan {
        title: query,
        source_url: format!("{BASE}{source_url}"),
        items,
    })
}

fn read_board(owner: &str, slug: &str, limit: usize) -> Result<Plan> {
    let page = Url::parse(&format!("{BASE}/{owner}/{slug}/"))?;
    let board_url = page.path();
    let board = resource(
        "BoardResource",
        board_url,
        json!({
            "username": owner,
            "slug": slug,
            "field_set_key": "detailed",
        }),
    )?;
    let Some(id) = value_id(&board["id"]).filter(|id| valid_id(id)) else {
        bail!("Pinterest did not return details for a public board");
    };
    if board["privacy"] == "secret" || board["is_private"] == true {
        bail!("This Pinterest board is private");
    }
    let title = clean(text_field(&board, &["name", "title"]), 500);
    let data = resource(
        "BoardFeedResource",
        board_url,
        json!({
            "board_id": id,
            "board_url": board_url,
            "page_size": PAGE_SIZE,
            "bookmarks": [],
            "currentFilter": -1,
            "field_set_key": "react_grid_pin",
            "filter_section_pins": true,
            "sort": "default",
            "layout": "default",
            "redux_normalize_feed": true,
        }),
    )?;
    let items = collect_pins(&data, limit)?;
    let title = if title.is_empty() {
        slug.to_owned()
    } else {
        title
    };
    Ok(Plan {
        title,
        source_url: page.into(),
        items,
    })
}

fn pin_error(id: &str, err: anyhow::Error) -> anyhow::Error {
    if id.starts_with("e1_")
        && err
            .downcast_ref::<NetworkError>()
            .is_some_and(|e| e.status == Some(404))
    {
        err.context("This Pin cannot be opened directly as a guest. Use pinrefs save with the original search or board JSON")
    } else {
        err
    }
}

fn read_pin(id: &str) -> Result<Plan> {
    let path = format!("/pin/{id}/");
    let source_url = format!("{BASE}{path}");
    let html = get_text(&source_url).map_err(|err| pin_error(id, err))?;
    let item = if let Some(item) = pin_page_item(&html, id) {
        item
    } else {
        let data = resource(
            "PinResource",
            &path,
            json!({
                "add_connection_type": false,
                "exclude_collection_pin": true,
                "fetch_pin_join_by_default": true,
                "field_set_key": "unauth_react_main_pin",
                "id": id,
            }),
        )?;
        let Some(item) = matching_pin(&data, id) else {
            bail!("This Pin does not provide an original image with verifiable dimensions");
        };
        item
    };
    let title = if item.title.is_empty() {
        format!("Pin {id}")
    } else {
        item.title.clone()
    };
    Ok(Plan {
        title,
        source_url,
        items: vec![item],
    })
}

fn resource(name: &str, source_url: &str, options: Value) -> Result<Value> {
    let mut url = Url::parse(&format!("{BASE}/resource/{name}/get/"))?;
    let data = json!({"options": options, "context": {}}).to_string();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    url.query_pairs_mut()
        .append_pair("source_url", source_url)
        .append_pair("data", &data)
        .append_pair("_", &now.to_string());
    let body = get_text(url.as_str())?;
    decode_resource(&body)
}

fn decode_resource(body: &str) -> Result<Value> {
    let Ok(mut root) = serde_json::from_str::<Value>(body) else {
        bail!("Pinterest returned an unrecognized response");
    };
    let Some(response) = root
        .get_mut("resource_response")
        .and_then(Value::as_object_mut)
    else {
        bail!("Pinterest returned an unrecognized response");
    };
    if let Some(error) = response.get("error").filter(|error| !error.is_null()) {
        let code = &error["http_status"];
        let status = code
            .as_u64()
            .and_then(|c| u16::try_from(c).ok())
            .or_else(|| code.as_str()?.parse().ok());
        let reason = match status {
            Some(401 | 403) => "Pinterest denied guest access. No further requests were sent",
            Some(429) => "Pinterest is rate-limiting requests. No further requests were sent",
            _ => "Pinterest could not return this public resource",
        };
        return Err(NetworkError { status, reason }.into());
    }
    let Some(data) = response.remove("data") else {
        bail!("Pinterest returned an unrecognized response");
    };
    Ok(data)
}

fn collect_pins(rows: &Value, limit: usize) -> Result<Vec<Item>> {
    let Some(rows) = rows.as_array() else {
        bail!("Pinterest did not return a list of public Pins");
    };
    let items: Vec<_> = rows
        .iter()
        .filter(|row| row["type"] == "pin" && row["is_promoted"] != true)
        .filter_map(|row| parse_pin(row).ok())
        .take(limit)
        .collect();
    if items.is_empty() {
        bail!("No Pinterest originals with verifiable dimensions were found");
    }
    Ok(items)
}

fn value_id(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::to_owned)
        .or_else(|| value.as_u64().map(|id| id.to_string()))
}

fn text_field<'a>(value: &'a Value, keys: &[&str]) -> &'a str {
    keys.iter()
        .filter_map(|key| value[*key].as_str())
        .find(|text| !text.trim().is_empty())
        .unwrap_or_default()
}

fn dimension(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

fn parse_pin(row: &Value) -> Result<Item> {
    let original = &row["images"]["orig"];
    let is_video = row["is_video"] == true
        || row["videos"]["video_list"]
            .as_object()
            .is_some_and(|list| !list.is_empty())
        || row
            .pointer("/story_pin_data/pages/0/blocks/0/video/video_list")
            .and_then(Value::as_object)
            .is_some_and(|list| !list.is_empty());
    Item::parse(&json!({
        "id": value_id(&row["id"]),
        "src": original["url"],
        "width": dimension(&original["width"]),
        "height": dimension(&original["height"]),
        "title": text_field(row, &["title", "grid_title"]),
        "alt": text_field(row, &["auto_alt_text", "alt_text", "seo_alt_text", "description"]),
        "pinner": row["pinner"]["username"],
        "link": row["link"],
        "kind": if is_video { "video_cover" } else { "image" },
    }))
}

fn matching_pin(row: &Value, id: &str) -> Option<Item> {
    if value_id(&row["id"]).as_deref() == Some(id) && row["is_promoted"] != true {
        return parse_pin(row).ok();
    }
    None
}

fn pin_page_item(html: &str, id: &str) -> Option<Item> {
    // 只看与输入 ID 对应的 Pin。页面其余图片可能是画板封面或推荐内容。
    for script in html.split("<script").skip(1) {
        let Some((attributes, body)) = script.split_once('>') else {
            continue;
        };
        if attribute(attributes, "id") != Some("__PWS_INITIAL_PROPS__") {
            continue;
        }
        if let Some((json, _)) = body.split_once("</script>")
            && let Ok(props) = serde_json::from_str::<Value>(json)
        {
            let state = &props["initialReduxState"];
            if let Some(item) = matching_pin(&state["pins"][id], id) {
                return Some(item);
            }
            if let Some(resources) = state["resources"]["PinResource"].as_object()
                && let Some(item) = resources
                    .values()
                    .find_map(|resource| matching_pin(&resource["data"], id))
            {
                return Some(item);
            }
        }
        break;
    }
    let head = html.split_once("</head>").map_or(html, |(head, _)| head);
    let mut meta = std::collections::BTreeMap::new();
    for tag in head.split("<meta").skip(1) {
        let Some((attributes, _)) = tag.split_once('>') else {
            continue;
        };
        let key = attribute(attributes, "property").or_else(|| attribute(attributes, "name"));
        if let (Some(key), Some(content)) = (key, attribute(attributes, "content")) {
            meta.insert(key, content);
        }
    }
    let Source::Pin(canonical_id) = parse_source(meta.get("og:url")?).ok()? else {
        return None;
    };
    if canonical_id != id {
        return None;
    }
    Item::parse(&json!({
        "id": id,
        "src": meta.get("og:image"),
        "width": meta.get("og:image:width")?.parse::<u64>().ok()?,
        "height": meta.get("og:image:height")?.parse::<u64>().ok()?,
        "title": meta.get("og:title").map(|s| decode_meta(s)),
        "alt": meta.get("og:image:alt").or_else(|| meta.get("og:description")).map(|s| decode_meta(s)),
        "kind": if meta.contains_key("og:video") || meta.contains_key("og:video:url") { "video_cover" } else { "image" },
    })).ok()
}

fn attribute<'a>(mut attributes: &'a str, key: &str) -> Option<&'a str> {
    while !attributes.trim().is_empty() {
        attributes = attributes.trim_start();
        let name_end = attributes
            .find(|ch: char| ch.is_ascii_whitespace() || ch == '=')
            .unwrap_or(attributes.len());
        let name = &attributes[..name_end];
        attributes = attributes[name_end..].trim_start();
        let Some(value) = attributes.strip_prefix('=') else {
            continue;
        };
        let value = value.trim_start();
        let (content, rest) = match value.as_bytes().first() {
            Some(b'\'' | b'"') => value[1..].split_once(value.as_bytes()[0] as char)?,
            _ => value.split_at(value.find(char::is_whitespace).unwrap_or(value.len())),
        };
        if name.eq_ignore_ascii_case(key) {
            return Some(content);
        }
        attributes = rest;
    }
    None
}

fn decode_meta(text: &str) -> String {
    text.replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_unicode_query_board_and_exact_pin_ids() {
        assert!(
            matches!(parse_source("https://uk.pinterest.com/search/pins/?q=%E5%BC%95%E5%AF%BC+%26+UI&rs=typed").unwrap(), Source::Query(q) if q == "引导 & UI")
        );
        assert!(
            matches!(parse_source("https://pinterest.com/example/%E8%AE%BE%E8%AE%A1/").unwrap(), Source::Board { owner, slug } if owner == "example" && slug == "设计")
        );
        assert!(
            matches!(parse_source("https://pinterest.com/pin/e1_AfqP-xyz/").unwrap(), Source::Pin(id) if id == "e1_AfqP-xyz")
        );
        assert!(
            matches!(parse_source("https://pinterest.com/pin/sample-name--123456/").unwrap(), Source::Pin(id) if id == "123456")
        );
        assert!(parse_source("https://pinterest.com.example.com/search/pins/?q=UI").is_err());
        assert!(parse_source("https://pinterest.com/a/%2Fb/").is_err());
    }

    #[test]
    fn keeps_video_cover_and_ignores_previews_and_promoted_rows() {
        let orig = json!({"url":"https://i.pinimg.com/originals/ab/cd/ef/abcdef.jpg","width":10,"height":20});
        let data = json!([
            {"type":"pin","id":"no_orig","images":{"236x":orig}},
            {"type":"pin","id":"promoted","images":{"orig":orig},"is_promoted":true},
            {"type":"pin","id":"e1_AfqP-xyz","images":{"orig":orig},"grid_title":"视频","pinner":{"username":"sample"},"link":"https://example.com/a","videos":{"video_list":{"V_720P":{"url":"https://example.com/v.mp4"}}}}
        ]);
        let items = collect_pins(&data, 3).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "视频");
        assert_eq!(items[0].id, "e1_AfqP-xyz");
        assert_eq!(items[0].kind, "video_cover");
        assert_eq!(items[0].link, "https://example.com/a");
    }

    #[test]
    fn requires_a_matching_pin_id_and_an_original_image() {
        let meta = r#"<head><meta property="og:url" content="https://www.pinterest.com/pin/123/"><meta content='https://i.pinimg.com/originals/ab/cd/ef/abcdef.jpg' property='og:image'><meta property="og:image:width" content="10"><meta property="og:image:height" content="20"><meta property="og:title" content="一 &amp; 二"></head>"#;
        assert_eq!(pin_page_item(meta, "123").unwrap().title, "一 & 二");
        assert!(pin_page_item(meta, "456").is_none());
        assert!(pin_page_item(&meta.replace("/originals/", "/736x/"), "123").is_none());
        let unrelated = json!({"id":"456","images":{"orig":{"url":"https://i.pinimg.com/originals/ab/cd/ef/abcdef.jpg","width":10,"height":20}}});
        assert!(matching_pin(&unrelated, "123").is_none());
        let redux = json!({"initialReduxState": {"pins": {"456": unrelated}}});
        let html = format!(
            r#"<script type="application/json" id="__PWS_INITIAL_PROPS__">{redux}</script>"#
        );
        assert!(pin_page_item(&html, "123").is_none());
        assert_eq!(pin_page_item(&html, "456").unwrap().width, 10);
    }

    #[test]
    fn guest_pin_not_found_suggests_original_preview() {
        let error = pin_error(
            "e1_b4-",
            NetworkError {
                status: Some(404),
                reason: "Not found",
            }
            .into(),
        );
        assert!(error.to_string().contains("pinrefs save"));
        assert_eq!(
            error.downcast_ref::<NetworkError>().unwrap().status,
            Some(404)
        );
    }

    #[test]
    fn fails_on_pinterest_resource_access_errors() {
        for code in [401, 403, 429] {
            let response =
                json!({"resource_response": {"data": [], "error": {"http_status": code}}});
            assert!(decode_resource(&response.to_string()).is_err());
        }
    }
}
