// the phone's web modules (docs/notes/modules.md in that repo), services that answer a few plain calls with songs, lyrics and song info, and looks aren't part of the desktop

use crate::lyrics::models::{Lyrics, LyricsProvider};
use crate::lyrics::parser::LyricsParser;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

const ASK_TIMEOUT: Duration = Duration::from_secs(10);

// a setting a module asks people for, every value goes along as a query parameter on each call
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Setting {
    pub key: String,
    pub label: String,
    // select, toggle or text
    pub kind: String,
    pub default: String,
    pub options: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Module {
    // web. plus the manifest's id, so a module can never stand in for a built in one
    pub id: String,
    pub base: String,
    pub name: String,
    pub version: String,
    pub description: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    // what it does, search and stream for songs, lyrics, metadata
    pub resources: Vec<String>,
    #[serde(default)]
    pub settings: Vec<Setting>,
    #[serde(default)]
    pub values: BTreeMap<String, String>,
    pub enabled: bool,
    pub added_at: i64,
}

impl Module {
    pub fn plays_songs(&self) -> bool {
        self.resources.iter().any(|r| r == "search" || r == "stream")
    }

    pub fn has_lyrics(&self) -> bool {
        self.resources.iter().any(|r| r == "lyrics")
    }

    // every setting's value (or its default), sent with each call
    fn params(&self) -> Vec<(String, String)> {
        self.settings.iter().map(|s| (s.key.clone(), self.values.get(&s.key).cloned().unwrap_or_else(|| s.default.clone()))).collect()
    }

    fn url(&self, path: &str) -> String {
        format!("{}/{}", self.base.trim_end_matches('/'), path.trim_start_matches('/'))
    }
}

// the song mochy wants, as a module is asked about it
#[derive(Clone, Debug)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_secs: Option<i64>,
}

// a stream a module found, ready to download and play
#[derive(Clone, Debug)]
pub struct Found {
    pub url: String,
    pub module: String,
    pub format: String,
}

fn store_path(dir: &Path) -> PathBuf {
    dir.join("modules.json")
}

pub fn load(dir: &Path) -> Vec<Module> {
    std::fs::read_to_string(store_path(dir)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save(dir: &Path, modules: &[Module]) -> Result<(), String> {
    let json = serde_json::to_string_pretty(modules).map_err(|_| "Couldn't save the modules.".to_string())?;
    let tmp = store_path(dir).with_extension("json.tmp");
    std::fs::write(&tmp, json).and_then(|_| std::fs::rename(&tmp, store_path(dir))).map_err(|_| "Couldn't save the modules.".to_string())
}

// a pasted link, either the service's base or its manifest.json, read into a module ready to add
pub async fn fetch(http: &reqwest::Client, link: &str) -> Result<Module, String> {
    let link = link.trim().trim_end_matches('/');
    if !(link.starts_with("https://") || link.starts_with("http://")) {
        return Err("That isn't a link. Paste the module's address, starting with https://.".into());
    }
    let (manifest_url, base) = match link.strip_suffix("/manifest.json") {
        Some(base) => (link.to_string(), base.to_string()),
        None => (format!("{link}/manifest.json"), link.to_string()),
    };
    let response = http.get(&manifest_url).timeout(ASK_TIMEOUT).send().await.map_err(|_| "Couldn't reach that module. Check the link and your connection.".to_string())?;
    if !response.status().is_success() {
        return Err("That link doesn't have a module behind it.".into());
    }
    let m: Value = response.json().await.map_err(|_| "That link doesn't have a module manifest.".to_string())?;
    parse_manifest(&m, &base)
}

fn parse_manifest(m: &Value, base: &str) -> Result<Module, String> {
    let text = |k: &str| m.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let resources: Vec<String> = m
        .get("resources")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|r| r.as_str().map(str::to_string).or_else(|| r.get("name").and_then(Value::as_str).map(str::to_string)))
        .map(|r| r.to_lowercase())
        .collect();
    let has_look = m.get("look").is_some_and(|l| l.as_object().is_some_and(|o| !o.is_empty())) || m.get("player").is_some() || m.get("players").is_some();
    // a website's own install manifest has a name too, but nothing a music app can use
    let pwa = ["start_url", "display", "short_name", "icons"].iter().any(|k| m.get(*k).is_some());
    if pwa && resources.is_empty() && !has_look {
        return Err("That's a website, not a Mochy module.".into());
    }
    if resources.is_empty() && has_look {
        return Err("This module only changes how the app looks, which the desktop app doesn't do.".into());
    }
    let raw_id = text("id").ok_or("This module's manifest has no id.")?;
    let name = text("name").unwrap_or_else(|| raw_id.clone());
    // a manifest that lists nothing is taken as a song source, like the phone does
    let resources = if resources.is_empty() { vec!["search".into(), "stream".into()] } else { resources };
    let settings = m
        .get("settings")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let key = s.get("key")?.as_str()?.to_string();
            let options: Vec<String> = s
                .get("options")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|o| o.as_str().map(str::to_string).or_else(|| o.get("value").and_then(|v| v.as_str().map(str::to_string).or_else(|| Some(v.to_string())))))
                .collect();
            let default = s.get("default").map(|d| d.as_str().map(str::to_string).unwrap_or_else(|| d.to_string())).or_else(|| options.first().cloned()).unwrap_or_default();
            let kind = match s.get("type").and_then(Value::as_str).map(str::to_lowercase).as_deref() {
                Some("select" | "list" | "choice") => "select",
                Some("toggle" | "switch" | "bool" | "boolean") => "toggle",
                Some(_) => "text",
                None if !options.is_empty() => "select",
                None if default == "true" || default == "false" => "toggle",
                None => "text",
            };
            let label = s.get("label").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| key.clone());
            Some(Setting { key, label, kind: kind.into(), default, options })
        })
        .collect();
    let icon = text("icon").map(|i| if i.starts_with("http") { i } else { format!("{}/{}", base.trim_end_matches('/'), i.trim_start_matches('/')) });
    Ok(Module {
        id: format!("web.{raw_id}"),
        base: base.to_string(),
        name,
        version: text("version").unwrap_or_else(|| "1.0".into()),
        description: text("description").unwrap_or_default(),
        author: text("author"),
        icon,
        resources,
        settings,
        values: BTreeMap::new(),
        enabled: true,
        added_at: chrono::Utc::now().timestamp_millis(),
    })
}

