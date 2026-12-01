// animated covers from the phone (AppleMusicCanvasProvider and MonochromeApiCanvas), finding a song's motion artwork and streaming looping 512x512 rgba frames into one reused gpu texture

use crate::backend::Wake;
use crate::gfx::{Gpu, ImageId, Renderer};
use mochy_core::youtube::models::SongItem;
use serde_json::Value;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

const FRAME_SIZE: u32 = 512;

// the android provider's apple music web token as a fallback, refreshed from music.apple.com when needed
const FALLBACK_APPLE_TOKEN: &str = "eyJ0eXAiOiJKV1QiLCJhbGciOiJFUzI1NiIsImtpZCI6IldlYlBsYXlLaWQifQ.eyJpc3MiOiJBTVBXZWJQbGF5IiwiaWF0IjoxNzgxMDMyODU1LCJleHAiOjE3ODQwNTY4NTUsInJvb3RfaHR0cHNfb3JpZ2luIjpbImFwcGxlLmNvbSJdfQ.fiMFcJWkfSlxKP9NVA0UW9CbItD1Rge0SISuepz203XcpU762OqdCpU9M-YkmtKkjRmaIWtjsfGgqZPrlMonpA";

const TIDAL_INSTANCES: &[&str] = &[
    "https://eu-central.monochrome.tf/",
    "https://us-west.monochrome.tf/",
    "https://arran.monochrome.tf/",
    "https://api.monochrome.tf/",
];

// the web player's token and when it runs out, the bundled fallback is never kept so a failed fetch is tried again next time
static APPLE_TOKEN: OnceLock<tokio::sync::RwLock<Option<(String, u64)>>> = OnceLock::new();

// a token is swapped this long before it runs out, so a lookup never starts with one about to expire
const TOKEN_MARGIN_SECS: u64 = 600;
const TOKEN_GUESS_SECS: u64 = 6 * 3600;

// finds an animated cover url (hls m3u8 or mp4) for an album or playlist using apple music + tidal
async fn lookup_album_canvas_url(http: &reqwest::Client, title: &str, artist: &str) -> Option<String> {
    let clean_title = clean_song_title(title);
    let clean_artist = clean_artist_name(artist);
    if clean_title.chars().count() < 2 {
        return None;
    }
    let query = if clean_artist.is_empty() || clean_title.to_lowercase().contains(&clean_artist.to_lowercase()) {
        clean_title.clone()
    } else {
        format!("{clean_artist} {clean_title}")
    };
    let search = [("term", query.as_str()), ("types", "albums"), ("limit", "6"), ("extend", "editorialVideo")];
    let root = apple_get(http, "https://amp-api.music.apple.com/v1/catalog/us/search", &search).await?;
    for item in root.pointer("/results/albums/data")?.as_array()? {
        let Some(attrs) = item.get("attributes") else { continue };
        let name = attrs.get("name").and_then(Value::as_str).unwrap_or("");
        let r_artist = attrs.get("artistName").and_then(Value::as_str).unwrap_or("");
        if !same_song(name, &clean_title) {
            continue;
        }
        if !clean_artist.is_empty() && !same_artist(r_artist, &clean_artist) {
            continue;
        }
        if let Some(url) = attrs.get("editorialVideo").and_then(extract_editorial_video) {
            return Some(url);
        }
    }
    None
}

// an artist's moving banner, still banner, bio and newest release from apple music (AppleMusicArtistBackgroundProvider)
#[derive(Clone, Debug, Default)]
pub struct ArtistEditorial {
    pub video: Option<String>,
    // an mzstatic template with a {w}x{h} slot, sized by apple_art
    pub banner: Option<String>,
    pub bio: Option<String>,
    pub latest: Option<AppleRelease>,
}

#[derive(Clone, Debug)]
pub struct AppleRelease {
    pub name: String,
    pub date: Option<String>,
    pub artwork: Option<String>,
    pub single: bool,
}

// a sized link from apple's artwork template
pub fn apple_art(template: &str, w: u32, h: u32) -> String {
    template.replace("{w}", &w.to_string()).replace("{h}", &h.to_string()).replace("{f}", "jpg").replace("{c}", "cc")
}

