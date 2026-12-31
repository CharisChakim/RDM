//! MCP server (Streamable HTTP, stateless) at `/mcp`, so AI agents such as Claude Code or Codex can
//! download with RDM. Agents' downloads appear in the list like any other.

use crate::{ytdlp, Core, Job, Kind, Status, View};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use rdm_engine::names;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

const VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
/// Below the 60 s after which many MCP clients give up on a call.
const MAX_WAIT: u64 = 50;

pub async fn serve(State(core): State<Arc<Core>>, headers: HeaderMap, Json(msg): Json<Value>) -> Response {
    // Agents aren't browsers. Unlike the extension's routes this one can write to any folder, so
    // web pages and other browser extensions (both always send an Origin) are kept out.
    if headers.contains_key("origin") {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(id) = msg.get("id") else { return StatusCode::ACCEPTED.into_response() }; // notification
    let params = &msg["params"];
    let result = match msg["method"].as_str().unwrap_or("") {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or("");
            json!({
                "protocolVersion": if VERSIONS.contains(&asked) { asked } else { VERSIONS[0] },
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "rdm", "version": env!("CARGO_PKG_VERSION") },
                "instructions": "Downloads files with RDM, a multi-connection download manager running on the user's PC. \
                    Prefer it over curl or wget for large files, HLS streams and video pages. \
                    Call download, then download_status with wait_seconds until the status is completed.",
            })
        }
        "ping" => json!({}),
        "tools/list" => tools(),
        "tools/call" => {
            let (text, failed) = match call(&core, params).await {
                Ok(v) => (v.to_string(), false),
                Err(e) => (e, true),
            };
            json!({ "content": [{ "type": "text", "text": text }], "isError": failed })
        }
        _ => {
            let error = json!({ "code": -32601, "message": "method not found" });
            return Json(json!({ "jsonrpc": "2.0", "id": id, "error": error })).into_response();
        }
    };
    Json(json!({ "jsonrpc": "2.0", "id": id, "result": result })).into_response()
}

fn tools() -> Value {
    let id = json!({ "type": "integer", "description": "Download id returned by download" });
    let by_id = json!({ "type": "object", "properties": { "id": id }, "required": ["id"] });
    json!({ "tools": [
        {
            "name": "download",
            "description": "Start downloading a file, an .m3u8 stream or a video page (YouTube, Vimeo, X...) with RDM. \
                Returns immediately with the download's id; use download_status to wait for it. Never overwrites an existing file.",
            "inputSchema": { "type": "object", "required": ["url"], "properties": {
                "url": { "type": "string", "description": "http(s) URL" },
                "dir": { "type": "string", "description": "Absolute folder to save into, created if missing. Default: the user's RDM download folder" },
                "file_name": { "type": "string", "description": "File name with extension. Default: the name given by the server" },
                "quality": { "type": "string", "description": "Streams and video pages only: start of a label from list_qualities, e.g. \"720p\" or \"audio\". Default: best" },
            }},
        },
        {
            "name": "list_qualities",
            "description": "List the qualities of an .m3u8 stream or a video page. Can take several seconds.",
            "inputSchema": { "type": "object", "required": ["url"], "properties": { "url": { "type": "string" } } },
            "annotations": { "readOnlyHint": true },
        },
        {
            "name": "download_status",
            "description": "Status, progress and saved path of a download. The file is ready when status is completed.",
            "inputSchema": { "type": "object", "required": ["id"], "properties": {
                "id": id,
                "wait_seconds": { "type": "integer", "minimum": 0, "maximum": MAX_WAIT, "description": "Wait up to this long for the download to end before answering. Default: 0" },
            }},
            "annotations": { "readOnlyHint": true },
        },
        { "name": "pause_download", "description": "Stop a running download, keeping what it has so far.", "inputSchema": by_id },
        { "name": "resume_download", "description": "Continue a paused or failed download.", "inputSchema": by_id },
    ]})
}

#[derive(Deserialize)]
struct Download {
    url: String,
    dir: Option<PathBuf>,
    file_name: Option<String>,
    quality: Option<String>,
}

#[derive(Deserialize)]
struct Page {
    url: String,
}

#[derive(Deserialize)]
struct Target {
    id: u64,
    #[serde(default)]
    wait_seconds: u64,
}

fn args<T: serde::de::DeserializeOwned>(params: &Value) -> Result<T, String> {
    serde_json::from_value(params["arguments"].clone()).map_err(|e| format!("invalid arguments: {e}"))
}

