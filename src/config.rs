use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SubcategoryRule {
    pub name: String,
    pub enabled: bool,
    pub patterns: Vec<String>,
    pub extensions: Vec<String>,
}

impl Default for SubcategoryRule {
    fn default() -> Self {
        Self {
            name: String::new(),
            enabled: true,
            patterns: Vec::new(),
            extensions: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SubcategoryGroupConfig {
    pub enabled: bool,
    pub fallback: String,
    pub items: Vec<SubcategoryRule>,
}

impl Default for SubcategoryGroupConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            fallback: "General".into(),
            items: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub inside_mode: bool,
    pub rescan_category_folders: bool,
    pub fallback_folder: String,
    pub protected_folders: Vec<String>,
    pub collect_from_folders: Vec<String>,
    pub ignore_files: Vec<String>,
    pub unblock_documents_on_move: bool,
    pub rules: BTreeMap<String, Vec<String>>,
    pub subcategories: BTreeMap<String, SubcategoryGroupConfig>,
    pub script_protection: ScriptProtectionConfig,
    pub ai_categorization: AiConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScriptProtectionConfig {
    pub enabled: bool,
    pub quarantine_folder: String,
    pub risky_extensions: Vec<String>,
    pub suspicious_name_patterns: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AiConfig {
    pub enabled: bool,
    pub provider: String, // "gemini" | "ollama" | "off"
    pub gemini_api_key: String,
    pub gemini_model: String,
    pub ollama_endpoint: String,
    pub ollama_model: String,
    pub batch_size: usize,
    pub confidence_threshold: f64,
    pub unknown_or_fallback_only: bool,
}

fn s(items: &[&str]) -> Vec<String> {
    items.iter().map(|v| (*v).to_string()).collect()
}

impl Default for ScriptProtectionConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            quarantine_folder: "Security Review/Scripts".to_string(),
            risky_extensions: s(&[
                "bat", "cmd", "ps1", "vbs", "js", "jse", "wsf", "hta", "reg", "scr", "sh",
            ]),
            suspicious_name_patterns: s(&[
                "crack", "keygen", "patch", "activator", "hack", "inject", "payload", "autorun",
            ]),
        }
    }
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: "gemini".to_string(),
            gemini_api_key: String::new(),
            gemini_model: "gemini-2.5-flash-lite".to_string(),
            ollama_endpoint: "http://127.0.0.1:11434".to_string(),
            ollama_model: "qwen2.5:7b".to_string(),
            batch_size: 30,
            confidence_threshold: 0.72,
            unknown_or_fallback_only: true,
        }
    }
}

fn sub_rule(name: &str, patterns: &[&str], extensions: &[&str]) -> SubcategoryRule {
    SubcategoryRule {
        name: name.into(),
        enabled: true,
        patterns: s(patterns),
        extensions: s(extensions),
    }
}