pub async fn lookup_artist_editorial(http: &reqwest::Client, name: &str) -> Option<ArtistEditorial> {
    let wanted = norm(name);
    if wanted.chars().count() < 2 {
        return None;
    }
    let found = apple_get(http, "https://amp-api.music.apple.com/v1/catalog/us/search", &[("term", name), ("types", "artists"), ("limit", "5")]).await?;
    let mut scored: Vec<(i32, String)> = found
        .pointer("/results/artists/data")?
        .as_array()?
        .iter()
        .filter_map(|item| {
            let got = norm(item.pointer("/attributes/name")?.as_str()?);
            let score = if got == wanted {
                10
            } else if got.contains(&wanted) || wanted.contains(&got) {
                5
            } else {
                return None;
            };
            Some((score, item.get("id")?.as_str()?.to_string()))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    for (score, id) in scored {
        let url = format!("https://amp-api.music.apple.com/v1/catalog/us/artists/{id}");
        let root = apple_get(http, &url, &[("extend", "editorialVideo,editorialArtwork,artistBio"), ("views", "latest-release")]).await?;
        let artist = root.pointer("/data/0")?;
        let attrs = artist.get("attributes")?;
        let video = attrs.get("editorialVideo");
        let art = attrs.get("editorialArtwork");
        let motion = |keys: &[&str]| keys.iter().find_map(|k| video?.get(*k)?.get("video")?.as_str().map(str::to_string));
        let wide = motion(&["motionArtistWide16x9", "motionArtistFullscreen16x9", "motionDetailRaw", "motionArtistSquare1x1"]);
        let banner = ["bannerUber", "storeFlowcase", "subscriptionHero", "originalFlowcaseBrick"].iter().find_map(|k| art?.get(*k)?.get("url")?.as_str().map(str::to_string));
        let bio = attrs.get("artistBio").and_then(Value::as_str).map(plain_text).filter(|b| !b.is_empty());
        let latest = artist.pointer("/views/latest-release/data/0/attributes").and_then(|r| {
            let name = r.get("name")?.as_str()?;
            let name = name.trim_end_matches(" - Single").trim_end_matches(" - EP").to_string();
            Some(AppleRelease {
                name,
                date: r.get("releaseDate").and_then(Value::as_str).map(str::to_string),
                artwork: r.pointer("/artwork/url").and_then(Value::as_str).map(str::to_string),
                single: r.get("isSingle").and_then(Value::as_bool).unwrap_or(false),
            })
        });
        let editorial = ArtistEditorial { video: wide, banner, bio, latest };
        if score == 10 || editorial.video.is_some() || editorial.banner.is_some() {
            return Some(editorial);
        }
    }
    None
}

// apple's bios are bits of html with line breaks, the odd tag and a few entities
fn plain_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for c in html.replace("<br>", "\n").replace("<br/>", "\n").replace("<br />", "\n").chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&").replace("&quot;", "\"").replace("&#39;", "'").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").trim().to_string()
}

// finds an animated cover url (hls m3u8 or mp4) using the phone's apple music + tidal lookup
async fn lookup_canvas_url(http: &reqwest::Client, title: &str, artist: &str, album: Option<&str>, duration_sec: Option<i64>) -> Option<String> {
    let clean_title = clean_song_title(title);
    let clean_artist = clean_artist_name(artist);
    if clean_title.chars().count() < 2 || clean_artist.chars().count() < 2 {
        return None;
    }
    if let Some(url) = lookup_apple(http, &clean_title, &clean_artist, album, duration_sec).await {
        return Some(url);
    }
    let found = lookup_tidal(http, &clean_title, &clean_artist, album, duration_sec).await;
    if found.is_none() {
        eprintln!("No animated cover for \"{clean_title}\" by {clean_artist}.");
    }
    found
}

// apple's motion covers are an hls list of sizes up to 4k hevc, and the smallest h.264 one that still covers what we draw is far lighter to fetch and decode
async fn light_variant(http: &reqwest::Client, url: &str, side: u32) -> String {
    if !url.contains(".m3u8") {
        return url.to_string();
    }
    let list = match http.get(url).timeout(Duration::from_secs(8)).send().await {
        Ok(resp) if resp.status().is_success() => resp.text().await.unwrap_or_default(),
        _ => String::new(),
    };
    pick_variant(url, &list, side).unwrap_or_else(|| url.to_string())
}

// each stream's codec, short side, bitrate and link from a master playlist, then the pick
fn pick_variant(master: &str, list: &str, side: u32) -> Option<String> {
    let mut found: Vec<(bool, u32, u64, String)> = Vec::new();
    let mut lines = list.lines().map(str::trim);
    while let Some(line) = lines.next() {
        let Some(attrs) = line.strip_prefix("#EXT-X-STREAM-INF:") else { continue };
        let Some(uri) = lines.by_ref().find(|l| !l.is_empty() && !l.starts_with('#')) else { break };
        let short = hls_attr(attrs, "RESOLUTION")
            .and_then(|r| r.split_once('x'))
            .and_then(|(w, h)| Some(w.parse::<u32>().ok()?.min(h.parse().ok()?)))
            .unwrap_or(0);
        let avc = hls_attr(attrs, "CODECS").is_some_and(|c| c.contains("avc1"));
        let rate = hls_attr(attrs, "BANDWIDTH").and_then(|b| b.parse().ok()).unwrap_or(u64::MAX);
        found.push((avc, short, rate, resolve_link(master, uri)));
    }
    // h.264 when there is any, since every ffmpeg decodes it cheaply while hevc and dolby vision cost several times more
    let any_avc = found.iter().any(|v| v.0);
    let pool: Vec<&(bool, u32, u64, String)> = found.iter().filter(|v| v.0 || !any_avc).collect();
    pool.iter()
        .filter(|v| v.1 >= side)
        .min_by_key(|v| (v.1, v.2))
        .or_else(|| pool.iter().max_by_key(|v| (v.1, std::cmp::Reverse(v.2))))
        .map(|v| v.3.clone())
}

