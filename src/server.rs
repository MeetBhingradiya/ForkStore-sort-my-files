use crate::classifier::ext_of;
use crate::config::{save_config, AppConfig};
use crate::place::{plain_name, Place};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

const INDEX_HTML: &str = include_str!("../ui/index.html");
const VERSION: &str = "0.3.0-rust";

pub struct ServerState {
    pub places: HashMap<String, Place>,
    pub place_order: Vec<String>,
    pub config: RwLock<AppConfig>,
    pub config_path: PathBuf,
    pub token: String,
    pub last_seen_secs: AtomicU64,
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn start_server(
    places: HashMap<String, Place>,
    place_order: Vec<String>,
    config: AppConfig,
    config_path: PathBuf,
    token: String,
    port: u16,
) -> Result<(Arc<Server>, u16, Arc<ServerState>), String> {
    let candidates: Vec<u16> = if port != 0 {
        vec![port]
    } else {
        (8787..8797).chain(std::iter::once(0)).collect()
    };

    let mut bound = None;
    for p in candidates {
        if let Ok(srv) = Server::http(format!("127.0.0.1:{p}")) {
            bound = Some(srv);
            break;
        }
    }
    let server = bound.ok_or_else(|| "Sort My Files could not find a free port.".to_string())?;
    let actual_port = server.server_addr().to_ip().map(|a| a.port()).unwrap_or(port);

    let state = Arc::new(ServerState {
        places,
        place_order,
        config: RwLock::new(config),
        config_path,
        token,
        last_seen_secs: AtomicU64::new(now_secs()),
    });

    Ok((Arc::new(server), actual_port, state))
}

pub fn serve_loop(server: Arc<Server>, state: Arc<ServerState>) {
    for req in server.incoming_requests() {
        let st = Arc::clone(&state);
        std::thread::spawn(move || {
            handle_request(req, &st);
        });
    }
}

fn is_local_host(req: &Request) -> bool {
    let host_hdr = req
        .headers()
        .iter()
        .find(|h| h.field.equiv("Host"))
        .map(|h| h.value.as_str())
        .unwrap_or("");
    let host = host_hdr
        .rsplit_once(':')
        .map(|(h, _)| h)
        .unwrap_or(host_hdr)
        .to_ascii_lowercase();
    matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]")
}

fn is_authorized(req: &Request, state: &ServerState, query_token: Option<&str>) -> bool {
    if !is_local_host(req) {
        return false;
    }
    let tok = req
        .headers()
        .iter()
        .find(|h| h.field.equiv("X-SMF-Token"))
        .map(|h| h.value.as_str())
        .or(query_token)
        .unwrap_or("");
    if tok == state.token {
        state.last_seen_secs.store(now_secs(), Ordering::Relaxed);
        true
    } else {
        false
    }
}

