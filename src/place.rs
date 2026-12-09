use crate::classifier::{
    classify_file, ext_of, folder_to_visual_kind, build_ext_index,
};
use crate::config::{app_dir, AppConfig};
use crate::gemini::{classify_batch, AiCandidate};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const UNFINISHED: &[&str] = &[
    ".crdownload",
    ".part",
    ".partial",
    ".download",
    ".opdownload",
    ".tmp",
];

const OLD_INSTALLER_DAYS: u64 = 30;
const OLD_SCREENSHOT_DAYS: u64 = 90;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileItem {
    pub name: String,
    pub size: u64,
    pub time: u64,
    pub ext: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub was: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "copyOf")]
    pub copy_of: Option<String>,
    #[serde(rename = "targetFolder")]
    pub target_folder: String,
    pub subfolder: String,
    pub reason: String,
    pub misplaced: bool,
    #[serde(rename = "fromFolder")]
    pub from_folder: String,
    #[serde(skip)]
    pub source_path: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct KindInfo {
    pub id: String,
    pub name: String,
    pub to: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LastMoveInfo {
    pub count: usize,
    pub when: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DescribeResponse {
    pub place: String,
    pub path: String,
    pub files: Vec<FileItem>,
    pub staying: usize,
    pub kinds: Vec<KindInfo>,
    pub previews: Vec<String>,
    #[serde(rename = "lastMove")]
    pub last_move: Option<LastMoveInfo>,
    #[serde(rename = "aiActive")]
    pub ai_active: bool,
    #[serde(rename = "aiWarning")]
    pub ai_warning: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MoveRecord {
    name: String,
    from: String,
    to: String,
    #[serde(rename = "as")]
    as_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct HistoryRun {
    place: String,
    root: String,
    when: String,
    moves: Vec<MoveRecord>,
    made: Vec<String>,
}

pub struct UserFolders {
    pub downloads: PathBuf,
    pub desktop: PathBuf,
    pub pictures: PathBuf,
    pub videos: PathBuf,
    pub music: PathBuf,
    pub documents: PathBuf,
}

pub fn user_folders() -> UserFolders {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    UserFolders {
        downloads: dirs::download_dir().unwrap_or_else(|| home.join("Downloads")),
        desktop: dirs::desktop_dir().unwrap_or_else(|| home.join("Desktop")),
        pictures: dirs::picture_dir().unwrap_or_else(|| home.join("Pictures")),
        videos: dirs::video_dir().unwrap_or_else(|| home.join("Videos")),
        music: dirs::audio_dir().unwrap_or_else(|| home.join("Music")),
        documents: dirs::document_dir().unwrap_or_else(|| home.join("Documents")),
    }
}

fn strip_unc(p: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let s = p.to_string_lossy();
        if let Some(stripped) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(stripped);
        }
    }
    p
}

pub fn tidy_path(p: &Path) -> String {
    let clean = strip_unc(p.to_path_buf());
    if let Some(home) = dirs::home_dir() {
        let clean_home = strip_unc(home);
        if let Ok(rel) = clean.strip_prefix(&clean_home) {
            let s = rel.to_string_lossy().replace('\\', "/");
            return format!("~/{s}");
        }
    }
    clean.to_string_lossy().into_owned()
}

pub fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && name != "."
        && name != ".."
        && !name.contains('\0')
        && !name.contains('/')
        && !name.contains('\\')
}

pub fn bin_name() -> &'static str {
    if cfg!(windows) {
        "Recycle Bin"
    } else {
        "Trash"
    }
}

#[derive(Clone)]
pub struct Place {
    pub key: String,
    pub root: PathBuf,
    pub keep_unknown: bool,
    pub spill: PathBuf,
}

impl Place {
    pub fn new(key: &str, root: PathBuf, keep_unknown: bool, spill: Option<PathBuf>) -> Self {
        let resolved = strip_unc(fs::canonicalize(&root).unwrap_or(root));
        let spill_dir = spill
            .map(|s| strip_unc(fs::canonicalize(&s).unwrap_or(s)))
            .unwrap_or_else(|| resolved.clone());
        Self {
            key: key.to_string(),
            root: resolved,
            keep_unknown,
            spill: spill_dir,
        }
    }

