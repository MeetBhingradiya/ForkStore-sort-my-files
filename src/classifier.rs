use crate::config::AppConfig;
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct Classification {
    pub kind: String,          // visual kind for UI: img, shot, vid, aud, doc, sheet, slide, arch, inst, code, other
    pub target_folder: String, // e.g. "Images", "Documents", "Trading", "Security Review/Scripts"
    pub subfolder: String,     // e.g. "WhatsApp", "ERP/Assignments", "JAR/Minecraft", ""
    pub reason: String,
}

#[derive(Debug, Clone, Copy)]
pub struct ImageProbe {
    pub width: u32,
    pub height: u32,
}

pub fn ext_of(name: &str) -> String {
    let trimmed = name.strip_prefix('.').unwrap_or(name);
    match trimmed.rsplit_once('.') {
        Some((_, ext)) => ext.to_ascii_lowercase(),
        None => String::new(),
    }
}

pub fn build_ext_index(cfg: &AppConfig) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for (folder, exts) in &cfg.rules {
        for ext in exts {
            let clean = ext.trim_start_matches('.').to_ascii_lowercase();
            if !clean.is_empty() {
                map.insert(clean, folder.clone());
            }
        }
    }
    map
}

pub fn folder_to_visual_kind(folder: &str, subfolder: &str) -> String {
    let f = folder.to_ascii_lowercase();
    let sf = subfolder.to_ascii_lowercase();
    if f == "images" || f == "photos" {
        if sf == "screenshots" {
            return "shot".into();
        }
        return "img".into();
    }
    if f == "screenshots" {
        return "shot".into();
    }
    if f == "video" || f == "videos" {
        return "vid".into();
    }
    if f == "music" || f == "audio" {
        return "aud".into();
    }
    if f == "spreadsheets" {
        return "sheet".into();
    }
    if f == "slides" {
        return "slide".into();
    }
    if f == "documents" {
        return "doc".into();
    }
    if f == "compressed" || f == "archives" {
        return "arch".into();
    }
    if f == "programs" || f == "installers" {
        return "inst".into();
    }
    if f == "codeandmarkup" || f == "code" || f == "trading" || f == "networkanddesign" || f.contains("security") {
        return "code".into();
    }
    "other".into()
}

fn has_any(haystack: &str, patterns: &[String]) -> bool {
    patterns.iter().any(|p| !p.is_empty() && haystack.contains(&p.to_ascii_lowercase()))
}

fn is_wa_pattern(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    low.starts_with("whatsapp image")
        || low.starts_with("whatsapp video")
        || low.contains("-wa0")
        || low.contains("_wa0")
}

pub fn probe_image_dimensions(path: &Path, ext: &str) -> Option<ImageProbe> {
    if ext == "ico" || ext == "svg" {
        return Some(ImageProbe { width: 128, height: 128 });
    }
    let mut f = File::open(path).ok()?;
    let mut buf = [0u8; 65536];
    let n = f.read(&mut buf).ok()?;
    let b = &buf[..n];

    // PNG
    if n >= 24 && &b[0..4] == b"\x89PNG" {
        let w = u32::from_be_bytes([b[16], b[17], b[18], b[19]]);
        let h = u32::from_be_bytes([b[20], b[21], b[22], b[23]]);
        return Some(ImageProbe { width: w, height: h });
    }
    // GIF
    if n >= 10 && &b[0..3] == b"GIF" {
        let w = u16::from_le_bytes([b[6], b[7]]) as u32;
        let h = u16::from_le_bytes([b[8], b[9]]) as u32;
        return Some(ImageProbe { width: w, height: h });
    }
    // BMP
    if n >= 26 && &b[0..2] == b"BM" {
        let w = i32::from_le_bytes([b[18], b[19], b[20], b[21]]).unsigned_abs();
        let h = i32::from_le_bytes([b[22], b[23], b[24], b[25]]).unsigned_abs();
        return Some(ImageProbe { width: w, height: h });
    }
    // JPEG
    if n >= 4 && b[0] == 0xff && b[1] == 0xd8 {
        let mut off = 2usize;
        while off + 9 < n {
            if b[off] != 0xff {
                off += 1;
                continue;
            }
            let marker = b[off + 1];
            let has_len = !matches!(marker, 0xd8 | 0xd9 | 0x01) && !(0xd0..=0xd7).contains(&marker);
            if !has_len || off + 4 > n {
                off += 2;
                continue;
            }
            let len = u16::from_be_bytes([b[off + 2], b[off + 3]]) as usize;
            if len < 2 || off + 2 + len > n {
                break;
            }
            let is_sof = matches!(marker, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf);
            if is_sof && off + 9 < n {
                let h = u16::from_be_bytes([b[off + 5], b[off + 6]]) as u32;
                let w = u16::from_be_bytes([b[off + 7], b[off + 8]]) as u32;
                return Some(ImageProbe { width: w, height: h });
            }
            off += 2 + len;
        }
    }
    // WEBP
    if n >= 30 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        if &b[12..16] == b"VP8X" {
            let w = 1 + b[24] as u32 + ((b[25] as u32) << 8) + ((b[26] as u32) << 16);
            let h = 1 + b[27] as u32 + ((b[28] as u32) << 8) + ((b[29] as u32) << 16);
            return Some(ImageProbe { width: w, height: h });
        }
        if &b[12..16] == b"VP8 " {
            let w = (u16::from_le_bytes([b[26], b[27]]) & 0x3fff) as u32;
            let h = (u16::from_le_bytes([b[28], b[29]]) & 0x3fff) as u32;
            return Some(ImageProbe { width: w, height: h });
        }
    }
    None
}