pub fn default_subcategories() -> BTreeMap<String, SubcategoryGroupConfig> {
    let mut map = BTreeMap::new();
    map.insert(
        "Images".into(),
        SubcategoryGroupConfig {
            enabled: true,
            fallback: "General".into(),
            items: vec![
                sub_rule("WhatsApp", &["whatsapp", "wa00", "-wa0"], &[]),
                sub_rule("Telegram", &["telegram", "photo_20"], &[]),
                sub_rule("Messenger", &["received_"], &[]),
                sub_rule("Social Media", &["instagram", "twitter", "twimg", "snapchat", "ig_"], &[]),
                sub_rule("Screenshots", &["screenshot", "screen shot", "screengrab", "screenclip", "snip", "printscreen", "screen capture"], &[]),
                sub_rule("Icons", &["icon", "logo", "favicon", "symbol", "badge"], &["ico", "svg"]),
                sub_rule("Camera", &["img_", "dsc", "pxl_", "camera", "mvimg", "webcapture"], &[]),
                sub_rule("Wallpapers", &["wallpaper", "wall paper", "desktop background", "lockscreen", "lock screen"], &[]),
                sub_rule("Diagrams", &["diagram", "flowchart", "wireframe", "uml", "architecture", "schematic", "blueprint"], &[]),
            ],
        },
    );
    map.insert(
        "Video".into(),
        SubcategoryGroupConfig {
            enabled: true,
            fallback: "General".into(),
            items: vec![
                sub_rule("WhatsApp", &["whatsapp", "wa00", "-wa0"], &[]),
                sub_rule("Telegram", &["telegram", "video_20"], &[]),
                sub_rule("Messenger", &["received_"], &[]),
                sub_rule("Social Media", &["instagram", "twitter", "twimg", "snapchat", "ig_"], &[]),
                sub_rule("Reels", &["reel", "instagram", "insta"], &[]),
                sub_rule("Shorts", &["short", "ytshort", "youtube short", "tiktok", "snap"], &[]),
                sub_rule("Camera", &["img_", "dsc", "pxl_", "camera", "dcim", "vid_", "webcapture"], &[]),
                sub_rule("Movies", &["movie", "1080p", "720p", "bluray", "brrip", "webrip", "x264", "x265", "h264", "h265", "hdrip"], &[]),
            ],
        },
    );
    map.insert(
        "Documents".into(),
        SubcategoryGroupConfig {
            enabled: true,
            fallback: "General".into(),
            items: vec![
                sub_rule("Invoices", &["invoice", "receipt", "bill", "tax invoice"], &[]),
                sub_rule("ERP/Assignments", &["assignment", "asignment", "studentsubmission"], &[]),
                sub_rule("ERP/Admit Cards", &["admit card", "admit_card", "hall ticket"], &[]),
                sub_rule("ERP/Course Syllabus", &["course_syllabus", "course syllabus", "syllabus"], &[]),
                sub_rule("ERP/E-Notes", &["e-notes", "enotes", "notes_"], &[]),
                sub_rule("ERP/Grade Sheets", &["grade_sheet", "grade sheet", "marksheet", "mark sheet"], &[]),
                sub_rule("Shared Tutorials", &["tutorial", "worksheet", "workbook", "guide", "handbook"], &[]),
                sub_rule("Exam Papers", &["_ay", "sem", "exam", "internal", "retest", "regular", "backlog", "paper", "soe"], &[]),
                sub_rule("Resumes", &["resume", "cv", "curriculum vitae", "cover letter", "coverletter"], &[]),
                sub_rule("Certificates", &["certificate", "certification", "diploma", "credential", "award", "achievement"], &[]),
                sub_rule("eBooks", &["ebook", "e-book", "kindle", "epub"], &[]),
                sub_rule("Cheat Sheets", &["cheat sheet", "cheatsheet", "cheat_sheet", "quick reference", "quickref"], &[]),
                sub_rule("Reports", &["report", "analysis", "findings", "summary report"], &[]),
                sub_rule("Presentations", &["presentation", "slides", "deck", "pitch"], &[]),
                sub_rule("Letters", &["letter", "recommendation", "reference letter", "offer letter", "appointment"], &[]),
            ],
        },
    );
    map.insert(
        "Programs".into(),
        SubcategoryGroupConfig {
            enabled: true,
            fallback: "General".into(),
            items: vec![
                sub_rule("Windows", &["windows", "win", "setup", "installer"], &["exe", "msi", "msix", "msixbundle", "appx", "appxbundle", "appinstaller"]),
                sub_rule("Android", &["android", "apkmirror", "arm64", "xapk", "bundle"], &["apk", "apks", "xapk"]),
                sub_rule("JAR/Minecraft", &["minecraft", "forge", "fabric", "optifine", "paper", "spigot", "bukkit"], &["jar"]),
            ],
        },
    );
    map
}