    pub fn base_dest_for(&self, folder: &str, cfg: &AppConfig) -> Option<PathBuf> {
        if self.keep_unknown && folder.eq_ignore_ascii_case(&cfg.fallback_folder) {
            return None;
        }
        if cfg.inside_mode {
            return Some(self.root.join(folder));
        }
        let f = user_folders();
        let low = folder.to_ascii_lowercase();
        let dest = match low.as_str() {
            "images" | "photos" => f.pictures,
            "screenshots" => f.pictures.join("Screenshots"),
            "video" | "videos" => f.videos,
            "music" | "audio" => f.music,
            "documents" => f.documents,
            "spreadsheets" => f.documents.join("Spreadsheets"),
            "slides" => f.documents.join("Slides"),
            "codeandmarkup" | "code" => f.documents.join("Code"),
            _ => self.spill.join(folder),
        };
        Some(dest)
    }

    fn collect_entries(&self, cfg: &AppConfig) -> Vec<PathBuf> {
        let ignore_set: HashSet<String> = cfg
            .ignore_files
            .iter()
            .map(|x| x.to_ascii_lowercase())
            .collect();
        let protected_set: HashSet<String> = cfg
            .protected_folders
            .iter()
            .map(|x| x.to_ascii_lowercase())
            .collect();

        let own_exe = std::env::current_exe().ok().and_then(|p| fs::canonicalize(p).ok());
        let mut out = Vec::new();
        let mut seen = HashSet::new();

        let mut push_file = |p: PathBuf| {
            let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
                return;
            };
            let low = fname.to_ascii_lowercase();
            if fname.starts_with('.')
                || fname.starts_with("~$")
                || ignore_set.contains(&low)
                || UNFINISHED.iter().any(|suf| low.ends_with(suf))
            {
                return;
            }
            let canon = fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
            if let Some(ref own) = own_exe {
                if &canon == own {
                    return;
                }
            }
            if seen.insert(canon) {
                out.push(p);
            }
        };

        if let Ok(entries) = fs::read_dir(&self.root) {
            for entry in entries.flatten() {
                if let Ok(ft) = entry.file_type() {
                    if ft.is_file() && !ft.is_symlink() {
                        push_file(entry.path());
                    }
                }
            }
        }

        // Collect from extra folders (e.g. Quick Share, Phone Link) and optionally rescan category folders
        let mut walk_roots: Vec<String> = cfg.collect_from_folders.clone();
        if cfg.rescan_category_folders {
            for k in cfg.rules.keys() {
                walk_roots.push(k.clone());
            }
            walk_roots.push(cfg.fallback_folder.clone());
            for extra in ["Photos", "Screenshots", "Videos", "Archives", "Installers", "Code", "Duplicates", "Other"] {
                walk_roots.push(extra.to_string());
            }
        }

        let mut walked_dirs = HashSet::new();
        for sub in walk_roots {
            if protected_set.contains(&sub.to_ascii_lowercase()) || !walked_dirs.insert(sub.to_ascii_lowercase()) {
                continue;
            }
            let dir = self.root.join(&sub);
            if !dir.is_dir() {
                continue;
            }
            let mut stack = vec![dir];
            while let Some(curr) = stack.pop() {
                if let Ok(entries) = fs::read_dir(&curr) {
                    for entry in entries.flatten() {
                        if let Ok(ft) = entry.file_type() {
                            let p = entry.path();
                            if ft.is_dir() {
                                if let Some(dname) = p.file_name().and_then(|n| n.to_str()) {
                                    if !protected_set.contains(&dname.to_ascii_lowercase()) {
                                        stack.push(p);
                                    }
                                }
                            } else if ft.is_file() && !ft.is_symlink() {
                                push_file(p);
                            }
                        }
                    }
                }
            }
        }