pub fn detect_subfolder(
    target_folder: &str,
    file_name: &str,
    ext: &str,
    cfg: &AppConfig,
    probe: Option<ImageProbe>,
) -> String {
    let low_folder = target_folder.to_ascii_lowercase();
    let name = file_name.to_ascii_lowercase();

    // Resolve alias for built-in folder names
    let lookup_key = match low_folder.as_str() {
        "photos" => "images",
        "videos" => "video",
        "installers" => "programs",
        other => other,
    };

    let group = cfg
        .subcategories
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(target_folder) || k.eq_ignore_ascii_case(lookup_key))
        .map(|(_, v)| v);

    let Some(group) = group else {
        return String::new();
    };
    if !group.enabled {
        return String::new();
    }

    for rule in &group.items {
        if !rule.enabled || rule.name.trim().is_empty() {
            continue;
        }
        let rule_low = rule.name.to_ascii_lowercase();
        let ext_hit = rule.extensions.iter().any(|e| e.eq_ignore_ascii_case(ext));
        let pat_hit = has_any(&name, &rule.patterns);
        let wa_hit = rule_low == "whatsapp" && is_wa_pattern(file_name);

        if ext_hit || pat_hit || wa_hit {
            if rule_low == "jar/minecraft" && ext == "jar" && !pat_hit {
                return "JAR/General".into();
            }
            return rule.name.clone();
        }
    }

    // Image dimension fallback when Icons / Camera are enabled
    if lookup_key == "images" {
        if let Some(p) = probe {
            if p.width > 0 && p.height > 0 {
                let max_d = p.width.max(p.height) as f64;
                let min_d = p.width.min(p.height).max(1) as f64;
                let ratio = max_d / min_d;
                if max_d <= 512.0 && ratio <= 1.35 && group.items.iter().any(|r| r.enabled && r.name.eq_ignore_ascii_case("Icons")) {
                    return "Icons".into();
                }
                if max_d >= 960.0 && (1.2..=2.4).contains(&ratio) && group.items.iter().any(|r| r.enabled && r.name.eq_ignore_ascii_case("Camera")) {
                    return "Camera".into();
                }
            }
        }
    }

    group.fallback.clone()
}

pub fn classify_file(
    path: &Path,
    file_name: &str,
    cfg: &AppConfig,
    ext_index: &HashMap<String, String>,
) -> Classification {
    let ext = ext_of(file_name);
    let low_name = file_name.to_ascii_lowercase();

    // 1. Script & suspicious file quarantine
    if cfg.script_protection.enabled {
        let risky_ext = cfg
            .script_protection
            .risky_extensions
            .iter()
            .any(|e| e.eq_ignore_ascii_case(&ext));
        let suspicious = has_any(&low_name, &cfg.script_protection.suspicious_name_patterns);
        if risky_ext || suspicious {
            return Classification {
                kind: "code".into(),
                target_folder: cfg.script_protection.quarantine_folder.clone(),
                subfolder: String::new(),
                reason: if risky_ext { "risky-script" } else { "suspicious-name" }.into(),
            };
        }
    }

    // 2. Rule-based extension mapping
    let target_folder = ext_index
        .get(&ext)
        .cloned()
        .unwrap_or_else(|| cfg.fallback_folder.clone());

    let probe = if target_folder.eq_ignore_ascii_case("images")
        || target_folder.eq_ignore_ascii_case("photos")
    {
        probe_image_dimensions(path, &ext)
    } else {
        None
    };

    let subfolder = detect_subfolder(&target_folder, file_name, &ext, cfg, probe);
    let kind = folder_to_visual_kind(&target_folder, &subfolder);
    let reason = if ext_index.contains_key(&ext) {
        "rule".into()
    } else {
        "fallback".into()
    };

    Classification {
        kind,
        target_folder,
        subfolder,
        reason,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_filenames_do_not_panic() {
        assert_eq!(ext_of("🍀test.pdf"), "pdf");
        assert_eq!(ext_of("નમસ્તે.JPG"), "jpg");
        assert_eq!(ext_of(".gitignore"), "");
        assert_eq!(ext_of("📌note"), "");
    }

    #[test]
    fn subcategory_and_quarantine_routing() {
        let cfg = AppConfig::default();
        let idx = build_ext_index(&cfg);

        let a = classify_file(Path::new("Assignment_1.pdf"), "Assignment_1.pdf", &cfg, &idx);
        assert_eq!(a.target_folder, "Documents");
        assert_eq!(a.subfolder, "ERP/Assignments");

        let b = classify_file(Path::new("crack.bat"), "crack.bat", &cfg, &idx);
        assert_eq!(b.target_folder, "Security Review/Scripts");
        assert_eq!(b.reason, "risky-script");

        let c = classify_file(Path::new("optifine.jar"), "optifine.jar", &cfg, &idx);
        assert_eq!(c.target_folder, "Programs");
        assert_eq!(c.subfolder, "JAR/Minecraft");
    }
}