impl Default for AppConfig {
    fn default() -> Self {
        let mut rules = BTreeMap::new();
        rules.insert("Images".into(), s(&["jpg", "jpeg", "png", "webp", "gif", "bmp", "svg", "ico", "heic", "heif", "tif", "tiff", "avif"]));
        rules.insert("Documents".into(), s(&["pdf", "doc", "docx", "txt", "rtf", "md", "odt", "epub"]));
        rules.insert("Spreadsheets".into(), s(&["xls", "xlsx", "xlsm", "csv", "tsv", "ods"]));
        rules.insert("Slides".into(), s(&["ppt", "pptx", "key", "odp"]));
        rules.insert("Video".into(), s(&["mp4", "mkv", "avi", "mov", "webm", "flv", "m4v", "wmv", "3gp"]));
        rules.insert("Music".into(), s(&["mp3", "wav", "flac", "aac", "ogg", "m4a", "opus", "wma"]));
        rules.insert("Compressed".into(), s(&["zip", "rar", "7z", "tar", "gz", "bz2", "xz", "zst"]));
        rules.insert("Programs".into(), s(&["exe", "msi", "msix", "msixbundle", "appx", "appxbundle", "apk", "apks", "xapk", "jar", "appinstaller", "dmg", "pkg", "deb", "appimage"]));
        rules.insert("CodeAndMarkup".into(), s(&["ts", "js", "sh", "ps1", "bat", "cmd", "html", "htm", "xml", "json", "css", "scss", "tsx", "jsx", "c", "cpp", "h", "hpp", "java", "py", "go", "rs", "php", "sql", "yaml", "yml", "toml"]));
        rules.insert("NetworkAndDesign".into(), s(&["pkt", "circ", "cdr"]));
        rules.insert("Trading".into(), s(&["mq4", "mq5", "mqh", "ex4", "ex5"]));

        Self {
            inside_mode: true,
            rescan_category_folders: true,
            fallback_folder: "Others".into(),
            protected_folders: s(&["Security Review", "MYSY", "Pinterest", "Ingragram"]),
            collect_from_folders: s(&["Quick Share", "Phone Link"]),
            ignore_files: s(&[
                "sort-files.ts",
                "sort-files.bat",
                "open-all-documents.bat",
                "file-sorter.config.json",
                "desktop.ini",
                "thumbs.db",
                ".ds_store",
                ".localized",
            ]),
            unblock_documents_on_move: true,
            rules,
            subcategories: default_subcategories(),
            script_protection: ScriptProtectionConfig::default(),
            ai_categorization: AiConfig::default(),
        }
    }
}

pub fn app_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".sortmyfiles")
}

pub fn default_config_path() -> PathBuf {
    app_dir().join("config.json")
}

pub fn load_or_create_config(path: &Path) -> Result<AppConfig, String> {
    if path.exists() {
        let raw = fs::read_to_string(path).map_err(|e| format!("Failed to read config {}: {e}", path.display()))?;
        let mut cfg: AppConfig = serde_json::from_str(&raw).map_err(|e| format!("Invalid config JSON: {e}"))?;
        if cfg.subcategories.is_empty() {
            cfg.subcategories = default_subcategories();
        }
        if cfg.ai_categorization.gemini_api_key.is_empty() {
            if let Ok(env_key) = std::env::var("GEMINI_API_KEY") {
                cfg.ai_categorization.gemini_api_key = env_key;
            }
        }
        return Ok(cfg);
    }
    let mut cfg = AppConfig::default();
    if let Ok(env_key) = std::env::var("GEMINI_API_KEY") {
        if !env_key.is_empty() {
            cfg.ai_categorization.gemini_api_key = env_key;
            cfg.ai_categorization.enabled = true;
        }
    }
    save_config(path, &cfg)?;
    Ok(cfg)
}

pub fn save_config(path: &Path, cfg: &AppConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create config dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| format!("Failed to serialize config: {e}"))?;
    fs::write(path, json).map_err(|e| format!("Failed to write config {}: {e}", path.display()))?;
    Ok(())
}