        out
    }

    pub fn scan(&self, cfg: &AppConfig, use_ai: bool) -> (Vec<FileItem>, Option<String>) {
        let paths = self.collect_entries(cfg);
        let ext_index = build_ext_index(cfg);

        // Parallel metadata + rule classification
        let mut items: Vec<FileItem> = paths
            .into_par_iter()
            .filter_map(|p| {
                let meta = fs::symlink_metadata(&p).ok()?;
                let name = p.file_name()?.to_str()?.to_string();
                let size = meta.len();
                let time = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let ext = ext_of(&name);
                let cls = classify_file(&p, &name, cfg, &ext_index);
                let from_folder = p
                    .parent()
                    .and_then(|par| par.strip_prefix(&self.root).ok())
                    .map(|rel| rel.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                let misplaced = !from_folder.is_empty();
                Some(FileItem {
                    name,
                    size,
                    time,
                    ext,
                    kind: cls.kind,
                    was: None,
                    copy_of: None,
                    target_folder: cls.target_folder,
                    subfolder: cls.subfolder,
                    reason: cls.reason,
                    misplaced,
                    from_folder,
                    source_path: p,
                })
            })
            .collect();

        // Duplicate detection (parallel SHA-256)
        mark_duplicates(&mut items);

        // Optional batched Gemini / Ollama enrichment for fallback/unknown files
        let mut ai_warning = None;
        if use_ai && cfg.ai_categorization.enabled {
            let mut candidates = Vec::new();
            for (idx, item) in items.iter().enumerate() {
                if item.kind == "dup" {
                    continue;
                }
                let is_fallback = item.reason == "fallback" || item.subfolder == "General";
                if !cfg.ai_categorization.unknown_or_fallback_only || is_fallback {
                    candidates.push(AiCandidate {
                        id: idx,
                        file_name: item.name.clone(),
                        extension: item.ext.clone(),
                        current_folder: item.target_folder.clone(),
                    });
                }
            }
            if !candidates.is_empty() {
                let mut allowed: Vec<String> = cfg.rules.keys().cloned().collect();
                if !allowed.contains(&cfg.fallback_folder) {
                    allowed.push(cfg.fallback_folder.clone());
                }
                match classify_batch(&candidates, &allowed, &cfg.ai_categorization) {
                    Ok(decisions) => {
                        for (idx, d) in decisions {
                            if let Some(item) = items.get_mut(idx) {
                                item.target_folder = d.folder.clone();
                                item.subfolder = d.subfolder.clone();
                                item.kind = folder_to_visual_kind(&d.folder, &d.subfolder);
                                item.reason = format!(
                                    "ai:{} ({}%)",
                                    d.reason,
                                    (d.confidence * 100.0).round() as u32
                                );
                            }
                        }
                    }
                    Err(e) => {
                        ai_warning = Some(e);
                    }
                }
            }
        }

        // Handle duplicate names from different collectFromFolders by keeping unique display names?
        // Base files are unique per directory; sort alphabetically.
        items.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
        (items, ai_warning)
    }

    pub fn plan(&self, cfg: &AppConfig, use_ai: bool) -> (Vec<FileItem>, usize, Option<String>) {
        let (all, ai_warning) = self.scan(cfg, use_ai);
        let total = all.len();
        let mut out = Vec::new();
        for item in all {
            let Some(base) = self.base_dest_for(&item.target_folder, cfg) else {
                continue;
            };
            let dest_dir = if item.subfolder.is_empty() {
                base
            } else {
                base.join(&item.subfolder)
            };
            if item.source_path.parent() == Some(dest_dir.as_path()) {
                continue;
            }
            out.push(item);
        }
        let staying = total.saturating_sub(out.len());
        (out, staying, ai_warning)
    }

    pub fn describe(&self, cfg: &AppConfig, use_ai: bool) -> DescribeResponse {
        let (files, staying, ai_warning) = self.plan(cfg, use_ai);
        let f = user_folders();

        let dest_str = |k: &str| -> Option<String> {
            let folder = match k {
                "img" => "Images",
                "shot" => "Images",
                "vid" => "Video",
                "aud" => "Music",
                "doc" => "Documents",
                "sheet" => "Spreadsheets",
                "slide" => "Slides",
                "arch" => "Compressed",
                "inst" => "Programs",
                "code" => "CodeAndMarkup",
                "dup" => "Duplicates",
                _ => &cfg.fallback_folder,
            };
            if self.keep_unknown && k == "other" {
                return None;
            }
            if cfg.inside_mode {
                let p = if k == "shot" {
                    self.root.join("Images").join("Screenshots")
                } else {
                    self.root.join(folder)
                };
                return Some(tidy_path(&p));
            }
            let p = match k {
                "img" => f.pictures.clone(),
                "shot" => f.pictures.join("Screenshots"),
                "vid" => f.videos.clone(),
                "aud" => f.music.clone(),
                "doc" => f.documents.clone(),
                "sheet" => f.documents.join("Spreadsheets"),
                "slide" => f.documents.join("Slides"),
                "code" => f.documents.join("Code"),
                _ => self.spill.join(folder),
            };
            Some(tidy_path(&p))
        };

        let kinds = vec![
            KindInfo { id: "img".into(), name: "Photos".into(), to: dest_str("img") },
            KindInfo { id: "shot".into(), name: "Screenshots".into(), to: dest_str("shot") },
            KindInfo { id: "vid".into(), name: "Videos".into(), to: dest_str("vid") },
            KindInfo { id: "aud".into(), name: "Music".into(), to: dest_str("aud") },
            KindInfo { id: "doc".into(), name: "Documents".into(), to: dest_str("doc") },
            KindInfo { id: "sheet".into(), name: "Spreadsheets".into(), to: dest_str("sheet") },
            KindInfo { id: "slide".into(), name: "Slides".into(), to: dest_str("slide") },
            KindInfo { id: "arch".into(), name: "Archives".into(), to: dest_str("arch") },
            KindInfo { id: "inst".into(), name: "Installers".into(), to: dest_str("inst") },
            KindInfo { id: "code".into(), name: "Code".into(), to: dest_str("code") },
            KindInfo { id: "dup".into(), name: "Duplicates".into(), to: dest_str("dup") },
            KindInfo { id: "other".into(), name: "Other".into(), to: dest_str("other") },
        ];

        DescribeResponse {
            place: self.key.clone(),
            path: tidy_path(&self.root),
            files,
            staying,
            kinds,
            previews: vec!["jpg".into(), "jpeg".into(), "png".into(), "gif".into(), "webp".into(), "bmp".into(), "avif".into()],
            last_move: last_move(&self.key, &self.root),
            ai_active: cfg.ai_categorization.enabled && !cfg.ai_categorization.gemini_api_key.is_empty(),
            ai_warning,
        }
    }

    pub fn move_files(&self, cfg: &AppConfig, names: &[String]) -> serde_json::Value {
        let (plan, _, _) = self.plan(cfg, false);
        let mut by_name: HashMap<String, FileItem> = HashMap::new();
        for item in plan {
            by_name.entry(item.name.clone()).or_insert(item);
        }

        let mut moves = Vec::new();
        let mut made = Vec::new();
        let mut made_set = HashSet::new();
        let mut skipped = Vec::new();

        for name in names {
            let Some(item) = by_name.get(name) else {
                skipped.push(serde_json::json!({"name": name, "why": "not in the folder any more"}));
                continue;
            };
            let dest_base = if item.kind == "dup" {
                self.base_dest_for("Duplicates", cfg)
            } else {
                self.base_dest_for(&item.target_folder, cfg)
            };
            let Some(base) = dest_base else {
                continue;
            };
            let dest_dir = if item.kind != "dup" && !item.subfolder.is_empty() {
                base.join(&item.subfolder)
            } else {
                base
            };

            if !dest_dir.is_dir() {
                if let Err(e) = fs::create_dir_all(&dest_dir) {
                    skipped.push(serde_json::json!({"name": name, "why": e.to_string()}));
                    continue;
                }
                let s = dest_dir.to_string_lossy().into_owned();
                if made_set.insert(s.clone()) {
                    made.push(s);
                }
            }

            let target_name = match free_name(&dest_dir, name) {
                Ok(n) => n,
                Err(e) => {
                    skipped.push(serde_json::json!({"name": name, "why": e}));
                    continue;
                }
            };
            let dst_path = dest_dir.join(&target_name);

            if let Err(e) = safe_move(&item.source_path, &dst_path) {
                skipped.push(serde_json::json!({"name": name, "why": e}));
                continue;
            }

            if cfg.unblock_documents_on_move && is_document_ext(&item.ext) {
                unblock_zone_identifier(&dst_path);
            }

            moves.push(MoveRecord {
                name: name.clone(),
                from: item.source_path.parent().unwrap_or(&self.root).to_string_lossy().into_owned(),
                to: dest_dir.to_string_lossy().into_owned(),
                as_name: target_name,
            });
        }

        if !moves.is_empty() {
            let mut runs = read_history();
            runs.push(HistoryRun {
                place: self.key.clone(),
                root: self.root.to_string_lossy().into_owned(),
                when: formatted_now(),
                moves: moves.clone(),
                made,
            });
            if runs.len() > 50 {
                let drain = runs.len() - 50;
                runs.drain(0..drain);
            }
            let _ = write_history(&runs);
        }

        serde_json::json!({ "moved": moves.len(), "skipped": skipped })
    }

    pub fn undo(&self) -> serde_json::Value {
        let mut runs = read_history();
        let root_str = self.root.to_string_lossy().into_owned();
        let idx = runs
            .iter()
            .rposition(|r| r.place == self.key && r.root == root_str);

        let Some(idx) = idx else {
            return serde_json::json!({
                "restored": 0,
                "skipped": [{"name": "", "why": "there is no tidy-up to undo"}]
            });
        };

        let mut run = runs[idx].clone();
        let mut restored = 0usize;
        let mut left = Vec::new();
        let mut skipped = Vec::new();

        for m in run.moves.iter().rev() {
            let src = Path::new(&m.to).join(&m.as_name);
            let restore_dir = if m.from.is_empty() {
                self.root.clone()
            } else {
                PathBuf::from(&m.from)
            };
            if !plain_name(&m.as_name) || !plain_name(&m.name) || !src.is_file() {
                left.push(m.clone());
                skipped.push(serde_json::json!({"name": m.name, "why": "the file is no longer there"}));
                continue;
            }
            if let Ok(target) = free_name(&restore_dir, &m.name) {
                let _ = fs::create_dir_all(&restore_dir);
                if safe_move(&src, &restore_dir.join(target)).is_ok() {
                    restored += 1;
                    continue;
                }
            }
            left.push(m.clone());
            skipped.push(serde_json::json!({"name": m.name, "why": "could not restore file"}));
        }

        for d in &run.made {
            let _ = fs::remove_dir(d); // only succeeds if empty
        }

        if left.is_empty() {
            runs.remove(idx);
        } else {
            left.reverse();
            run.moves = left;
            runs[idx] = run;
        }
        let _ = write_history(&runs);

        serde_json::json!({ "restored": restored, "skipped": skipped })
    }

    pub fn space(&self, cfg: &AppConfig) -> serde_json::Value {
        let (files, _) = self.scan(cfg, false);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let total_size: u64 = files.iter().map(|x| x.size).sum();
        let mut by_size = files.clone();
        by_size.sort_by(|a, b| b.size.cmp(&a.size));

        let slim = |x: &FileItem| {
            serde_json::json!({
                "name": x.name,
                "size": x.size,
                "time": x.time,
                "kind": x.was.as_deref().unwrap_or(&x.kind)
            })
        };

        let biggest: Vec<_> = by_size.iter().take(20).map(slim).collect();

        let dup: Vec<_> = by_size.iter().filter(|x| x.kind == "dup").cloned().collect();
        let inst: Vec<_> = by_size
            .iter()
            .filter(|x| x.kind == "inst" && now.saturating_sub(x.time) > OLD_INSTALLER_DAYS * 86400)
            .cloned()
            .collect();
        let shot: Vec<_> = by_size
            .iter()
            .filter(|x| x.kind == "shot" && now.saturating_sub(x.time) > OLD_SCREENSHOT_DAYS * 86400)
            .cloned()
            .collect();

        let mk_group = |id: &str, xs: &[FileItem]| {
            let sz: u64 = xs.iter().map(|x| x.size).sum();
            let list: Vec<_> = xs.iter().take(500).map(slim).collect();
            serde_json::json!({ "id": id, "count": xs.len(), "size": sz, "files": list })
        };

        serde_json::json!({
            "place": self.key,
            "path": tidy_path(&self.root),
            "bin": bin_name(),
            "count": files.len(),
            "size": total_size,
            "biggest": biggest,
            "groups": [
                mk_group("dup", &dup),
                mk_group("inst", &inst),
                mk_group("shot", &shot),
            ]
        })
    }

    pub fn bin_group(&self, cfg: &AppConfig, group: &str, names: &[String]) -> serde_json::Value {
        let (files, _) = self.scan(cfg, false);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let mut members = HashMap::new();
        for x in files {
            let ok = match group {
                "dup" => x.kind == "dup",
                "inst" => x.kind == "inst" && now.saturating_sub(x.time) > OLD_INSTALLER_DAYS * 86400,
                "shot" => x.kind == "shot" && now.saturating_sub(x.time) > OLD_SCREENSHOT_DAYS * 86400,
                _ => false,
            };
            if ok {
                members.insert(x.name.clone(), x);
            }
        }

        let mut to_bin = Vec::new();
        let mut skipped = Vec::new();
        let mut binned = 0usize;
        let mut freed = 0u64;

        for n in names {
            if let Some(item) = members.get(n) {
                to_bin.push((n.clone(), item.source_path.clone(), item.size));
            } else {
                skipped.push(serde_json::json!({"name": n, "why": "not in this group any more"}));
            }
        }

        let paths: Vec<PathBuf> = to_bin.iter().map(|(_, p, _)| p.clone()).collect();
        if !paths.is_empty() {
            match trash::delete_all(&paths) {
                Ok(_) => {
                    for (_, _, sz) in &to_bin {
                        binned += 1;
                        freed += sz;
                    }
                }
                Err(e) => {
                    let msg = e.to_string();
                    for (n, _, _) in &to_bin {
                        skipped.push(serde_json::json!({"name": n, "why": msg}));
                    }
                }
            }
        }

        serde_json::json!({
            "binned": binned,
            "freed": freed,
            "bin": bin_name(),
            "skipped": skipped
        })
    }

    pub fn unblock_all_documents(&self) -> usize {
        let mut count = 0usize;
        let mut stack = vec![self.root.clone()];
        while let Some(dir) = stack.pop() {
            if let Ok(entries) = fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    if let Ok(ft) = entry.file_type() {
                        let p = entry.path();
                        if ft.is_dir() {
                            stack.push(p);
                        } else if ft.is_file() {
                            if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                                if is_document_ext(&ext_of(name)) && unblock_zone_identifier(&p) {
                                    count += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        count
    }
}

fn is_document_ext(ext: &str) -> bool {
    matches!(
        ext,
        "pdf" | "ppt" | "pptx" | "pptm" | "pps" | "ppsx" | "pot" | "potx" | "potm"
            | "xls" | "xlsx" | "xlsm" | "xlt" | "xltx" | "xltm" | "csv"
            | "doc" | "docx" | "docm" | "dot" | "dotx" | "dotm" | "rtf"
    )
}

fn unblock_zone_identifier(path: &Path) -> bool {
    #[cfg(windows)]
    {
        let ads = format!("{}:Zone.Identifier", path.to_string_lossy());
        return fs::remove_file(ads).is_ok();
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

fn fingerprint(path: &Path, size: u64) -> Option<String> {
    const CHUNK: u64 = 4 * 1024 * 1024;
    let mut f = File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];

    if size <= 16 * CHUNK {
        loop {
            let n = f.read(&mut buf).ok()?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
    } else {
        for at in [0, size / 2, size - CHUNK] {
            f.seek(SeekFrom::Start(at)).ok()?;
            let mut rem = CHUNK as usize;
            while rem > 0 {
                let to_read = rem.min(buf.len());
                let n = f.read(&mut buf[..to_read]).ok()?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
                rem -= n;
            }
        }
    }
    Some(format!("{:x}", hasher.finalize()))
}

fn is_copy_name(stem: &str) -> bool {
    let low = stem.to_ascii_lowercase();
    low.ends_with(" copy")
        || low.contains(" - copy")
        || (low.ends_with(')') && low.contains(" ("))
}

fn mark_duplicates(items: &mut [FileItem]) {
    let mut by_size: HashMap<u64, Vec<usize>> = HashMap::new();
    for (idx, item) in items.iter().enumerate() {
        if item.size > 0 {
            by_size.entry(item.size).or_default().push(idx);
        }
    }

    let candidate_indices: Vec<usize> = by_size
        .values()
        .filter(|g| g.len() >= 2)
        .flatten()
        .copied()
        .collect();

    let hashes: HashMap<usize, String> = candidate_indices
        .into_par_iter()
        .filter_map(|idx| {
            let item = &items[idx];
            fingerprint(&item.source_path, item.size).map(|h| (idx, h))
        })
        .collect();

    for group in by_size.values() {
        if group.len() < 2 {
            continue;
        }
        let mut by_hash: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for &idx in group {
            if let Some(h) = hashes.get(&idx) {
                by_hash.entry(h.as_str()).or_default().push(idx);
            }
        }
        for mut same in by_hash.into_values() {
            if same.len() < 2 {
                continue;
            }
            same.sort_by_key(|&idx| {
                let it = &items[idx];
                let stem = Path::new(&it.name)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("");
                (is_copy_name(stem), it.time, it.name.len())
            });
            let original_name = items[same[0]].name.clone();
            for &dup_idx in &same[1..] {
                let was = items[dup_idx].kind.clone();
                items[dup_idx].was = Some(was);
                items[dup_idx].kind = "dup".into();
                items[dup_idx].copy_of = Some(original_name.clone());
            }
        }
    }
}

fn free_name(folder: &Path, name: &str) -> Result<String, String> {
    if !folder.join(name).exists() {
        return Ok(name.to_string());
    }
    let (stem, dot, ext) = if let Some(rest) = name.strip_prefix('.') {
        match rest.rsplit_once('.') {
            Some((s_rest, e)) => (&name[..1 + s_rest.len()], ".", e),
            None => (name, "", ""),
        }
    } else {
        match name.rsplit_once('.') {
            Some((s, e)) => (s, ".", e),
            None => (name, "", ""),
        }
    };
    for i in 2..10000 {
        let candidate = format!("{stem} ({i}){dot}{ext}");
        if !folder.join(&candidate).exists() {
            return Ok(candidate);
        }
    }
    Err(format!("no free name for {name}"))
}

fn safe_move(src: &Path, dst: &Path) -> Result<(), String> {
    if dst.exists() {
        return Err("a file with this name is already there".into());
    }
    match fs::rename(src, dst) {
        Ok(_) => Ok(()),
        Err(_) => {
            fs::copy(src, dst).map_err(|e| e.to_string())?;
            fs::remove_file(src).map_err(|e| e.to_string())?;
            Ok(())
        }
    }
}

fn history_path() -> PathBuf {
    app_dir().join("history.json")
}

fn read_history() -> Vec<HistoryRun> {
    let p = history_path();
    let Ok(raw) = fs::read_to_string(p) else {
        return Vec::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn write_history(runs: &[HistoryRun]) -> Result<(), String> {
    let dir = app_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let p = history_path();
    let tmp = p.with_extension("tmp");
    let json = serde_json::to_string_pretty(runs).map_err(|e| e.to_string())?;
    fs::write(&tmp, json).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
    Ok(())
}

fn last_move(key: &str, root: &Path) -> Option<LastMoveInfo> {
    let root_str = root.to_string_lossy();
    for run in read_history().iter().rev() {
        if run.place == key && run.root == root_str {
            return Some(LastMoveInfo {
                count: run.moves.len(),
                when: run.when.clone(),
            });
        }
    }
    None
}

fn formatted_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Simple UTC timestamp string; avoids pulling chrono crate
    let days = secs / 86400;
    let rem = secs % 86400;
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    format!("day-{days} {hh:02}:{mm:02}")
}
