use anyhow::{Result, bail, ensure};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};
use url::Url;

use crate::{
    hls,
    model::{self, Item, Plan, clean},
    network::NetworkError,
};

const BASE: &str = "https://www.pinterest.com";
const MAX_RESULTS: usize = 50;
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

type GetText<'a> = &'a mut dyn FnMut(&str) -> Result<String>;

#[derive(Clone, Copy, Debug, clap::ValueEnum)]
pub enum Media {
    All,
    Image,
    Animation,
    Video,
    Motion,
}

#[derive(Clone, Copy, Default)]
pub struct Filter {
    pub media: Option<Media>,
    pub min_side: u32,
}

impl Filter {
    fn wants_video(self) -> bool {
        matches!(self.media, Some(Media::All | Media::Video | Media::Motion))
    }

    fn accepts(self, item: &Item) -> bool {
        item.width.min(item.height) >= self.min_side
            && match self.media {
                None | Some(Media::All) => true,
                Some(Media::Image) => item.kind == "image",
                Some(Media::Animation) => item.kind == "animation",
                Some(Media::Video) => item.kind == "video",
                Some(Media::Motion) => matches!(item.kind.as_str(), "animation" | "video"),
            }
    }
}

pub fn search(input: &str, limit: usize, filter: Filter, get: GetText<'_>) -> Result<Plan> {
    if !(1..=MAX_RESULTS).contains(&limit) {
        bail!("The result limit must be between 1 and {MAX_RESULTS}");
    }
    match parse_source(input)? {
        Source::Query(query) => search_query(query, limit, filter, get),
        Source::Board { owner, slug } => read_board(&owner, &slug, limit, filter, get),
        Source::Pin(id) => read_pin(&id, filter, get),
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

fn search_query(query: String, limit: usize, filter: Filter, get: GetText<'_>) -> Result<Plan> {
    let source_url = format!(
        "/search/pins/?q={}&rs=typed",
        utf8_percent_encode(&query, QUERY_ESCAPE)
    );
    let data = resource(
        get,
        "BaseSearchResource",
        &source_url,
        json!({
            "appliedProductFilters": "---",
            "auto_correction_disabled": false,
            "bookmarks": [],
            "page_size": limit,
            "query": query,
            "redux_normalize_feed": true,
            "rs": "typed",
            "scope": "pins",
            "source_url": source_url,
        }),
    )?;
    let items = collect_pins(&data["results"], limit, filter, get)?;
    Ok(Plan {
        title: query,
        source_url: format!("{BASE}{source_url}"),
        items,
    })
}

fn read_board(
    owner: &str,
    slug: &str,
    limit: usize,
    filter: Filter,
    get: GetText<'_>,
) -> Result<Plan> {
    let page = Url::parse(&format!("{BASE}/{owner}/{slug}/"))?;
    let board_url = page.path();
    let board = resource(
        get,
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
        get,
        "BoardFeedResource",
        board_url,
        json!({
            "board_id": id,
            "board_url": board_url,
            "page_size": limit,
            "bookmarks": [],
            "currentFilter": -1,
            "field_set_key": "react_grid_pin",
            "filter_section_pins": true,
            "sort": "default",
            "layout": "default",
            "redux_normalize_feed": true,
        }),
    )?;
    let items = collect_pins(&data, limit, filter, get)?;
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

fn read_pin(id: &str, filter: Filter, get: GetText<'_>) -> Result<Plan> {
    let path = format!("/pin/{id}/");
    let source_url = format!("{BASE}{path}");
    let html = get(&source_url).map_err(|err| pin_error(id, err))?;
    let mut row = pin_page_row(&html, id);
    // 单条页面有时只嵌入静态封面。仅在需要视频且没有媒体地址时再读详情。
    if row.as_ref().is_none_or(|row| needs_details(row, filter)) {
        let data = resource(
            get,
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
        if matching_pin(&data, id) {
            row = Some(data);
        }
    }
    let Some(row) = row else {
        bail!("Pinterest did not return the requested public Pin");
    };
    let Some(item) = select_pin(&row, filter, get)? else {
        bail!("This Pin has no verifiable media matching the requested type and resolution");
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

fn resource(get: GetText<'_>, name: &str, source_url: &str, options: Value) -> Result<Value> {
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
    let body = get(url.as_str())?;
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

fn collect_pins(rows: &Value, limit: usize, filter: Filter, get: GetText<'_>) -> Result<Vec<Item>> {
    let Some(rows) = rows.as_array() else {
        bail!("Pinterest did not return a list of public Pins");
    };
    let mut items = Vec::new();
    for row in rows {
        if row["type"] == "pin"
            && row["is_promoted"] != true
            && let Some(item) = select_pin(row, filter, get)?
        {
            items.push(item);
            if items.len() == limit {
                break;
            }
        }
    }
    ensure!(
        !items.is_empty(),
        "No verifiable Pinterest media matched the requested type and resolution in this batch"
    );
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

fn streams(row: &Value) -> impl Iterator<Item = &Value> {
    // Story 的首个视频块是一条素材，只比较该块的不同清晰度。
    let story = row["story_pin_data"]["pages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|page| page["blocks"].as_array())
        .flatten()
        .filter_map(|block| block["video"]["video_list"].as_object())
        .find(|list| !list.is_empty());
    [row["videos"]["video_list"].as_object(), story]
        .into_iter()
        .flatten()
        .flat_map(|list| list.values())
}

fn parse_media(row: &Value, asset: &Value, kind: &str) -> Option<Item> {
    let mut data = json!({
        "id": value_id(&row["id"]),
        "src": asset["url"],
        "width": dimension(&asset["width"]),
        "height": dimension(&asset["height"]),
        "title": text_field(row, &["title", "grid_title"]),
        "alt": text_field(row, &["auto_alt_text", "alt_text", "seo_alt_text", "description"]),
        "pinner": row["pinner"]["username"],
        "link": row["link"],
        "kind": kind,
    });
    if let Some(n) = asset.get("expected_bytes") {
        data["expected_bytes"] = n.clone();
    }
    Item::parse(&data).ok()
}

fn parse_image(row: &Value, identify_animation: bool) -> Option<Item> {
    let original = &row["images"]["orig"];
    let kind = if identify_animation
        && (row["is_animated"] == true
            || row["is_gif"] == true
            || original["url"]
                .as_str()
                .is_some_and(|src| src.to_ascii_lowercase().ends_with(".gif")))
    {
        "animation"
    } else if row["is_video"] == true || streams(row).next().is_some() {
        "video_cover"
    } else {
        "image"
    };
    parse_media(row, original, kind)
}

fn needs_details(row: &Value, filter: Filter) -> bool {
    if filter.wants_video()
        && streams(row).any(|s| {
            s["url"]
                .as_str()
                .is_some_and(|url| model::video(url) || model::playlist(url))
        })
    {
        return false;
    }
    let Some(still) = parse_image(row, filter.media.is_some()) else {
        return true;
    };
    match filter.media {
        Some(Media::Video) => true,
        Some(Media::Motion) => still.kind != "animation",
        Some(Media::All) => still.kind == "video_cover",
        _ => false,
    }
}

fn select_pin(row: &Value, filter: Filter, get: GetText<'_>) -> Result<Option<Item>> {
    if !value_id(&row["id"]).is_some_and(|id| valid_id(&id)) {
        return Ok(None);
    }
    if filter.wants_video()
        && let Some(item) = best_video(row, get)?
    {
        return Ok(filter.accepts(&item).then_some(item));
    }
    Ok(parse_image(row, filter.media.is_some()).filter(|i| filter.accepts(i)))
}

fn best_video(row: &Value, get: GetText<'_>) -> Result<Option<Item>> {
    let direct = streams(row)
        .filter(|v| v["url"].as_str().is_some_and(|url| url.ends_with(".mp4")))
        .filter_map(|v| parse_media(row, v, "video"))
        .max_by_key(|i| (i.pixels(), !i.src.contains("/expMp4/")));
    // HLS 元数据常写封面尺寸，只有播放列表才能与 MP4 的分辨率比较。
    let master = streams(row)
        .filter(|v| v["url"].as_str().is_some_and(model::playlist))
        .max_by_key(|v| area(v))
        .and_then(|v| v["url"].as_str());
    if let Some(url) = master {
        let stream = match hls::resolve(url, get) {
            Ok(Some(stream)) => stream,
            Ok(None) => return Ok(direct),
            Err(err)
                if err
                    .downcast_ref::<NetworkError>()
                    .is_some_and(|e| matches!(e.status, Some(404 | 410))) =>
            {
                return Ok(direct);
            }
            Err(err) => return Err(err),
        };
        let asset = json!({
            "url":stream.url, "width":stream.width, "height":stream.height, "expected_bytes":stream.bytes
        });
        if let Some(item) = parse_media(row, &asset, "video")
            && direct.as_ref().is_none_or(|i| item.pixels() > i.pixels())
        {
            return Ok(Some(item));
        }
    }
    Ok(direct)
}

fn area(asset: &Value) -> u64 {
    dimension(&asset["width"])
        .unwrap_or_default()
        .saturating_mul(dimension(&asset["height"]).unwrap_or_default())
}

fn matching_pin(row: &Value, id: &str) -> bool {
    value_id(&row["id"]).as_deref() == Some(id) && row["is_promoted"] != true
}

fn pin_page_row(html: &str, id: &str) -> Option<Value> {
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
            if matching_pin(&state["pins"][id], id) {
                return Some(state["pins"][id].clone());
            }
            if let Some(resources) = state["resources"]["PinResource"].as_object()
                && let Some(item) = resources
                    .values()
                    .map(|resource| &resource["data"])
                    .find(|row| matching_pin(row, id))
            {
                return Some(item.clone());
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
    let video = meta
        .get("og:video:secure_url")
        .or_else(|| meta.get("og:video:url"))
        .or_else(|| meta.get("og:video"));
    let list = video.map(|url| json!({"og":{
        "url":decode_meta(url), "width":meta.get("og:video:width"), "height":meta.get("og:video:height")
    }}));
    Some(json!({
        "id":id,
        "images":{"orig":{"url":meta.get("og:image"),"width":meta.get("og:image:width"),"height":meta.get("og:image:height")}},
        "title":meta.get("og:title").map(|s| decode_meta(s)),
        "alt_text":meta.get("og:image:alt").or_else(|| meta.get("og:description")).map(|s| decode_meta(s)),
        "videos":{"video_list":list},
        "is_video":video.is_some() || meta.get("og:type").is_some_and(|t| t.starts_with("video")),
    }))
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

    fn filter(media: Media, min_side: u32) -> Filter {
        Filter {
            media: Some(media),
            min_side,
        }
    }

    #[test]
    fn short_edge_and_motion_filters_preserve_pin_order_without_upsampling() {
        let rows = json!([
            {"type":"pin","id":"wide","images":{"orig":{"url":"https://i.pinimg.com/originals/a.jpg","width":4000,"height":250}}},
            {"type":"pin","id":"tall","images":{"orig":{"url":"https://i.pinimg.com/originals/b.png","width":"1080","height":1920}}},
            {"type":"pin","id":"gif","images":{"orig":{"url":"https://i.pinimg.com/originals/c.gif","width":800,"height":600}}},
            {"type":"pin","id":"cover","is_video":true,"images":{"orig":{"url":"https://i.pinimg.com/originals/d.jpg","width":1200,"height":1200}}},
            {"type":"pin","id":"video","videos":{"video_list":{
                "a":{"url":"https://v1.pinimg.com/videos/360p/demo.mp4","width":360,"height":640},
                "b":{"url":"https://v1.pinimg.com/videos/hd/demo.mp4","width":"720","height":1280},
                "c":{"url":"https://example.com/demo.mp4","width":3840,"height":2160}
            }}}
        ]);
        for (media, min_side, expected) in [
            (Media::Image, 1080, vec!["tall"]),
            (Media::Animation, 1, vec!["gif"]),
            (Media::Video, 1, vec!["video"]),
            (Media::Motion, 600, vec!["gif", "video"]),
            (Media::All, 720, vec!["tall", "cover", "video"]),
        ] {
            let items = collect_pins(&rows, 5, filter(media, min_side), &mut |_| panic!()).unwrap();
            assert_eq!(
                items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
                expected
            );
            let preview = json!({"items":items});
            assert_eq!(Plan::parse(&preview, false).unwrap().items, items);
        }
        let items = collect_pins(&rows, 5, filter(Media::Motion, 1), &mut |_| panic!()).unwrap();
        assert_eq!(items[0].kind, "animation");
        assert_eq!(items[1].kind, "video");
        assert_eq!(items[1].src, "https://v1.pinimg.com/videos/hd/demo.mp4");
        assert!(collect_pins(&rows, 5, filter(Media::Motion, 721), &mut |_| panic!()).is_err());
    }

    #[test]
    fn story_uses_actual_hls_rendition_and_stops_on_denial() {
        let row = json!({
            "type":"pin","id":"e1_sample",
            "images":{"orig":{"url":"https://i.pinimg.com/originals/cover.jpg","width":1080,"height":1920}},
            "videos":{"video_list":{"small":{"url":"https://v1.pinimg.com/videos/small.mp4","width":360,"height":640}}},
            "story_pin_data":{"pages":[{"blocks":[{},{"video":{"video_list":{
                "hls":{"url":"https://v1.pinimg.com/videos/master.m3u8","width":240,"height":320}
            }}}]}]}
        });
        let mut get = |url: &str| {
            Ok(match url {
            "https://v1.pinimg.com/videos/master.m3u8" => "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=2000,RESOLUTION=720x1280,CODECS=\"avc1.64001F\"\nmain.m3u8",
            "https://v1.pinimg.com/videos/main.m3u8" => "#EXTM3U\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-MAP:URI=\"x.cmfv\",BYTERANGE=\"100@0\"\n#EXTINF:2\n#EXT-X-BYTERANGE:200@120\nx.cmfv\n#EXT-X-ENDLIST",
            _ => panic!("Unexpected request {url}")
        }.to_owned())
        };
        let item = select_pin(&row, filter(Media::Video, 720), &mut get)
            .unwrap()
            .unwrap();
        assert_eq!(item.src, "https://v1.pinimg.com/videos/x.cmfv");
        assert_eq!(
            (item.width, item.height, item.expected_bytes),
            (720, 1280, Some(320))
        );
        assert_eq!(Item::parse(&json!(item)).unwrap(), item);
        assert!(
            select_pin(&row, filter(Media::All, 1080), &mut get)
                .unwrap()
                .is_none()
        );
        let cover = select_pin(&row, Filter::default(), &mut |_| panic!())
            .unwrap()
            .unwrap();
        assert_eq!(cover.kind, "video_cover");
        for status in [401, 403, 429] {
            let mut calls = 0;
            let err = collect_pins(&json!([row, row]), 2, filter(Media::All, 0), &mut |_| {
                calls += 1;
                Err(NetworkError {
                    status: Some(status),
                    reason: "denied",
                }
                .into())
            })
            .unwrap_err();
            assert_eq!(
                err.downcast_ref::<NetworkError>().unwrap().status,
                Some(status)
            );
            assert_eq!(calls, 1);
        }
    }

    #[test]
    fn single_pin_prefers_the_matching_video_over_posters_or_recommendations() {
        let url = "https://www.pinterest.com/pin/123/";
        let head = r#"<head><meta property="og:url" content="https://www.pinterest.com/pin/123/"><meta property="og:type" content="video.other"><meta property="og:image" content="https://i.pinimg.com/originals/c.jpg"><meta property="og:image:width" content="1200"><meta property="og:image:height" content="1500"></head>"#;
        let movie = json!({"id":"123","videos":{"video_list":{"v":{"url":"https://v1.pinimg.com/videos/hd.mp4","width":1080,"height":1920}}}});
        let plan = search(url, 1, filter(Media::Video, 720), &mut |s| {
            if s == url {
                return Ok(head.to_owned());
            }
            assert!(s.starts_with("https://www.pinterest.com/resource/PinResource/"));
            Ok(json!({"resource_response":{"data":movie}}).to_string())
        })
        .unwrap();
        assert_eq!(plan.items[0].kind, "video");
        assert_eq!(plan.items[0].width, 1080);
        let props = json!({"initialReduxState":{"pins":{"123":movie}}});
        let html = format!(r#"<script id="__PWS_INITIAL_PROPS__">{props}</script>"#);
        let result = search(url, 1, filter(Media::Motion, 0), &mut |s| {
            assert_eq!(s, url);
            Ok(html.clone())
        })
        .unwrap();
        assert_eq!(plan, result);
        assert!(pin_page_row(&html, "456").is_none());
    }

    #[test]
    fn requests_only_the_preview_limit_for_search_and_boards() {
        let query = ["BaseSearchResource"].as_slice();
        let board = ["BoardResource", "BoardFeedResource"].as_slice();
        // 上游多返回时按上限截断，少返回时不追加请求。
        for (input, limit, available, expected_calls) in [
            ("引导页", 6, 7, query),
            (
                "https://www.pinterest.com/search/pins/?q=design",
                12,
                4,
                query,
            ),
            ("https://www.pinterest.com/demo/layout/", 1, 2, board),
            ("poster", 50, 50, query),
        ] {
            let pins: Vec<_> = (1..=available)
                .map(|id| {
                    let url = format!("https://i.pinimg.com/originals/{id}.jpg");
                    json!({
                        "type":"pin", "id":id,
                        "images":{"orig":{"url":url, "width":3, "height":2}}
                    })
                })
                .collect();
            let mut calls = Vec::new();
            let plan = search(input, limit, Filter::default(), &mut |url| {
                let url = Url::parse(url)?;
                let name = url.path().split('/').nth(2).unwrap();
                calls.push(name.to_owned());
                let data = if name == "BoardResource" {
                    json!({"id":"123"})
                } else {
                    let (_, data) = url.query_pairs().find(|(k, _)| k == "data").unwrap();
                    let params: Value = serde_json::from_str(&data)?;
                    assert_eq!(params["options"]["page_size"], limit, "{name}");
                    match name {
                        "BaseSearchResource" => json!({"results":pins}),
                        "BoardFeedResource" => json!(pins),
                        _ => panic!("Unexpected resource {name}"),
                    }
                };
                Ok(json!({"resource_response":{"data":data}}).to_string())
            })
            .unwrap();
            let shown = limit.min(available);
            assert_eq!(plan.items.len(), shown);
            assert_eq!(plan.items.last().unwrap().id, shown.to_string());
            assert_eq!(calls, expected_calls);
        }
    }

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
        let items = collect_pins(&data, 3, Filter::default(), &mut |_| panic!()).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "视频");
        assert_eq!(items[0].id, "e1_AfqP-xyz");
        assert_eq!(items[0].kind, "video_cover");
        assert_eq!(items[0].link, "https://example.com/a");
    }

    #[test]
    fn requires_a_matching_pin_id_and_an_original_image() {
        let pin_page_item = |html: &str, id: &str| parse_image(&pin_page_row(html, id)?, false);
        let meta = r#"<head><meta property="og:url" content="https://www.pinterest.com/pin/123/"><meta content='https://i.pinimg.com/originals/ab/cd/ef/abcdef.jpg' property='og:image'><meta property="og:image:width" content="10"><meta property="og:image:height" content="20"><meta property="og:title" content="一 &amp; 二"></head>"#;
        assert_eq!(pin_page_item(meta, "123").unwrap().title, "一 & 二");
        assert!(pin_page_item(meta, "456").is_none());
        assert!(pin_page_item(&meta.replace("/originals/", "/736x/"), "123").is_none());
        let unrelated = json!({"id":"456","images":{"orig":{"url":"https://i.pinimg.com/originals/ab/cd/ef/abcdef.jpg","width":10,"height":20}}});
        assert!(!matching_pin(&unrelated, "123"));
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