// one attribute from an hls tag, where quoted values can hold commas
fn hls_attr<'a>(attrs: &'a str, key: &str) -> Option<&'a str> {
    let mut rest = attrs;
    while !rest.is_empty() {
        let (name, after) = rest.split_once('=')?;
        let (value, next) = match after.strip_prefix('"') {
            Some(quoted) => {
                let end = quoted.find('"')?;
                (&quoted[..end], quoted[end + 1..].trim_start_matches(','))
            }
            None => after.split_once(',').unwrap_or((after, "")),
        };
        if name.trim() == key {
            return Some(value);
        }
        rest = next;
    }
    None
}

// a playlist's link made whole against the playlist it came from
fn resolve_link(base: &str, link: &str) -> String {
    if link.starts_with("http://") || link.starts_with("https://") {
        return link.to_string();
    }
    let base = base.split(['?', '#']).next().unwrap_or(base);
    if let Some(path) = link.strip_prefix('/') {
        let origin_end = base.find("://").map_or(0, |i| i + 3);
        let host_end = base[origin_end..].find('/').map_or(base.len(), |i| origin_end + i);
        return format!("{}/{path}", &base[..host_end]);
    }
    match base.rfind('/') {
        Some(i) => format!("{}/{link}", &base[..i]),
        None => link.to_string(),
    }
}

async fn apple_token(http: &reqwest::Client) -> String {
    let lock = APPLE_TOKEN.get_or_init(|| tokio::sync::RwLock::new(None));
    let now = unix_secs();
    if let Some((tok, expires)) = lock.read().await.clone() {
        if now + TOKEN_MARGIN_SECS < expires {
            return tok;
        }
    }
    match fetch_apple_web_token(http).await {
        Some((tok, expires)) => {
            *lock.write().await = Some((tok.clone(), expires));
            tok
        }
        None => {
            eprintln!("Couldn't get a fresh Apple Music token, so animated covers may not load.");
            FALLBACK_APPLE_TOKEN.to_string()
        }
    }
}

// apple turned the token down, so the next lookup fetches a new one instead of failing the same way
async fn forget_apple_token() {
    if let Some(lock) = APPLE_TOKEN.get() {
        *lock.write().await = None;
    }
}

// the token the web player itself uses, picked out of its script the way the phone does, issued for AMPWebPlay and not expired
async fn fetch_apple_web_token(http: &reqwest::Client) -> Option<(String, u64)> {
    let html = http
        .get("https://music.apple.com/us/browse")
        .header("User-Agent", "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36")
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .ok()?
        .text()
        .await
        .ok()?;
    let now = unix_secs();
    for part in html.split("/assets/index").skip(1).take(4) {
        let Some(end) = part.find(".js") else { continue };
        let path = format!("https://music.apple.com/assets/index{}.js", &part[..end]);
        let Ok(resp) = http.get(&path).timeout(Duration::from_secs(15)).send().await else { continue };
        let Ok(js) = resp.text().await else { continue };
        for cand in js.split("eyJ").skip(1) {
            let tail: String = cand.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == '.').collect();
            if tail.matches('.').count() != 2 || tail.len() < 80 {
                continue;
            }
            let token = format!("eyJ{tail}");
            let claims = token.split('.').nth(1).and_then(base64url).and_then(|p| serde_json::from_str::<Value>(&p).ok());
            let Some(claims) = claims.filter(|c| c.get("iss").and_then(Value::as_str) == Some("AMPWebPlay")) else { continue };
            let expires = claims.get("exp").and_then(Value::as_u64).unwrap_or(now + TOKEN_GUESS_SECS);
            if expires > now + TOKEN_MARGIN_SECS {
                return Some((token, expires));
            }
        }
    }
    None
}

// one call to apple music's catalog with the web player's token, read as json
async fn apple_get(http: &reqwest::Client, url: &str, query: &[(&str, &str)]) -> Option<Value> {
    let token = apple_token(http).await;
    let resp = http
        .get(url)
        .header("Authorization", format!("Bearer {token}"))
        .header("Origin", "https://music.apple.com")
        .header("Referer", "https://music.apple.com/")
        .query(query)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .ok()?;
    let status = resp.status();
    if matches!(status.as_u16(), 401 | 403) {
        forget_apple_token().await;
    }
    if !status.is_success() {
        eprintln!("Apple Music answered {status} while looking for an animated cover.");
        return None;
    }
    resp.json().await.ok()
}

fn unix_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

// the readable middle of a token, base64 with url safe letters and no padding
fn base64url(text: &str) -> Option<String> {
    let mut bits = 0u32;
    let mut count = 0u32;
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            b'=' => break,
            _ => return None,
        };
        bits = (bits << 6) | v as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    String::from_utf8(out).ok()
}