fn mime_for_ext(ext: &str) -> &'static str {
    match ext {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "avif" => "image/avif",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "ogv" => "video/ogg",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" | "opus" => "audio/ogg",
        "m4a" | "aac" => "audio/mp4",
        "flac" => "audio/flac",
        "pdf" => "application/pdf",
        "txt" | "md" | "log" | "csv" | "tsv" | "json" | "xml" | "yaml" | "yml" | "toml"
        | "ini" | "ts" | "tsx" | "js" | "jsx" | "mjs" | "py" | "rs" | "go" | "java" | "c"
        | "cpp" | "h" | "hpp" | "cs" | "php" | "sql" | "css" | "scss" | "html" | "htm"
        | "sh" | "bat" | "cmd" | "ps1" | "mq4" | "mq5" | "mqh" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn resolve_safe_file(root: &Path, from: &str, name: &str) -> Option<PathBuf> {
    if !plain_name(name) {
        return None;
    }
    let mut candidate = root.to_path_buf();
    if !from.is_empty() {
        for seg in from.split(['/', '\\']) {
            if seg.is_empty() || seg == "." || seg == ".." || seg.contains('\0') {
                return None;
            }
            candidate.push(seg);
        }
    }
    candidate.push(name);
    let canon_root = fs::canonicalize(root).ok()?;
    let canon_file = fs::canonicalize(&candidate).ok()?;
    if canon_file.starts_with(&canon_root) && canon_file.is_file() {
        Some(canon_file)
    } else {
        None
    }
}

fn respond_file_ranged(req: Request, path: &Path, content_type: &str) {
    let Ok(meta) = fs::metadata(path) else {
        respond_json(req, 404, &json!({ "error": "not found" }));
        return;
    };
    let total = meta.len();
    let range_hdr = req
        .headers()
        .iter()
        .find(|h| h.field.equiv("Range"))
        .map(|h| h.value.as_str().to_string());

    if let Some(rh) = range_hdr {
        if let Some(spec) = rh.strip_prefix("bytes=") {
            let (s_str, e_str) = spec.split_once('-').unwrap_or((spec, ""));
            let start = s_str.trim().parse::<u64>().unwrap_or(0);
            let mut end = e_str
                .trim()
                .parse::<u64>()
                .unwrap_or_else(|_| total.saturating_sub(1));
            if total == 0 || start >= total {
                let mut resp = Response::empty(416);
                if let Ok(h) = Header::from_bytes(&b"Content-Range"[..], format!("bytes */{total}").as_bytes()) {
                    resp.add_header(h);
                }
                let _ = req.respond(resp);
                return;
            }
            end = end.min(total - 1);
            let len = end - start + 1;
            if let Ok(mut f) = File::open(path) {
                if f.seek(SeekFrom::Start(start)).is_ok() {
                    let reader = f.take(len);
                    let mut resp = Response::new(
                        StatusCode(206),
                        vec![],
                        reader,
                        Some(len as usize),
                        None,
                    );
                    if let Ok(h) = Header::from_bytes(&b"Content-Type"[..], content_type.as_bytes()) {
                        resp.add_header(h);
                    }
                    if let Ok(h) = Header::from_bytes(&b"Accept-Ranges"[..], &b"bytes"[..]) {
                        resp.add_header(h);
                    }
                    if let Ok(h) = Header::from_bytes(
                        &b"Content-Range"[..],
                        format!("bytes {start}-{end}/{total}").as_bytes(),
                    ) {
                        resp.add_header(h);
                    }
                    if let Ok(h) = Header::from_bytes(&b"X-Content-Type-Options"[..], &b"nosniff"[..]) {
                        resp.add_header(h);
                    }
                    let _ = req.respond(resp);
                    return;
                }
            }
        }
    }

    let Ok(f) = File::open(path) else {
        respond_json(req, 404, &json!({ "error": "not found" }));
        return;
    };
    let mut resp = Response::from_file(f);
    if let Ok(h) = Header::from_bytes(&b"Content-Type"[..], content_type.as_bytes()) {
        resp.add_header(h);
    }
    if let Ok(h) = Header::from_bytes(&b"Accept-Ranges"[..], &b"bytes"[..]) {
        resp.add_header(h);
    }
    if let Ok(h) = Header::from_bytes(&b"X-Content-Type-Options"[..], &b"nosniff"[..]) {
        resp.add_header(h);
    }
    let _ = req.respond(resp);
}

fn respond_json(req: Request, status: u16, body: &Value) {
    let data = serde_json::to_vec(body).unwrap_or_else(|_| b"{}".to_vec());
    let mut resp = Response::from_data(data).with_status_code(StatusCode(status));
    if let Ok(h) = Header::from_bytes(&b"Content-Type"[..], &b"application/json; charset=utf-8"[..]) {
        resp.add_header(h);
    }
    if let Ok(h) = Header::from_bytes(&b"Cache-Control"[..], &b"no-store"[..]) {
        resp.add_header(h);
    }
    if let Ok(h) = Header::from_bytes(&b"X-Content-Type-Options"[..], &b"nosniff"[..]) {
        resp.add_header(h);
    }
    let _ = req.respond(resp);
}

fn respond_bytes(req: Request, status: u16, data: Vec<u8>, content_type: &str) {
    let mut resp = Response::from_data(data).with_status_code(StatusCode(status));
    if let Ok(h) = Header::from_bytes(&b"Content-Type"[..], content_type.as_bytes()) {
        resp.add_header(h);
    }
    if let Ok(h) = Header::from_bytes(&b"Cache-Control"[..], &b"no-store"[..]) {
        resp.add_header(h);
    }
    if let Ok(h) = Header::from_bytes(&b"X-Content-Type-Options"[..], &b"nosniff"[..]) {
        resp.add_header(h);
    }
    let _ = req.respond(resp);
}

fn parse_query(url: &str) -> (&str, HashMap<String, String>) {
    let mut params = HashMap::new();
    let Some((path, qs)) = url.split_once('?') else {
        return (url, params);
    };
    for pair in qs.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            params.insert(url_decode(k), url_decode(v));
        }
    }
    (path, params)
}

