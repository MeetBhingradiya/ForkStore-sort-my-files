mod classifier;
mod config;
mod gemini;
mod place;
mod server;

use clap::Parser;
use config::{app_dir, default_config_path, load_or_create_config};
use place::{user_folders, Place};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use server::{now_secs, serve_loop, start_server};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;

#[derive(Parser, Debug)]
#[command(name = "sortmyfiles", version = "0.3.0-rust", about = "Tidy a messy Downloads folder or Desktop, safely.")]
struct Args {
    /// Tidy this folder instead of Downloads and Desktop
    #[arg(long)]
    folder: Option<PathBuf>,

    /// Keep everything inside the folder, in subfolders per category
    #[arg(long)]
    inside: bool,

    /// Path to config JSON file
    #[arg(long)]
    config: Option<PathBuf>,

    /// Port to bind the local HTTP server on (default: auto 8787..8796)
    #[arg(long, default_value_t = 0)]
    port: u16,

    /// Do not open the browser automatically
    #[arg(long)]
    no_open: bool,

    /// Keep running after the page is closed
    #[arg(long)]
    stay: bool,

    /// Preview planned moves in the terminal and exit without moving files
    #[arg(long)]
    dry_run: bool,
}

#[derive(Serialize, Deserialize)]
struct RunningInfo {
    port: u16,
    pid: u32,
}

fn generate_token() -> String {
    let mut bytes = [0u8; 24];
    rand::rng().fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn already_running() -> Option<String> {
    let p = app_dir().join("running.json");
    let raw = fs::read_to_string(p).ok()?;
    let info: RunningInfo = serde_json::from_str(&raw).ok()?;
    let url = format!("http://127.0.0.1:{}/api/alive", info.port);
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_millis(1200)))
        .build()
        .new_agent();
    let mut resp = agent.get(&url).call().ok()?;
    let body: serde_json::Value = resp.body_mut().read_json().ok()?;
    if body.get("app").and_then(|v| v.as_str()) == Some("sortmyfiles") {
        Some(format!("http://127.0.0.1:{}/", info.port))
    } else {
        None
    }
}

fn main() {
    let args = Args::parse();

    let cfg_path = args.config.unwrap_or_else(default_config_path);
    let mut cfg = match load_or_create_config(&cfg_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Config error: {e}");
            std::process::exit(1);
        }
    };
    if args.inside {
        cfg.inside_mode = true;
    }

    if args.folder.is_none() && args.port == 0 && !args.dry_run {
        if let Some(url) = already_running() {
            println!("Sort My Files is already running: {url}");
            if !args.no_open {
                let _ = webbrowser::open(&url);
            }
            return;
        }
    }

    let mut places = HashMap::new();
    let mut place_order = Vec::new();

    if let Some(folder) = args.folder {
        if !folder.is_dir() {
            eprintln!("Folder not found: {}", folder.display());
            std::process::exit(1);
        }
        places.insert("folder".into(), Place::new("folder", folder, false, None));
        place_order.push("folder".into());
    } else {
        let f = user_folders();
        if !f.downloads.is_dir() {
            eprintln!("Downloads folder not found: {}", f.downloads.display());
            std::process::exit(1);
        }
        places.insert("downloads".into(), Place::new("downloads", f.downloads.clone(), false, None));
        place_order.push("downloads".into());
        if f.desktop.is_dir() && fs::canonicalize(&f.desktop).ok() != fs::canonicalize(&f.downloads).ok() {
            places.insert(
                "desktop".into(),
                Place::new("desktop", f.desktop, true, Some(f.downloads)),
            );
            place_order.push("desktop".into());
        }
    }

    if args.dry_run {
        for key in &place_order {
            let p = &places[key];
            let (plan, staying, warn) = p.plan(&cfg, cfg.ai_categorization.enabled);
            println!("=== {} ({}) ===", p.key, p.root.display());
            if let Some(w) = warn {
                println!("  AI warning: {w}");
            }
            for item in &plan {
                let dest = if item.subfolder.is_empty() {
                    item.target_folder.clone()
                } else {
                    format!("{}/{}", item.target_folder, item.subfolder)
                };
                println!("  [{}] {} -> {} ({})", item.kind, item.name, dest, item.reason);
            }
            println!("Planned: {} move(s), {} staying.\n", plan.len(), staying);
        }
        return;
    }

    let token = generate_token();
    let (srv, port, state) = match start_server(places, place_order, cfg, cfg_path.clone(), token, args.port) {
        Ok(res) => res,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };

    let url = format!("http://127.0.0.1:{port}/");
    let running_file = app_dir().join("running.json");
    let _ = fs::create_dir_all(app_dir());
    let _ = fs::write(
        &running_file,
        serde_json::to_string(&RunningInfo {
            port,
            pid: std::process::id(),
        })
        .unwrap_or_default(),
    );

    if !args.stay {
        let srv_watch = srv.clone();
        let st_watch = state.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(2));
            if now_secs().saturating_sub(st_watch.last_seen_secs.load(Ordering::Relaxed)) >= 300 {
                srv_watch.unblock();
                break;
            }
        });
    }

    println!("Sort My Files 0.3.0 (Rust)");
    println!("  page:   {url}");
    println!("  config: {}", cfg_path.display());
    println!("  stop:   Ctrl+C (or close the page; stops after 5 minutes)");

    if !args.no_open {
        let u = url.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(350));
            let _ = webbrowser::open(&u);
        });
    }

    serve_loop(srv, state);
    let _ = fs::remove_file(running_file);
}