// what a song search turned up, either the motion cover itself or the album to ask for it
enum AppleHit {
    Video(String),
    Album(String),
}

async fn lookup_apple(http: &reqwest::Client, title: &str, artist: &str, album: Option<&str>, duration_sec: Option<i64>) -> Option<String> {
    let base = if title.to_lowercase().contains(&artist.to_lowercase()) { title.to_string() } else { format!("{artist} {title}") };
    let album = album.map(str::trim).filter(|a| !a.is_empty());
    // youtube often names the album differently from apple, so a search naming it that finds nothing is tried again without it
    let mut queries = Vec::with_capacity(2);
    if let Some(alb) = album.filter(|a| !base.to_lowercase().contains(&a.to_lowercase())) {
        queries.push(format!("{base} {alb}"));
    }
    queries.push(base);
    let mut hit = None;
    for query in &queries {
        hit = apple_song_hit(http, query, title, artist, album, duration_sec).await;
        if hit.is_some() {
            break;
        }
    }
    match hit? {
        AppleHit::Video(url) => Some(url),
        AppleHit::Album(id) => {
            let root = apple_get(http, &format!("https://amp-api.music.apple.com/v1/catalog/us/albums/{id}"), &[("extend", "editorialVideo")]).await?;
            root.pointer("/data/0/attributes/editorialVideo").and_then(extract_editorial_video)
        }
    }
}

// the search result that's really this song, its motion cover if the result carries it, else its best matching album
async fn apple_song_hit(http: &reqwest::Client, query: &str, title: &str, artist: &str, album: Option<&str>, duration_sec: Option<i64>) -> Option<AppleHit> {
    let search = [("term", query), ("types", "songs"), ("limit", "8"), ("extend", "editorialVideo"), ("include", "albums")];
    let root = apple_get(http, "https://amp-api.music.apple.com/v1/catalog/us/search", &search).await?;
    let data = root.pointer("/results/songs/data")?.as_array()?;
    let mut best: Option<(i32, String)> = None;
    for item in data {
        let Some(attrs) = item.get("attributes") else { continue };
        let r_name = attrs.get("name").and_then(Value::as_str).unwrap_or("");
        let r_artist = attrs.get("artistName").and_then(Value::as_str).unwrap_or("");
        let r_album = attrs.get("collectionName").and_then(Value::as_str).unwrap_or("");
        if !same_artist(r_artist, artist) || !same_song(r_name, title) {
            continue;
        }
        if let (Some(want), Some(ms)) = (duration_sec, attrs.get("durationInMillis").and_then(Value::as_f64)) {
            if ((ms / 1000.0) - want as f64).abs() > 12.0 {
                continue;
            }
        }
        let mut score = 10;
        if r_name.eq_ignore_ascii_case(title) {
            score += 10;
        }
        if r_artist.eq_ignore_ascii_case(artist) {
            score += 8;
        }
        if let Some(alb) = album {
            if r_album.eq_ignore_ascii_case(alb) {
                score += 10;
            }
        }
        if let Some(url) = attrs.get("editorialVideo").and_then(extract_editorial_video) {
            return Some(AppleHit::Video(url));
        }
        let album_id = item
            .pointer("/relationships/albums/data/0/id")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| {
                attrs
                    .get("url")
                    .and_then(Value::as_str)
                    .and_then(|u| u.split("/album/").nth(1))
                    .and_then(|rest| rest.split('?').next())
                    .and_then(|rest| rest.rsplit('/').next())
                    .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()))
                    .map(str::to_string)
            });
        if let Some(aid) = album_id {
            if best.as_ref().is_none_or(|(s, _)| score > *s) {
                best = Some((score, aid));
            }
        }
    }
    best.map(|(_, id)| AppleHit::Album(id))
}

fn extract_editorial_video(ev: &Value) -> Option<String> {
    // prefer square motion art first so it fills our square cover cleanly without cropping
    for key in ["motionDetailSquare", "motionDetailRaw", "motionDetailTall", "motionDetailStatic"] {
        let Some(asset) = ev.get(key) else { continue };
        for field in ["video", "videoUrl", "hlsUrl", "url"] {
            if let Some(u) = asset.get(field).and_then(Value::as_str).filter(|s| !s.is_empty()) {
                return Some(u.to_string());
            }
        }
    }
    None
}