// asks a lyrics module about a song, timed lyrics come as lrc and plain ones as text
pub async fn lyrics(http: &reqwest::Client, module: &Module, track: &Track) -> Option<Lyrics> {
    let mut query = vec![("title".to_string(), track.title.clone()), ("artist".to_string(), track.artist.clone())];
    if let Some(a) = &track.album {
        query.push(("album".into(), a.clone()));
    }
    if let Some(d) = track.duration_secs {
        query.push(("duration".into(), d.to_string()));
    }
    query.extend(module.params());
    let response = http.get(module.url("lyrics")).query(&query).timeout(ASK_TIMEOUT).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let body = response.text().await.ok()?;
    let (synced, plain) = match serde_json::from_str::<Value>(&body) {
        Ok(v) => {
            let pick = |keys: &[&str]| keys.iter().find_map(|k| v.get(*k).and_then(Value::as_str).filter(|s| !s.trim().is_empty()).map(str::to_string));
            (pick(&["syncedLyrics", "lrc"]), pick(&["plainLyrics", "lyrics"]))
        }
        Err(_) => (None, Some(body)),
    };
    let mut found = match (synced, plain) {
        (Some(lrc), _) => LyricsParser::parse(&lrc, LyricsProvider::Module),
        (None, Some(text)) => LyricsParser::parse(&text, LyricsProvider::Module).or_else(|| LyricsParser::plain(&text, LyricsProvider::Module)),
        _ => None,
    }?;
    if found.lines.is_empty() {
        return None;
    }
    found.provider_name = module.name.clone();
    Some(found)
}

// asks a song module for the same recording, a search, the closest match by name and length, then its stream
pub async fn find_stream(http: &reqwest::Client, module: &Module, track: &Track) -> Option<Found> {
    let q = format!("{} {}", track.artist, track.title);
    let mut query = vec![("q".to_string(), q)];
    query.extend(module.params());
    let found: Value = http.get(module.url("search")).query(&query).timeout(ASK_TIMEOUT).send().await.ok()?.json().await.ok()?;
    let tracks = found.get("tracks").or_else(|| found.get("results")).and_then(Value::as_array)?;
    let wanted = norm(&track.title);
    let best = tracks.iter().filter_map(|t| {
        let title = norm(t.get("title")?.as_str()?);
        let artist = norm(t.get("artist").and_then(Value::as_str).unwrap_or(""));
        if !(title.contains(&wanted) || wanted.contains(&title)) {
            return None;
        }
        // a live take or a remix runs a different length, so the length has to agree too
        let length = t.get("duration").and_then(Value::as_f64);
        if let (Some(have), Some(want)) = (length, track.duration_secs) {
            if (have - want as f64).abs() > 4.0 {
                return None;
            }
        }
        let artist_ok = artist.is_empty() || norm(&track.artist).split(' ').any(|w| w.len() > 1 && artist.contains(w));
        artist_ok.then_some(t)
    }).next()?;
    let direct = best.get("streamURL").or_else(|| best.get("streamUrl")).and_then(Value::as_str).map(str::to_string);
    let (url, format) = match direct {
        Some(u) => (u, String::new()),
        None => {
            let id = best.get("id").map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))?;
            let stream: Value = http.get(module.url(&format!("stream/{id}"))).query(&module.params()).timeout(ASK_TIMEOUT).send().await.ok()?.json().await.ok()?;
            if stream.get("encrypted").and_then(Value::as_bool) == Some(true) {
                return None;
            }
            let format = stream.get("format").or_else(|| stream.get("codec")).and_then(Value::as_str).unwrap_or("").to_lowercase();
            // segmented streams need a player this app doesn't have yet
            if ["hls", "m3u8", "dash", "mpd"].iter().any(|f| format.contains(f)) {
                return None;
            }
            (stream.get("url")?.as_str()?.to_string(), format)
        }
    };
    Some(Found { url, module: module.name.clone(), format })
}

fn norm(s: &str) -> String {
    s.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifests_turn_into_modules() {
        let m = serde_json::json!({ "id": "my-flac", "name": "My FLAC", "version": "1.2", "resources": ["search", "stream", "lyrics"], "settings": [{ "key": "quality", "options": ["LOSSLESS", "HIGH"] }] });
        let module = parse_manifest(&m, "https://example.com/api").unwrap();
        assert_eq!(module.id, "web.my-flac");
        assert!(module.plays_songs() && module.has_lyrics());
        assert_eq!(module.settings[0].kind, "select");
        assert_eq!(module.settings[0].default, "LOSSLESS");
    }

    #[test]
    fn websites_and_looks_are_turned_away() {
        let site = serde_json::json!({ "name": "Some site", "start_url": "/", "display": "standalone" });
        assert!(parse_manifest(&site, "https://x.y").is_err());
        let look = serde_json::json!({ "id": "pink", "name": "Pink", "look": { "accentColor": "#ff00aa" } });
        assert!(parse_manifest(&look, "https://x.y").is_err());
    }
}