fn url_decode(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(b) = u8::from_str_radix(hex, 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn handle_request(mut req: Request, state: &ServerState) {
    let url = req.url().to_string();
    let (path, q) = parse_query(&url);

    if req.method() == &Method::Get {
        if path == "/" {
            if !is_local_host(&req) {
                respond_bytes(
                    req,
                    403,
                    b"Sort My Files only answers on this computer.".to_vec(),
                    "text/plain; charset=utf-8",
                );
                return;
            }
            let boot = json!({
                "token": state.token,
                "places": state.place_order,
                "version": VERSION
            })
            .to_string()
            .replace("</", "<\\/");
            let html = INDEX_HTML.replacen(
                "<!--SMF-->",
                &format!("<script>window.SMF={boot}</script>"),
                1,
            );
            respond_bytes(req, 200, html.into_bytes(), "text/html; charset=utf-8");
            return;
        }

        if path == "/api/alive" {
            if is_local_host(&req) {
                respond_json(req, 200, &json!({ "ok": true, "app": "sortmyfiles" }));
            } else {
                respond_json(req, 403, &json!({ "error": "local only" }));
            }
            return;
        }

        if !is_authorized(&req, state, q.get("token").map(|s| s.as_str())) {
            respond_json(req, 403, &json!({ "error": "not allowed" }));
            return;
        }

        if path == "/api/config" {
            let cfg = state.config.read().unwrap().clone();
            let has_key = !cfg.ai_categorization.gemini_api_key.trim().is_empty();
            let mut val = serde_json::to_value(&cfg).unwrap_or(json!({}));
            if let Some(ai) = val.get_mut("aiCategorization").and_then(|v| v.as_object_mut()) {
                ai.insert("geminiApiKey".into(), json!(""));
                ai.insert("hasGeminiKey".into(), json!(has_key));
            }
            respond_json(req, 200, &val);
            return;
        }

        let place_key = q.get("place").map(|s| s.as_str()).unwrap_or("");
        let Some(place) = state.places.get(place_key) else {
            respond_json(req, 404, &json!({ "error": "unknown place" }));
            return;
        };

        if path == "/api/scan" {
            let use_ai = q.get("ai").map(|v| v == "1" || v == "true").unwrap_or(false);
            let cfg = state.config.read().unwrap().clone();
            let resp = place.describe(&cfg, use_ai);
            respond_json(req, 200, &serde_json::to_value(resp).unwrap_or(json!({})));
            return;
        }

        if path == "/api/space" {
            let cfg = state.config.read().unwrap().clone();
            respond_json(req, 200, &place.space(&cfg));
            return;
        }

        if path == "/api/history" {
            respond_json(req, 200, &place.list_history());
            return;
        }

        if path == "/api/fs/list" {
            let rel = q.get("path").map(|s| s.as_str()).unwrap_or("");
            let cfg = state.config.read().unwrap().clone();
            respond_json(req, 200, &place.fs_list(rel, &cfg));
            return;
        }

        if path == "/api/preview" || path == "/api/file" {
            let name = q.get("name").map(|s| s.as_str()).unwrap_or("");
            let from = q.get("from").map(|s| s.as_str()).unwrap_or("");
            let Some(file_path) = resolve_safe_file(&place.root, from, name) else {
                respond_json(req, 404, &json!({ "error": "no preview" }));
                return;
            };
            let ext = ext_of(name);
            let ct = mime_for_ext(&ext);
            respond_file_ranged(req, &file_path, ct);
            return;
        }

        respond_json(req, 404, &json!({ "error": "not found" }));
        return;
    }

    if req.method() == &Method::Post {
        if !is_authorized(&req, state, None) {
            respond_json(req, 403, &json!({ "error": "not allowed" }));
            return;
        }

        let mut body_str = String::new();
        if req.as_reader().read_to_string(&mut body_str).is_err() {
            respond_json(req, 400, &json!({ "error": "bad request" }));
            return;
        }
        let body: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));

        if path == "/api/config" {
            let existing_key = state.config.read().unwrap().ai_categorization.gemini_api_key.clone();
            match serde_json::from_value::<AppConfig>(body) {
                Ok(mut new_cfg) => {
                    if new_cfg.ai_categorization.gemini_api_key.trim().is_empty() {
                        new_cfg.ai_categorization.gemini_api_key = existing_key;
                    }
                    if let Err(e) = save_config(&state.config_path, &new_cfg) {
                        respond_json(req, 500, &json!({ "error": e }));
                        return;
                    }
                    *state.config.write().unwrap() = new_cfg;
                    respond_json(req, 200, &json!({ "ok": true }));
                }
                Err(e) => {
                    respond_json(req, 400, &json!({ "error": format!("Invalid config: {e}") }));
                }
            }
            return;
        }

        let place_key = body.get("place").and_then(|v| v.as_str()).unwrap_or("");
        let Some(place) = state.places.get(place_key) else {
            respond_json(req, 404, &json!({ "error": "unknown place" }));
            return;
        };

        if path == "/api/move" {
            let Some(arr) = body.get("names").and_then(|v| v.as_array()) else {
                respond_json(req, 400, &json!({ "error": "bad list of files" }));
                return;
            };
            let mut names = Vec::with_capacity(arr.len());
            for v in arr {
                let Some(s) = v.as_str() else {
                    respond_json(req, 400, &json!({ "error": "bad list of files" }));
                    return;
                };
                if !plain_name(s) {
                    respond_json(req, 400, &json!({ "error": "bad list of files" }));
                    return;
                }
                names.push(s.to_string());
            }
            let cfg = state.config.read().unwrap().clone();
            respond_json(req, 200, &place.move_files(&cfg, &names));
            return;
        }

        if path == "/api/undo" {
            let run_id = body.get("runId").and_then(|v| v.as_str());
            respond_json(req, 200, &place.undo_run(run_id));
            return;
        }

        if path == "/api/history/verify" {
            let run_id = body.get("runId").and_then(|v| v.as_str()).unwrap_or("");
            respond_json(req, 200, &place.verify_run(run_id));
            return;
        }

        if path == "/api/flatten" {
            let cfg = state.config.read().unwrap().clone();
            respond_json(req, 200, &place.flatten_to_root(&cfg));
            return;
        }

        if path == "/api/fs/mkdir" {
            let rel = body.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let name = body.get("name").and_then(|v| v.as_str()).unwrap_or("");
            respond_json(req, 200, &place.fs_mkdir(rel, name));
            return;
        }

        if path == "/api/fs/rename" {
            let rel = body.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let old_name = body.get("oldName").and_then(|v| v.as_str()).unwrap_or("");
            let new_name = body.get("newName").and_then(|v| v.as_str()).unwrap_or("");
            respond_json(req, 200, &place.fs_rename(rel, old_name, new_name));
            return;
        }

        if path == "/api/fs/move" || path == "/api/fs/copy" {
            let from_rel = body.get("fromPath").and_then(|v| v.as_str()).unwrap_or("");
            let to_rel = body.get("toPath").and_then(|v| v.as_str()).unwrap_or("");
            let names: Vec<String> = body
                .get("names")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            let res = if path == "/api/fs/move" {
                place.fs_move(from_rel, &names, to_rel)
            } else {
                place.fs_copy(from_rel, &names, to_rel)
            };
            respond_json(req, 200, &res);
            return;
        }

        if path == "/api/fs/bin" {
            let rel = body.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let names: Vec<String> = body
                .get("names")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            respond_json(req, 200, &place.fs_bin(rel, &names));
            return;
        }

        if path == "/api/bin" {
            let group = body.get("group").and_then(|v| v.as_str()).unwrap_or("");
            if !matches!(group, "dup" | "inst" | "shot") {
                respond_json(req, 400, &json!({ "error": "bad group" }));
                return;
            }
            let Some(arr) = body.get("names").and_then(|v| v.as_array()) else {
                respond_json(req, 400, &json!({ "error": "bad list of files" }));
                return;
            };
            let mut names = Vec::with_capacity(arr.len());
            for v in arr {
                let Some(s) = v.as_str() else {
                    respond_json(req, 400, &json!({ "error": "bad list of files" }));
                    return;
                };
                if !plain_name(s) {
                    respond_json(req, 400, &json!({ "error": "bad list of files" }));
                    return;
                }
                names.push(s.to_string());
            }
            let cfg = state.config.read().unwrap().clone();
            respond_json(req, 200, &place.bin_group(&cfg, group, &names));
            return;
        }

        if path == "/api/unblock" {
            let count = place.unblock_all_documents();
            respond_json(req, 200, &json!({ "unblocked": count }));
            return;
        }

        respond_json(req, 404, &json!({ "error": "not found" }));
        return;
    }

    respond_json(req, 405, &json!({ "error": "method not allowed" }));
}