async fn lookup_tidal(http: &reqwest::Client, title: &str, artist: &str, album: Option<&str>, duration_sec: Option<i64>) -> Option<String> {
    let query = match album.filter(|a| !a.trim().is_empty()) {
        Some(a) => format!("{artist} - {title} - {a}"),
        None => format!("{artist} - {title}"),
    };
    for base in TIDAL_INSTANCES {
        let Ok(resp) = http
            .get(format!("{base}search/"))
            .query(&[("s", query.as_str())])
            .timeout(Duration::from_secs(6))
            .send()
            .await
        else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(root) = resp.json::<Value>().await else { continue };
        let Some(items) = find_tracks_items(&root) else { continue };
        for track in items {
            let t_title = track.get("title").and_then(Value::as_str).unwrap_or("");
            if !same_song(t_title, title) {
                continue;
            }
            let artists_ok = track
                .get("artists")
                .and_then(Value::as_array)
                .is_some_and(|arr| arr.iter().filter_map(|a| a.get("name").and_then(Value::as_str)).any(|n| same_artist(n, artist)));
            if !artists_ok {
                continue;
            }
            if let (Some(want), Some(dur)) = (duration_sec, track.get("duration").and_then(Value::as_f64)) {
                if (dur - want as f64).abs() > 12.0 {
                    continue;
                }
            }
            if let Some(vc) = track.pointer("/album/videoCover").and_then(Value::as_str) {
                let parts: Vec<&str> = vc.split('-').collect();
                if parts.len() == 5 {
                    return Some(format!(
                        "https://resources.tidal.com/videos/{}/{}/{}/{}/{}/1280x1280.mp4",
                        parts[0], parts[1], parts[2], parts[3], parts[4]
                    ));
                }
            }
        }
    }
    None
}

fn find_tracks_items(v: &Value) -> Option<&Vec<Value>> {
    if let Some(arr) = v.pointer("/data/items").and_then(Value::as_array) {
        return Some(arr);
    }
    if let Some(arr) = v.pointer("/tracks/items").and_then(Value::as_array) {
        return Some(arr);
    }
    if let Some(arr) = v.get("items").and_then(Value::as_array) {
        return Some(arr);
    }
    None
}

// a song's animated cover as a clip on disk, one saved before needs no network at all, else it's looked up and saved
pub async fn song_clip(http: &reqwest::Client, song: &SongItem) -> Option<PathBuf> {
    if let Some(path) = cached_clip(&song.id) {
        return Some(path);
    }
    let album = song.album.as_ref().map(|a| a.name.as_str());
    let url = lookup_canvas_url(http, &song.title, &song.artist_names(), album, song.duration).await?;
    save_clip(http, song.id.clone(), url, FRAME_SIZE, 10).await
}

// an album or playlist's animated cover, by its own name first and then by its first song's
pub async fn collection_clip(http: &reqwest::Client, key: &str, title: &str, artist: &str, first_song: Option<&SongItem>) -> Option<PathBuf> {
    let name = format!("col_{key}");
    if let Some(path) = cached_clip(&name) {
        return Some(path);
    }
    let mut url = lookup_album_canvas_url(http, title, artist).await;
    if url.is_none() {
        if let Some(song) = first_song {
            let album = song.album.as_ref().map(|a| a.name.as_str());
            url = lookup_canvas_url(http, &song.title, &song.artist_names(), album, song.duration).await;
        }
    }
    save_clip(http, name, url?, FRAME_SIZE, 10).await
}

// picks the stream just big enough for side pixels, then lets ffmpeg save this many seconds of it off the async threads
pub async fn save_clip(http: &reqwest::Client, name: String, url: String, side: u32, seconds: u32) -> Option<PathBuf> {
    let url = light_variant(http, &url, side).await;
    tokio::task::spawn_blocking(move || cache_clip_for(&name, &url, seconds)).await.ok().flatten()
}

fn clip_path(name: &str) -> PathBuf {
    let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    std::env::temp_dir().join("mochy-canvas").join(format!("{safe}.mp4"))
}

fn cached_clip(name: &str) -> Option<PathBuf> {
    let path = clip_path(name);
    path.metadata().is_ok_and(|m| m.len() > 8192).then_some(path)
}

// keeps a short stretch of the motion cover as a small mp4, so it loops with no bandwidth after the first time
fn cache_clip_for(name: &str, url: &str, seconds: u32) -> Option<PathBuf> {
    let ffmpeg = ffmpeg()?;
    if let Some(path) = cached_clip(name) {
        return Some(path);
    }
    let dest = clip_path(name);
    let dir = dest.parent()?.to_path_buf();
    let _ = std::fs::create_dir_all(&dir);
    let tmp = dest.with_extension("tmp.mp4");
    let status = quiet(Command::new(ffmpeg))
        .args(["-y", "-loglevel", "error", "-i", url, "-t", &seconds.to_string(), "-an", "-c:v", "copy", "-movflags", "+faststart"])
        .arg(&tmp)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok()?;
    if status.success() && tmp.metadata().is_ok_and(|m| m.len() > 8192) {
        let _ = std::fs::rename(&tmp, &dest);
        prune_cache(&dir, 18);
        return Some(dest);
    }
    eprintln!("ffmpeg couldn't save the animated cover ({status}).");
    let _ = std::fs::remove_file(&tmp);
    None
}

