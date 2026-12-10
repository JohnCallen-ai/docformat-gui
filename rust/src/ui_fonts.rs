//! 字体注册：优先加载系统中文字体，供自绘预览使用。

use eframe::egui;
use std::path::PathBuf;

const FONT_FAMILIES: [(&str, &[&str]); 5] = [
    (
        "FangSong",
        &["simfang.ttf", "STFANGSO.TTF", "FZFangSong-Z02S.ttf"],
    ),
    ("Hei", &["simhei.ttf", "STHEITI.TTF", "msyh.ttc"]),
    ("Kai", &["simkai.ttf", "STKAITI.TTF"]),
    ("Song", &["simsun.ttc", "simsun.ttf", "STSONG.TTF"]),
    (
        "XiaoBiaoSong",
        &["FZXBSJW.TTF", "FZXBSJW.ttf", "方正小标宋简体.ttf"],
    ),
];

fn font_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = vec![
        PathBuf::from("C:/Windows/Fonts"),
        FilelessFonts::home(),
        PathBuf::from("/usr/share/fonts/truetype"),
        PathBuf::from("/usr/share/fonts/opentype"),
        PathBuf::from("/usr/share/fonts"),
    ];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            dirs.push(dir.join("fonts"));
        }
    }
    dirs
}

struct FilelessFonts;
impl FilelessFonts {
    fn home() -> PathBuf {
        std::env::var("WINDIR")
            .ok()
            .map(|w| PathBuf::from(w).join("Fonts"))
            .unwrap_or_else(|| PathBuf::from("C:/Windows/Fonts"))
    }
}

fn find_font(names: &[&str]) -> Option<(String, Vec<u8>)> {
    for dir in font_dirs() {
        for name in names {
            let p = dir.join(name);
            if p.is_file() {
                if let Ok(bytes) = std::fs::read(&p) {
                    if bytes.len() > 1024 {
                        return Some((name.to_string(), bytes));
                    }
                }
            }
        }
    }
    for dir in ["/usr/share/fonts", "/usr/local/share/fonts"] {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    if let Ok(inner) = std::fs::read_dir(&p) {
                        for f in inner.flatten() {
                            let fp = f.path();
                            if let Some(n) = fp.file_name().and_then(|s| s.to_str()) {
                                if names.iter().any(|t| t.eq_ignore_ascii_case(n)) {
                                    if let Ok(b) = std::fs::read(&fp) {
                                        return Some((n.to_string(), b));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

pub fn install_fonts(ctx: &egui::Context) -> Vec<String> {
    let mut fonts = egui::FontDefinitions::default();
    let mut loaded: Vec<String> = Vec::new();
    for (family, names) in FONT_FAMILIES {
        if let Some((_, bytes)) = find_font(names) {
            fonts
                .font_data
                .insert(family.to_string(), egui::FontData::from_owned(bytes).into());
            loaded.push(family.to_string());
        }
    }
    let fallback = ["FangSong", "Song", "Hei", "Kai"]
        .iter()
        .find(|f| loaded.iter().any(|l| l == *f))
        .map(|s| s.to_string());

    for family in ["FangSong", "Hei", "Kai", "Song", "XiaoBiaoSong"] {
        let mut chain: Vec<String> = Vec::new();
        if loaded.iter().any(|l| l == family) {
            chain.push(family.to_string());
        }
        if let Some(fb) = &fallback {
            if fb != family {
                chain.push(fb.clone());
            }
        }
        if !chain.is_empty() {
            fonts
                .families
                .insert(egui::FontFamily::Name(family.into()), chain);
        }
    }
    if let Some(fb) = &fallback {
        for base in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            if let Some(list) = fonts.families.get_mut(&base) {
                list.insert(0, fb.clone());
            }
        }
    }
    ctx.set_fonts(fonts);
    loaded
}