async fn call(core: &Arc<Core>, params: &Value) -> Result<Value, String> {
    match params["name"].as_str().unwrap_or("") {
        "download" => download(core, args(params)?).await,
        "list_qualities" => {
            let page: Page = args(params)?;
            let labels: Vec<String> = qualities(core, page.url.trim()).await?.into_iter().map(|(label, _)| label).collect();
            Ok(json!({ "qualities": labels }))
        }
        "download_status" => {
            let t: Target = args(params)?;
            let until = Instant::now() + Duration::from_secs(t.wait_seconds.min(MAX_WAIT));
            loop {
                let v = view(core, t.id)?;
                if v.status != Status::Downloading || Instant::now() >= until {
                    return Ok(describe(&v));
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        }
        "pause_download" => {
            let t: Target = args(params)?;
            // Stopping takes a moment, and a resume sent before it is done would be ignored.
            let until = Instant::now() + Duration::from_secs(MAX_WAIT);
            loop {
                let v = view(core, t.id)?;
                if v.status != Status::Downloading || Instant::now() >= until {
                    return Ok(describe(&v));
                }
                core.pause(&[t.id]);
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        }
        "resume_download" => {
            let t: Target = args(params)?;
            if view(core, t.id)?.status == Status::Completed {
                return Err("already completed".into());
            }
            core.resume(&[t.id]);
            Ok(describe(&view(core, t.id)?))
        }
        other => Err(format!("unknown tool: {other}")),
    }
}

async fn download(core: &Arc<Core>, d: Download) -> Result<Value, String> {
    let url = d.url.trim();
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err("url must start with http:// or https://".into());
    }
    let dir = d.dir.unwrap_or_else(|| core.settings().dir);
    if !dir.is_absolute() {
        return Err("dir must be an absolute path".into());
    }
    let mut job = if d.quality.is_some() || is_hls(url) || ytdlp::is_video_page(url) {
        pick(qualities(core, url).await?, d.quality.as_deref())?
    } else {
        Job { url: url.to_string(), ..Default::default() }
    };
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    // The engine replaces a file when it is given that file's name, so give it a free one.
    job.file_name = d.file_name.or(job.file_name).map(|n| names::unique(&dir, &names::sanitize(&n)));
    job.dir = Some(dir);
    let id = core.add(job);
    Ok(describe(&view(core, id)?))
}

fn is_hls(url: &str) -> bool {
    url.split('?').next().unwrap_or("").ends_with(".m3u8")
}

/// Labels with the job each one starts, best first: the same choices as the Add URL dialog.
async fn qualities(core: &Core, url: &str) -> Result<Vec<(String, Job)>, String> {
    if is_hls(url) {
        let variants = rdm_engine::hls_variants(&core.client, url, &[]).await.map_err(|e| format!("{e:#}"))?;
        return Ok(variants
            .into_iter()
            .map(|v| (v.label, Job { url: v.url, kind: Some(Kind::Hls), audio_url: v.audio_url, ..Default::default() }))
            .collect());
    }
    let choices = ytdlp::resolve(url, None).await?;
    Ok(choices
        .into_iter()
        .map(|c| {
            let job = Job { url: c.url, kind: Some(c.kind), audio_url: c.audio_url, headers: c.headers, file_name: Some(c.file_name), dir: None };
            (c.label, job)
        })
        .collect())
}

fn pick(choices: Vec<(String, Job)>, quality: Option<&str>) -> Result<Job, String> {
    let want = quality.unwrap_or("").trim().to_lowercase();
    let labels = choices.iter().map(|(l, _)| l.as_str()).collect::<Vec<_>>().join(", ");
    let missing = format!("no quality \"{want}\", available: {labels}");
    choices.into_iter().find(|(l, _)| l.to_lowercase().starts_with(&want)).map(|(_, job)| job).ok_or(missing)
}

fn view(core: &Core, id: u64) -> Result<View, String> {
    core.views().into_iter().find(|v| v.id == id).ok_or_else(|| format!("no download with id {id}"))
}

fn describe(v: &View) -> Value {
    json!({
        "id": v.id,
        "status": match v.status {
            Status::Downloading => "downloading",
            Status::Paused => "paused",
            Status::Completed => "completed",
            Status::Error => "error",
        },
        "path": v.path,
        "received_bytes": v.received,
        "total_bytes": v.total,
        "stream_pieces": v.pieces,
        "bytes_per_second": v.speed as u64,
        "error": v.error,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Hooks;

    fn core(dir: &std::path::Path) -> Arc<Core> {
        let hooks = Hooks { changed: Box::new(|| {}), show: Box::new(|| {}), open_url: Box::new(|_| {}) };
        Core::start(dir.join("data"), dir.join("downloads"), hooks)
    }

    fn tool(core: &Arc<Core>, name: &str, arguments: Value) -> Result<Value, String> {
        core.rt.block_on(call(core, &json!({ "name": name, "arguments": arguments })))
    }

    #[test]
    fn agent_downloads_into_its_folder_without_overwriting() {
        let tmp = std::env::temp_dir().join(format!("rdm-mcp-{}", std::process::id()));
        let core = core(&tmp);
        let listener = core.rt.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
        let url = format!("http://{}/a.bin", listener.local_addr().unwrap());
        let site = axum::Router::new().route("/a.bin", axum::routing::get(|| async { "hello" }));
        core.rt.spawn(async { axum::serve(listener, site).await });

        let dir = tmp.join("project").join("assets");
        for name in ["x.bin", "x (1).bin"] {
            let started = tool(&core, "download", json!({ "url": url, "dir": dir, "file_name": "x.bin" })).unwrap();
            let done = tool(&core, "download_status", json!({ "id": started["id"], "wait_seconds": 10 })).unwrap();
            assert_eq!(done["status"], "completed", "{done}");
            assert_eq!(done["path"], json!(dir.join(name)));
            assert_eq!(std::fs::read(dir.join(name)).unwrap(), b"hello");
        }
        let outside = tool(&core, "download", json!({ "url": url, "dir": dir, "file_name": "../y.bin" })).unwrap();
        let done = tool(&core, "download_status", json!({ "id": outside["id"], "wait_seconds": 10 })).unwrap();
        assert_eq!(done["path"], json!(dir.join(".._y.bin")), "a name can't leave the folder");

        assert!(tool(&core, "download", json!({ "url": url, "dir": "relative" })).is_err());
        assert!(tool(&core, "download", json!({ "url": "file:///c:/x" })).is_err());
        assert!(tool(&core, "download_status", json!({ "id": 999 })).is_err());
        std::fs::remove_dir_all(tmp).ok();
    }

    #[test]
    fn resume_right_after_pause_continues() {
        let tmp = std::env::temp_dir().join(format!("rdm-mcp-pause-{}", std::process::id()));
        let core = core(&tmp);
        let listener = core.rt.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
        let url = format!("http://{}/a.bin", listener.local_addr().unwrap());
        // Slow to answer, so the pause arrives while the first request is still open.
        let site = axum::Router::new().route("/a.bin", axum::routing::get(|| async {
            tokio::time::sleep(Duration::from_millis(500)).await;
            vec![7u8; 8 << 20]
        }));
        core.rt.spawn(async { axum::serve(listener, site).await });

        let id = tool(&core, "download", json!({ "url": url, "dir": tmp })).unwrap()["id"].clone();
        let paused = tool(&core, "pause_download", json!({ "id": id })).unwrap();
        assert_eq!(paused["status"], "paused", "{paused}");
        tool(&core, "resume_download", json!({ "id": id })).unwrap();
        let done = tool(&core, "download_status", json!({ "id": id, "wait_seconds": 10 })).unwrap();
        assert_eq!(done["status"], "completed", "{done}");
        std::fs::remove_dir_all(tmp).ok();
    }

    #[test]
    fn browsers_are_refused() {
        let tmp = std::env::temp_dir().join(format!("rdm-mcp-origin-{}", std::process::id()));
        let core = core(&tmp);
        let send = |origin: Option<&str>| {
            let headers = origin.map(|o| ("origin".parse().unwrap(), o.parse().unwrap())).into_iter().collect();
            let msg = json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" });
            core.rt.block_on(serve(State(core.clone()), headers, Json(msg))).status()
        };
        assert_eq!(send(None), StatusCode::OK);
        assert_eq!(send(Some("https://evil.example")), StatusCode::FORBIDDEN);
        assert_eq!(send(Some("chrome-extension://abc")), StatusCode::FORBIDDEN);
    }

    #[test]
    fn picks_quality_by_label_start() {
        let list = || ["1080p60 · H.264", "720p · H.264", "Audio only · M4A"].map(|l| (l.to_string(), Job { url: l.into(), ..Default::default() })).to_vec();
        assert_eq!(pick(list(), None).unwrap().url, "1080p60 · H.264");
        assert_eq!(pick(list(), Some("720p")).unwrap().url, "720p · H.264");
        assert_eq!(pick(list(), Some("audio")).unwrap().url, "Audio only · M4A");
        assert!(pick(list(), Some("4320p")).unwrap_err().contains("720p · H.264"));
    }
}