// finds ffmpeg beside the app, on the path, or where the usual installers put it, since an app opened from the finder doesn't see the shell's path
pub fn ffmpeg() -> Option<&'static PathBuf> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            let found = find_ffmpeg();
            if found.is_none() {
                eprintln!("Animated covers need ffmpeg, and it isn't installed. Install it (brew install ffmpeg) to see them.");
            }
            found
        })
        .as_ref()
}

fn find_ffmpeg() -> Option<PathBuf> {
    let name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    let mut places: Vec<PathBuf> = Vec::new();
    if let Some(own) = std::env::var_os("MOCHY_FFMPEG") {
        places.push(PathBuf::from(own));
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)) {
        places.push(dir.join(name));
        places.push(dir.join("../Resources").join(name));
    }
    if let Some(path) = std::env::var_os("PATH") {
        places.extend(std::env::split_paths(&path).map(|d| d.join(name)));
    }
    for dir in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/snap/bin", "/opt/local/bin"] {
        places.push(PathBuf::from(dir).join(name));
    }
    if cfg!(windows) {
        for var in ["LOCALAPPDATA", "USERPROFILE", "ProgramData", "ProgramFiles"] {
            if let Some(base) = std::env::var_os(var).map(PathBuf::from) {
                places.push(base.join("Microsoft/WinGet/Links").join(name));
                places.push(base.join("scoop/shims").join(name));
                places.push(base.join("chocolatey/bin").join(name));
                places.push(base.join("ffmpeg/bin").join(name));
            }
        }
        places.push(PathBuf::from("C:/ffmpeg/bin").join(name));
    }
    places.into_iter().find(|p| p.is_file())
}

// on windows a child program would flash a console window without this
#[cfg(windows)]
fn quiet(mut command: Command) -> Command {
    use std::os::windows::process::CommandExt;
    command.creation_flags(0x0800_0000);
    command
}

#[cfg(not(windows))]
fn quiet(command: Command) -> Command {
    command
}

fn prune_cache(dir: &std::path::Path, keep: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let m = e.metadata().ok()?;
            if m.is_file() { Some((m.modified().ok()?, p)) } else { None }
        })
        .collect();
    if files.len() <= keep {
        return;
    }
    files.sort_by_key(|(t, _)| *t);
    for (_, p) in files.iter().take(files.len() - keep) {
        let _ = std::fs::remove_file(p);
    }
}

// the soft copy mirrored behind the player, 128px and blurred like the phone's 96px reflection, made fresh every frame so it moves as smoothly as the cover
const BG_SIZE: u32 = 128;
const BG_BLUR: usize = 4;
const FRAME_TIME: Duration = Duration::from_micros(41_667);

// plays the looping video at 24fps as premultiplied 512x512 rgba in one reused gpu texture (about 1 mb of ram), resting whenever nothing shows it
pub struct CanvasPlayer {
    song_id: String,
    width: u32,
    height: u32,
    stop: Arc<AtomicBool>,
    visible: Arc<AtomicBool>,
    background: Arc<AtomicBool>,
    latest: Arc<Mutex<Option<Vec<u8>>>>,
    latest_bg: Arc<Mutex<Option<Vec<u8>>>>,
    texture: Option<ImageId>,
    bg_texture: Option<ImageId>,
}

impl CanvasPlayer {
    pub fn start(song_id: String, clip_path: PathBuf, wake: Wake) -> Self {
        Self::start_sized(song_id, clip_path, FRAME_SIZE, FRAME_SIZE, wake)
    }

    // any frame size, cropped from the middle like css object-fit cover, and the soft background copy is only made for square covers
    pub fn start_sized(song_id: String, clip_path: PathBuf, width: u32, height: u32, wake: Wake) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let visible = Arc::new(AtomicBool::new(true));
        let background = Arc::new(AtomicBool::new(false));
        let latest: Arc<Mutex<Option<Vec<u8>>>> = Arc::new(Mutex::new(None));
        let latest_bg: Arc<Mutex<Option<Vec<u8>>>> = Arc::new(Mutex::new(None));
        let (stop_bg, visible_bg, wants_bg, frames, bgs) = (stop.clone(), visible.clone(), background.clone(), latest.clone(), latest_bg.clone());
        let _ = std::thread::Builder::new().name("mochy-canvas".into()).spawn(move || {
            let Some(ffmpeg) = ffmpeg() else { return };
            // frames are paced here rather than by ffmpeg, so a pause doesn't make the clip race to catch up afterwards
            let Ok(mut child) = quiet(Command::new(ffmpeg))
                .args(["-loglevel", "error", "-stream_loop", "-1", "-i"])
                .arg(&clip_path)
                .args(["-an", "-vf", &format!("scale={width}:{height}:force_original_aspect_ratio=increase,crop={width}:{height},fps=24"), "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
            else {
                return;
            };
            let Some(mut out) = child.stdout.take() else {
                let _ = child.kill();
                return;
            };
            let square = width == FRAME_SIZE && height == FRAME_SIZE;
            let mut buf = vec![0u8; (width * height * 4) as usize];
            let mut due = std::time::Instant::now();
            while !stop_bg.load(Ordering::Relaxed) {
                // nothing on screen shows it, so ffmpeg waits on the full pipe and no cpu is spent
                if !visible_bg.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(120));
                    due = std::time::Instant::now();
                    continue;
                }
                if out.read_exact(&mut buf).is_err() {
                    break;
                }
                // video frames are opaque, so they're already premultiplied
                if square && wants_bg.load(Ordering::Relaxed) {
                    if let Ok(mut slot) = bgs.lock() {
                        *slot = Some(soft_copy(&buf));
                    }
                }
                if let Ok(mut slot) = frames.lock() {
                    *slot = Some(buf.clone());
                }
                wake();
                due += FRAME_TIME;
                let now = std::time::Instant::now();
                if due > now {
                    std::thread::sleep(due - now);
                } else {
                    due = now;
                }
            }
            let _ = child.kill();
            let _ = child.wait();
        });
        Self { song_id, width, height, stop, visible, background, latest, latest_bg, texture: None, bg_texture: None }
    }

    pub fn song_id(&self) -> &str {
        &self.song_id
    }

    // whether anything shows the canvas right now, the decoder rests while it's hidden
    pub fn set_visible(&self, on: bool) {
        self.visible.store(on, Ordering::Relaxed);
    }

    // whether the soft copy behind the player is wanted, no frame spends time on it while it's off
    pub fn set_background(&self, on: bool) {
        self.background.store(on, Ordering::Relaxed);
    }

    // uploads any newly decoded frame into the single reused gpu texture and returns its ImageId
    pub fn upload(&mut self, gpu: &Gpu, renderer: &mut Renderer) -> Option<ImageId> {
        let frame = self.latest.lock().ok().and_then(|mut s| s.take());
        if let Some(rgba) = frame {
            match self.texture {
                Some(id) => {
                    renderer.update_image_premul(gpu, id, self.width, self.height, &rgba);
                }
                None => self.texture = Some(renderer.upload_image_premul(gpu, self.width, self.height, &rgba)),
            }
        }
        self.texture
    }

    // the soft copy for the background, uploaded the same way
    pub fn upload_bg(&mut self, gpu: &Gpu, renderer: &mut Renderer) -> Option<ImageId> {
        let frame = self.latest_bg.lock().ok().and_then(|mut s| s.take());
        if let Some(rgba) = frame {
            match self.bg_texture {
                Some(id) => {
                    renderer.update_image_premul(gpu, id, BG_SIZE, BG_SIZE, &rgba);
                }
                None => self.bg_texture = Some(renderer.upload_image_premul(gpu, BG_SIZE, BG_SIZE, &rgba)),
            }
        }
        self.bg_texture
    }

    pub fn dispose(mut self, renderer: &mut Renderer) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(id) = self.texture.take() {
            renderer.remove_image(id);
        }
        if let Some(id) = self.bg_texture.take() {
            renderer.remove_image(id);
        }
    }
}

impl Drop for CanvasPlayer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

// a 512px frame shrunk to 128px by averaging 4x4 blocks, then box-blurred twice, close to a gaussian and far cheaper than blurring on the gpu each frame
fn soft_copy(frame: &[u8]) -> Vec<u8> {
    let n = BG_SIZE as usize;
    let step = FRAME_SIZE as usize / n;
    let mut small = vec![0f32; n * n * 3];
    for y in 0..n {
        for x in 0..n {
            let mut sum = [0u32; 3];
            for dy in 0..step {
                let row = ((y * step + dy) * FRAME_SIZE as usize + x * step) * 4;
                for dx in 0..step {
                    let p = row + dx * 4;
                    sum[0] += frame[p] as u32;
                    sum[1] += frame[p + 1] as u32;
                    sum[2] += frame[p + 2] as u32;
                }
            }
            let k = (step * step) as f32;
            let o = (y * n + x) * 3;
            small[o] = sum[0] as f32 / k;
            small[o + 1] = sum[1] as f32 / k;
            small[o + 2] = sum[2] as f32 / k;
        }
    }
    for _ in 0..2 {
        small = box_blur(&small, n, BG_BLUR);
    }
    small.chunks(3).flat_map(|c| [c[0] as u8, c[1] as u8, c[2] as u8, 255]).collect()
}

// one horizontal and one vertical box pass clamped at the edges, a running sum keeps the cost the same whatever the radius
fn box_blur(src: &[f32], n: usize, r: usize) -> Vec<f32> {
    let mut tmp = vec![0f32; src.len()];
    let mut out = vec![0f32; src.len()];
    let span = (2 * r + 1) as f32;
    for pass in 0..2 {
        let (from, to) = if pass == 0 { (src, &mut tmp) } else { (&tmp[..], &mut out) };
        let at = |a: usize, b: usize| if pass == 0 { (a * n + b) * 3 } else { (b * n + a) * 3 };
        for a in 0..n {
            let mut sum = [0f32; 3];
            for k in 0..=2 * r {
                let i = at(a, k.saturating_sub(r).min(n - 1));
                for ch in 0..3 {
                    sum[ch] += from[i + ch];
                }
            }
            for b in 0..n {
                let o = at(a, b);
                let (leaving, entering) = (at(a, b.saturating_sub(r)), at(a, (b + r + 1).min(n - 1)));
                for ch in 0..3 {
                    to[o + ch] = sum[ch] / span;
                    sum[ch] += from[entering + ch] - from[leaving + ch];
                }
            }
        }
    }
    out
}

fn clean_song_title(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    for (open, close) in [('(', ')'), ('[', ']')] {
        while let (Some(a), Some(b)) = (s.find(open), s.find(close)) {
            if b > a {
                let inner = s[a + 1..b].to_lowercase();
                if inner.contains("feat") || inner.contains("official") || inner.contains("video") || inner.contains("audio") || inner.contains("lyrics") || inner.contains("remaster") {
                    s.replace_range(a..=b, "");
                    continue;
                }
            }
            break;
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clean_artist_name(raw: &str) -> String {
    raw.split([',', '&', '·']).next().unwrap_or(raw).trim().to_string()
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn same_song(a: &str, b: &str) -> bool {
    let (na, nb) = (norm(a), norm(b));
    !na.is_empty() && !nb.is_empty() && (na == nb || na.contains(&nb) || nb.contains(&na))
}

fn same_artist(a: &str, b: &str) -> bool {
    let (na, nb) = (norm(a), norm(b));
    !na.is_empty() && !nb.is_empty() && (na == nb || na.contains(&nb) || nb.contains(&na))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MASTER: &str = "https://mvod.itunes.apple.com/itunes-assets/x/P123.m3u8";
    const LIST: &str = "#EXTM3U\n#EXT-X-INDEPENDENT-SEGMENTS\n\
        #EXT-X-STREAM-INF:BANDWIDTH=11000000,CODECS=\"hvc1.2.4.L150.B0\",RESOLUTION=2160x2160,FRAME-RATE=29.970\nP123_2160.m3u8\n\
        #EXT-X-STREAM-INF:BANDWIDTH=4000000,AVERAGE-BANDWIDTH=3500000,CODECS=\"avc1.640028\",RESOLUTION=1080x1080\nP123_1080.m3u8\n\
        #EXT-X-I-FRAME-STREAM-INF:BANDWIDTH=90000,CODECS=\"avc1.640028\",RESOLUTION=1080x1080,URI=\"iframe.m3u8\"\n\
        #EXT-X-STREAM-INF:BANDWIDTH=1500000,CODECS=\"avc1.64001f\",RESOLUTION=720x720\nP123_720.m3u8\n\
        #EXT-X-STREAM-INF:BANDWIDTH=600000,CODECS=\"avc1.64001e\",RESOLUTION=480x480\n/abs/P123_480.m3u8\n";

    #[test]
    fn picks_the_smallest_h264_stream_that_covers_the_cover() {
        assert_eq!(pick_variant(MASTER, LIST, 512).as_deref(), Some("https://mvod.itunes.apple.com/itunes-assets/x/P123_720.m3u8"));
        assert_eq!(pick_variant(MASTER, LIST, 400).as_deref(), Some("https://mvod.itunes.apple.com/abs/P123_480.m3u8"));
        // nothing is big enough, so the biggest h.264 one wins over the 4k hevc
        assert_eq!(pick_variant(MASTER, LIST, 3000).as_deref(), Some("https://mvod.itunes.apple.com/itunes-assets/x/P123_1080.m3u8"));
        assert_eq!(pick_variant(MASTER, "not a playlist", 512), None);
    }

    #[test]
    fn reads_hls_attributes_with_commas_in_quotes() {
        let attrs = "BANDWIDTH=4000000,AVERAGE-BANDWIDTH=3500000,CODECS=\"avc1.640028,mp4a.40.2\",RESOLUTION=1080x1080";
        assert_eq!(hls_attr(attrs, "BANDWIDTH"), Some("4000000"));
        assert_eq!(hls_attr(attrs, "CODECS"), Some("avc1.640028,mp4a.40.2"));
        assert_eq!(hls_attr(attrs, "RESOLUTION"), Some("1080x1080"));
        assert_eq!(hls_attr(attrs, "FRAME-RATE"), None);
    }

    #[test]
    fn reads_a_token_payload() {
        assert_eq!(base64url("eyJpc3MiOiJBTVBXZWJQbGF5IiwiZXhwIjoxNzg0MDU2ODU1fQ").as_deref(), Some("{\"iss\":\"AMPWebPlay\",\"exp\":1784056855}"));
        assert_eq!(base64url("not base64!"), None);
    }

    #[test]
    fn running_box_blur_keeps_a_flat_colour_flat() {
        let flat = vec![100.0f32; 16 * 16 * 3];
        assert!(box_blur(&flat, 16, 4).iter().all(|v| (v - 100.0).abs() < 0.01));
    }
}
