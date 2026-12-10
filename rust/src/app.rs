//! 桌面界面（egui）与交互编排。

use crate::classify::classify_blocks;
use crate::docx;
use crate::model::{Block, Para, ParaKind};
use crate::preview::{self, Placed, PT_PER_MM};
use crate::spec::{Align, FormatSpec, PageNumAlign, PageSpec, PresetStore, TypeFmt};
use crate::web;
use eframe::egui;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};

pub struct App {
    spec: FormatSpec,
    blocks: Vec<Block>,
    src_path: Option<PathBuf>,
    layout: preview::Layout,
    store: PresetStore,
    preset_sel: String,
    preset_name_buf: String,
    rename_buf: String,
    output_dir: Option<PathBuf>,
    output_name: String,
    url_buf: String,
    paste_buf: String,
    show_paste: bool,
    show_about: bool,
    show_settings: bool,
    spec_backup: Option<FormatSpec>,
    last_out: Option<PathBuf>,
    log: Vec<String>,
    zoom: f32,
    busy: Option<String>,
    web_rx: Option<Receiver<Result<web::WebDoc, String>>>,
    toast: Option<(String, f64)>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::install_fonts(&cc.egui_ctx);
        apply_paper_style(&cc.egui_ctx);

        let store = PresetStore::load();
        let spec = store.presets.first().cloned().unwrap_or_default();
        let preset_sel = spec.name.clone();
        let layout = preview::layout(&[], &spec);
        Self {
            spec,
            blocks: Vec::new(),
            src_path: None,
            layout,
            store,
            preset_sel,
            preset_name_buf: String::new(),
            rename_buf: String::new(),
            output_dir: None,
            output_name: String::new(),
            url_buf: String::new(),
            paste_buf: String::new(),
            show_paste: false,
            show_about: false,
            show_settings: false,
            spec_backup: None,
            last_out: None,
            log: vec!["就绪：打开 docx / txt / md，或抓取网址正文。".to_string()],
            zoom: 1.0,
            busy: None,
            web_rx: None,
            toast: None,
        }
    }

    fn push_log(&mut self, msg: impl Into<String>) {
        let m = msg.into();
        self.log.push(m.clone());
        if self.log.len() > 30 {
            self.log.remove(0);
        }
        self.toast = Some((m, 0.0));
    }

    fn rebuild(&mut self) {
        self.layout = preview::layout(&self.blocks, &self.spec);
    }

    fn after_content_change(&mut self) {
        classify_blocks(&mut self.blocks);
        normalize_blocks(&mut self.blocks, &self.spec);
        classify_blocks(&mut self.blocks);
        self.rebuild();
    }

    fn open_path(&mut self, path: PathBuf) {
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "docx" => match docx::read_docx(&path) {
                Ok(out) => {
                    self.blocks = out.blocks;
                    if let Some(page) = out.page {
                        // 只接收纸张与页边距，页码样式沿用当前预设
                        self.spec.page.width_mm = page.width_mm;
                        self.spec.page.height_mm = page.height_mm;
                        self.spec.page.top = page.top;
                        self.spec.page.bottom = page.bottom;
                        self.spec.page.left = page.left;
                        self.spec.page.right = page.right;
                        self.spec.page.landscape = page.landscape;
                    }
                    self.after_content_change();
                    self.push_log(format!(
                        "已载入 {}：{} 段、{} 字",
                        path.file_name().unwrap_or_default().to_string_lossy(),
                        self.blocks.len(),
                        char_count(&self.blocks)
                    ));
                }
                Err(e) => self.push_log(format!("读取失败：{e}")),
            },
            "txt" | "md" | "text" => match std::fs::read(&path) {
                Ok(bytes) => {
                    let text = decode_text(&bytes);
                    let md = ext == "md";
                    self.blocks = if md {
                        blocks_from_markdown(&text)
                    } else {
                        crate::classify::blocks_from_text(
                            &text,
                            self.spec.merge_lines,
                            self.spec.normalize_punct,
                        )
                    };
                    self.after_content_change();
                    self.push_log(format!("已载入文本：{} 字", char_count(&self.blocks)));
                }
                Err(e) => self.push_log(format!("读取失败：{e}")),
            },
            _ => self.push_log("只支持 .docx / .txt / .md（.doc、.wps 请先在 Word 中另存为 docx）"),
        }
        if self.output_name.trim().is_empty() || self.src_path.is_none() {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
            self.output_name = format!("{stem}_已排版.docx");
        }
        self.src_path = Some(path.clone());
        self.output_dir = path.parent().map(|p| p.to_path_buf());
    }

    fn save_output(&mut self) {
        if self.blocks.is_empty() {
            self.push_log("没有内容可输出，请先打开文档或抓取网页。");
            return;
        }
        let dir = self
            .output_dir
            .clone()
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let name = if self.output_name.trim().is_empty() {
            "排版结果.docx".to_string()
        } else {
            self.output_name.trim().to_string()
        };
        let name = if name.to_lowercase().ends_with(".docx") {
            name
        } else {
            format!("{name}.docx")
        };
        let out = dir.join(name);
        match docx::write_docx(&self.blocks, &self.spec, &out) {
            Ok(()) => {
                self.last_out = Some(out.clone());
                self.push_log(format!("已保存：{}", out.display()))
            }
            Err(e) => self.push_log(format!("保存失败：{e}")),
        }
    }

    fn load_sample_format(&mut self, path: PathBuf) {
        match docx::read_docx(&path) {
            Ok(out) => {
                let mut blocks = out.blocks;
                classify_blocks(&mut blocks);
                let (spec, notes) = crate::sample::spec_from_sample(&out.samples, &blocks, out.page, &self.spec);
                self.spec = spec;
                self.preset_sel = String::new();
                self.preset_name_buf = format!(
                    "{} 提取",
                    path.file_stem().unwrap_or_default().to_string_lossy()
                );
                self.rebuild();
                self.spec.name = self.preset_name_buf.clone();
                self.push_log(format!("已读取样本排版参数：{notes}"));
                self.push_log("给这套格式起个名字后点「另存为预设」即可长期复用。");
            }
            Err(e) => self.push_log(format!("读取样本失败：{e}")),
        }
    }

    fn start_fetch(&mut self) {
        let url = self.url_buf.trim().to_string();
        if url.is_empty() {
            self.push_log("请先填入网址。");
            return;
        }
        let (tx, rx) = channel();
        self.web_rx = Some(rx);
        self.busy = Some(format!("正在抓取：{url}"));
        std::thread::spawn(move || {
            let r = web::fetch(&url);
            let _ = tx.send(r);
        });
    }

    fn poll_fetch(&mut self) {
        let Some(rx) = &self.web_rx else { return };
        match rx.try_recv() {
            Ok(Ok(doc)) => {
                self.blocks = doc.blocks;
                self.after_content_change();
                self.output_name = format!(
                    "{}_网页排版.docx",
                    sanitize_filename(if doc.title.is_empty() { "网页正文" } else { &doc.title })
                );
                self.push_log(format!(
                    "已抓取正文：{} 段 / {} 字（来源 {}）",
                    char_count(&self.blocks),
                    char_count(&self.blocks),
                    doc.source_url
                ));
                self.web_rx = None;
                self.busy = None;
            }
            Ok(Err(e)) => {
                self.push_log(format!("抓取失败：{e}"));
                self.show_paste = true;
                self.web_rx = None;
                self.busy = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(_) => {
                self.web_rx = None;
                self.busy = None;
            }
        }
    }

    fn apply_pasted_text(&mut self) {
        let text = self.paste_buf.clone();
        if text.trim().is_empty() {
            self.push_log("粘贴框是空的。");
            return;
        }
        self.blocks = crate::classify::blocks_from_text(
            &text,
            true,
            self.spec.normalize_punct,
        );
        self.after_content_change();
        self.push_log(format!("已从粘贴内容排版：{} 字", char_count(&self.blocks)));
        self.show_paste = false;
    }
}

fn char_count(blocks: &[Block]) -> usize {
    blocks
        .iter()
        .map(|b| match b {
            Block::Para(p) => p.text.chars().count(),
            Block::Table(t) => t.rows.iter().flatten().map(|c| c.chars().count()).sum(),
        })
        .sum()
}

fn sanitize_filename(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| if "\\/:*?\"<>|".contains(c) || c == '\n' { ' ' } else { c })
        .collect();
    let t = cleaned.trim();
    let t: String = t.chars().take(40).collect();
    if t.is_empty() {
        "网页正文".into()
    } else {
        t
    }
}

fn decode_text(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => {
            let (cow, _, _) = encoding_rs::GB18030.decode(bytes);
            cow.into_owned()
        }
    }
}

fn blocks_from_markdown(text: &str) -> Vec<Block> {
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with("```") {
            continue;
        }
        let (kind, body) = if t.starts_with("#### ") {
            (ParaKind::H4, t.trim_start_matches('#').trim())
        } else if t.starts_with("### ") {
            (ParaKind::H3, t.trim_start_matches('#').trim())
        } else if t.starts_with("## ") {
            (ParaKind::H2, t.trim_start_matches('#').trim())
        } else if t.starts_with("# ") {
            (ParaKind::H1, t.trim_start_matches('#').trim())
        } else {
            (ParaKind::Body, t)
        };
        let text = crate::text::normalize_punct(body);
        out.push(Block::Para(Para {
            kind,
            text,
            was_centered: false,
            lead_chars: 0,
            lead_level: 2,
        }));
    }
    out
}

fn normalize_blocks(blocks: &mut Vec<Block>, spec: &FormatSpec) {
    crate::split_title_note_block(blocks);
    for b in blocks {
        if let Block::Para(p) = b {
            if spec.normalize_punct {
                p.text = crate::text::normalize_punct(&p.text);
            }
            if spec.normalize_numbering {
                p.text = crate::text::normalize_numbering(&p.text);
            }
            p.text = crate::text::fix_article_prefix(&p.text);
            p.text = crate::text::fix_chapter_heading(&p.text);
        }
    }
}

// -------------------------------------------------------------------------------
// 界面
// ---------------------------------------------------------------------------------------
const PAPER_BG: egui::Color32 = egui::Color32::from_rgb(0xF6, 0xF1, 0xE7);
const CARD_BG: egui::Color32 = egui::Color32::from_rgb(0xFC, 0xF8, 0xEF);
const LINE_C: egui::Color32 = egui::Color32::from_rgb(0xDF, 0xD2, 0xBC);
const INK: egui::Color32 = egui::Color32::from_rgb(0x33, 0x26, 0x1C);
const MUTED: egui::Color32 = egui::Color32::from_rgb(0x82, 0x71, 0x5E);
const ACCENT: egui::Color32 = egui::Color32::from_rgb(0xA0, 0x45, 0x22);

fn apply_paper_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    let mut v = egui::Visuals::light();
    v.override_text_color = Some(INK);
    v.panel_fill = PAPER_BG;
    v.window_fill = CARD_BG;
    v.extreme_bg_color = egui::Color32::from_rgb(0xFF, 0xFD, 0xF8);
    v.faint_bg_color = egui::Color32::from_rgb(0xF1, 0xE9, 0xDB);
    v.window_stroke = egui::Stroke::new(1.0, LINE_C);
    v.window_corner_radius = egui::CornerRadius::same(4);
    v.menu_corner_radius = egui::CornerRadius::same(4);
    v.widgets.noninteractive.bg_fill = CARD_BG;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, LINE_C);
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, INK);
    v.widgets.noninteractive.corner_radius = egui::CornerRadius::same(3);
    v.widgets.inactive.bg_fill = egui::Color32::from_rgb(0xFF, 0xFC, 0xF5);
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, LINE_C);
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, INK);
    v.widgets.inactive.corner_radius = egui::CornerRadius::same(3);
    v.widgets.hovered.bg_fill = egui::Color32::from_rgb(0xF1, 0xE3, 0xD0);
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, ACCENT);
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, INK);
    v.widgets.hovered.corner_radius = egui::CornerRadius::same(3);
    v.widgets.active.bg_fill = egui::Color32::from_rgb(0xE7, 0xD4, 0xBA);
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0, ACCENT);
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0, INK);
    v.widgets.active.corner_radius = egui::CornerRadius::same(3);
    v.selection.bg_fill = egui::Color32::from_rgb(0xDC, 0xC5, 0xA2);
    v.selection.stroke = egui::Stroke::new(1.0, ACCENT);
    v.hyperlink_color = ACCENT;
    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 7.0);
    style.spacing.interact_size.y = 26.0;
    let serif = egui::FontFamily::Name("Song".into());
    style.text_styles.insert(
        egui::TextStyle::Heading,
        egui::FontId::new(24.0, serif.clone()),
    );
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::new(15.0, serif.clone()));
    style
        .text_styles
        .insert(egui::TextStyle::Button, egui::FontId::new(16.0, serif.clone()));
    style.text_styles.insert(
        egui::TextStyle::Small,
        egui::FontId::new(12.5, serif.clone()),
    );
    style.visuals.window_shadow = egui::epaint::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: egui::Color32::from_black_alpha(40),
    };
    ctx.set_style(style);
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_fetch();
        // 拖入文件
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if let Some(p) = dropped.first() {
            let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            if ext == "docx" && ctx.input(|i| i.modifiers.shift) {
                self.load_sample_format(p.clone());
            } else {
                self.open_path(p.clone());
            }
        }

        egui::TopBottomPanel::top("top")
            .frame(
                egui::Frame::NONE
                    .fill(CARD_BG)
                    .stroke(egui::Stroke::new(1.0, LINE_C))
                    .inner_margin(egui::Margin::symmetric(18, 9)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("公文格式处理工具")
                            .font(egui::FontId::new(19.0, egui::FontFamily::Name("Song".into())))
                            .color(INK),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("Rust 版 · GB/T 9704—2012")
                            .size(12.0)
                            .color(MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("关于 / 许可").clicked() {
                            self.show_about = true;
                        }
                        if ui.button("格式设置").clicked() {
                            self.spec_backup = Some(self.spec.clone());
                            self.show_settings = true;
                        }
                        if ui.button("读取样本格式").clicked() {
                            if let Some(p) = rfd::FileDialog::new()
                                .add_filter("Word 文档", &["docx"])
                                .pick_file()
                            {
                                self.load_sample_format(p);
                            }
                        }
                    });
                });
            });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some(b) = &self.busy {
                    ui.spinner();
                    ui.label(b.clone());
                } else {
                    ui.label(format!(
                        "段落 {} · 字数 {} · 页数 {}（估算）· 预设 {}",
                        char_count(&self.blocks),
                        char_count(&self.blocks),
                        self.layout.page_count(),
                        if self.spec.name.is_empty() { "未命名" } else { &self.spec.name }
                    ));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label("缩放");
                    ui.add(egui::Slider::new(&mut self.zoom, 0.4..=2.2).fixed_decimals(2));
                });
            });
        });

        if self.show_settings {
            let mut open = true;
            egui::Window::new("格式设置")
                .id(egui::Id::new("settings_dialog"))
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_size([980.0, 700.0])
                .min_size([820.0, 520.0])
                .pivot(egui::Align2::CENTER_CENTER)
                .default_pos(ctx.screen_rect().center())
                .show(ctx, |ui| {
                    ui.set_min_width(930.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("⚙  格式设置")
                                .font(egui::FontId::new(20.0, egui::FontFamily::Name("Song".into())))
                                .color(INK),
                        );
                        ui.label(egui::RichText::new("改动即时生效，取消可回退").size(12.0).color(MUTED));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("保存设置").clicked() {
                                self.store.upsert(self.spec.clone());
                                match self.store.save() {
                                    Ok(()) => self.push_log(format!("已保存格式设置「{}」", self.spec.name)),
                                    Err(e) => self.push_log(e),
                                }
                                self.spec_backup = None;
                                self.show_settings = false;
                            }
                            if ui.button("取消").clicked() {
                                if let Some(b) = self.spec_backup.take() {
                                    self.spec = b;
                                    self.rebuild();
                                }
                                self.show_settings = false;
                            }
                        });
                    });
                    ui.separator();
                    // 预设栏
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("当前预设").size(13.0).color(MUTED));
                        let names: Vec<String> = self.store.presets.iter().map(|p| p.name.clone()).collect();
                        let cur = if self.preset_sel.is_empty() {
                            "未命名".to_string()
                        } else {
                            self.preset_sel.clone()
                        };
                        egui::ComboBox::from_id_salt("dlg_preset")
                            .selected_text(cur)
                            .width(210.0)
                            .show_ui(ui, |ui| {
                                for n in &names {
                                    if ui.selectable_label(&self.preset_sel == n, n).clicked() {
                                        if let Some(p) = self.store.find(n) {
                                            self.spec = p.clone();
                                            self.preset_sel = n.clone();
                                            self.rebuild();
                                        }
                                    }
                                }
                            });
                        if ui.button("＋ 新建").clicked() {
                            let name = if self.preset_name_buf.trim().is_empty() {
                                format!("我的格式 {}", self.store.presets.len())
                            } else {
                                self.preset_name_buf.trim().to_string()
                            };
                            let mut spec = self.spec.clone();
                            spec.name = name.clone();
                            self.store.upsert(spec);
                            let _ = self.store.save();
                            self.preset_sel = name.clone();
                            self.spec.name = name.clone();
                            self.push_log(format!("已保存预设「{name}」"));
                        }
                        if ui.button("重命名").clicked() {
                            let old = self.preset_sel.clone();
                            let new = self.rename_buf.trim().to_string();
                            if old.is_empty() || new.is_empty() {
                                self.push_log("先选中一套预设，再填写新名称。");
                            } else if self.store.rename(&old, &new) {
                                let _ = self.store.save();
                                self.preset_sel = new.clone();
                                self.spec.name = new.clone();
                                self.push_log(format!("已重命名为「{new}」"));
                            } else {
                                self.push_log("重命名失败：名称重复或未找到原预设。");
                            }
                        }
                        if ui.button("删除").clicked() {
                            let name = self.preset_sel.clone();
                            if name.is_empty() {
                                self.push_log("请先选中要删除的预设。");
                            } else {
                                self.store.presets.retain(|p| p.name != name);
                                let _ = self.store.save();
                                if let Some(p) = self.store.presets.first().cloned() {
                                    self.spec = p.clone();
                                    self.preset_sel = p.name.clone();
                                    self.rebuild();
                                }
                                self.push_log(format!("已删除预设「{name}」"));
                            }
                        }
                        if ui.button("导出").clicked() {
                            if let Some(p) = rfd::FileDialog::new()
                                .add_filter("格式预设", &["json"])
                                .set_file_name(format!("{}.json", self.spec.name))
                                .save_file()
                            {
                                let text = serde_json::to_string_pretty(&self.spec).unwrap_or_default();
                                match std::fs::write(&p, text) {
                                    Ok(()) => self.push_log(format!("已导出：{}", p.display())),
                                    Err(e) => self.push_log(format!("导出失败：{e}")),
                                }
                            }
                        }
                        if ui.button("导入").clicked() {
                            if let Some(p) = rfd::FileDialog::new()
                                .add_filter("格式预设", &["json"])
                                .pick_file()
                            {
                                match std::fs::read_to_string(&p) {
                                    Ok(text) => match serde_json::from_str::<FormatSpec>(&text) {
                                        Ok(mut spec) => {
                                            if spec.name.trim().is_empty() {
                                                spec.name = p
                                                    .file_stem()
                                                    .map(|s| s.to_string_lossy().to_string())
                                                    .unwrap_or_else(|| "导入预设".to_string());
                                            }
                                            self.preset_sel = spec.name.clone();
                                            self.store.upsert(spec.clone());
                                            self.spec = spec;
                                            if let Err(e) = self.store.save() {
                                                self.push_log(e);
                                            } else {
                                                self.push_log("预设已导入。");
                                                self.rebuild();
                                            }
                                        }
                                        Err(e) => self.push_log(format!("导入失败：{e}")),
                                    },
                                    Err(e) => self.push_log(format!("读取文件失败：{e}")),
                                }
                            }
                        }
                        if ui.button("从样例学习样式").clicked() {
                            if let Some(p) = rfd::FileDialog::new()
                                .add_filter("Word 文档", &["docx"])
                                .pick_file()
                            {
                                self.load_sample_format(p);
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.preset_name_buf)
                                .hint_text("新预设名称")
                                .desired_width(200.0),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut self.rename_buf)
                                .hint_text("重命名后的名称")
                                .desired_width(200.0),
                        );
                    });
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .max_height(500.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                    ui.label(egui::RichText::new("纸张与页边距").size(14.0));
                    egui::Grid::new("page_grid")
                        .num_columns(2)
                        .spacing([8.0, 4.0])
                        .show(ui, |ui| {
                            ui.label("纸张");
                            egui::ComboBox::from_id_salt("paper")
                                .selected_text(paper_label(&self.spec.page))
                                .show_ui(ui, |ui| {
                                    for (name, w, h) in [
                                        ("A4（210×297）", 210.0f32, 297.0f32),
                                        ("A3（297×420）", 297.0, 420.0),
                                        ("B5（176×250）", 176.0, 250.0),
                                        ("16 开（184×260）", 184.0, 260.0),
                                    ] {
                                        if ui.selectable_label(false, name).clicked() {
                                            self.spec.page.width_mm = w;
                                            self.spec.page.height_mm = h;
                                            self.rebuild();
                                        }
                                    }
                                });
                            ui.end_row();
                            for (label, key) in [
                                ("上（cm）", 0),
                                ("下（cm）", 1),
                                ("左（cm）", 2),
                                ("右（cm）", 3),
                            ] {
                                ui.label(label);
                                let v = match key {
                                    0 => &mut self.spec.page.top,
                                    1 => &mut self.spec.page.bottom,
                                    2 => &mut self.spec.page.left,
                                    _ => &mut self.spec.page.right,
                                };
                                if ui.add(egui::DragValue::new(v).speed(0.05).range(0.5..=8.0)).changed() {
                                    self.rebuild();
                                }
                                ui.end_row();
                            }
                            ui.label("纸张方向");
                            let mut land = self.spec.page.landscape;
                            ui.horizontal(|ui| {
                                if ui.radio(!land, "纵向").clicked() {
                                    self.spec.page.landscape = false;
                                    self.rebuild();
                                }
                                if ui.radio(land, "横向").clicked() {
                                    self.spec.page.landscape = true;
                                    self.rebuild();
                                }
                            });
                            ui.end_row();
                        });

                    let num_before = serde_json::to_string(&self.spec.page.num).unwrap_or_default();
                    ui.collapsing("页码", |ui| {
                        ui.checkbox(&mut self.spec.page.num.enabled, "显示页码");
                        egui::ComboBox::from_id_salt("numalign")
                            .selected_text(self.spec.page.num.align.label())
                            .show_ui(ui, |ui| {
                                for a in PageNumAlign::ALL {
                                    if ui.selectable_label(self.spec.page.num.align == a, a.label()).clicked() {
                                        self.spec.page.num.align = a;
                                    }
                                }
                            });
                        ui.horizontal(|ui| {
                            ui.label("格式");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.spec.page.num.pattern)
                                    .desired_width(120.0)
                                    .hint_text("— {n} —"),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label("字体");
                            ui.add(egui::TextEdit::singleline(&mut self.spec.page.num.font).desired_width(100.0));
                            ui.label("字号");
                            ui.add(egui::DragValue::new(&mut self.spec.page.num.size).range(6.0..=22.0).speed(0.5));
                        });
                    });
                    if serde_json::to_string(&self.spec.page.num).unwrap_or_default() != num_before {
                        self.rebuild();
                    }

                    ui.separator();
                    egui::CollapsingHeader::new("高级设置 — 按段落类型独立配置")
                        .id_salt("adv_settings")
                        .default_open(false)
                        .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new("展开后可为每类段落单独指定中文字体、英数字体、字号、行距、加粗、缩进与对齐。")
                            .size(12.0)
                            .color(MUTED),
                    );
                    for kind in ParaKind::EDITABLE {
                        let label = kind.label();
                        let is_body = kind == ParaKind::Body;
                        let header = if is_body {
                            format!("{label}（默认）")
                        } else {
                            label.to_string()
                        };
                        egui::CollapsingHeader::new(header)
                            .id_salt(format!("fmt_{:?}", kind))
                            .default_open(is_body)
                            .show(ui, |ui| {
                                let before = serde_json::to_string(self.spec.type_fmt(kind)).unwrap_or_default();
                                {
                                    let fmt = self.spec.type_fmt_mut(kind);
                                    type_editor(ui, kind, fmt);
                                }
                                let after = serde_json::to_string(self.spec.type_fmt(kind)).unwrap_or_default();
                                if before != after {
                                    self.rebuild();
                                }
                                if ui.small_button("从此类开始同步到同类").clicked() {
                                    // 预留：批量同步
                                }
                            });
                    }
                        });

                    ui.separator();
                    ui.collapsing("清洗与导入", |ui| {
                        ui.checkbox(&mut self.spec.normalize_punct, "标点规范化（全角/省略号/破折号）");
                        ui.checkbox(&mut self.spec.normalize_numbering, "序号规范化（1、→1.；（一）统一）");
                        ui.checkbox(&mut self.spec.merge_lines, "文本导入时智能合并硬换行");
                        if ui.button("对当前内容重新清洗").clicked() {
                            let mut blocks = self.blocks.clone();
                            normalize_blocks(&mut blocks, &self.spec);
                            self.blocks = blocks;
                            classify_blocks(&mut self.blocks);
                            self.rebuild();
                            self.push_log("已重新清洗标点与序号。");
                        }
                    });

                    egui::Frame::NONE
                        .inner_margin(egui::Margin::symmetric(0, 8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if ui.button("恢复默认公文格式").clicked() {
                                    self.spec = crate::spec::official();
                                    self.preset_sel.clear();
                                    self.rebuild();
                                    self.push_log("已恢复默认公文格式参数。");
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.button("保存设置").clicked() {
                                        self.store.upsert(self.spec.clone());
                                        match self.store.save() {
                                            Ok(()) => self.push_log(format!("已保存格式设置「{}」", self.spec.name)),
                                            Err(e) => self.push_log(e),
                                        }
                                        self.spec_backup = None;
                                        self.show_settings = false;
                                    }
                                    if ui.button("取消").clicked() {
                                        if let Some(b) = self.spec_backup.take() {
                                            self.spec = b;
                                            self.rebuild();
                                        }
                                        self.show_settings = false;
                                    }
                                });
                            });
                        });
                    });
                });
            if !open {
                if let Some(b) = self.spec_backup.take() {
                    self.spec = b;
                    self.rebuild();
                }
                self.show_settings = false;
            }
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(PAPER_BG)
                    .inner_margin(egui::Margin::symmetric(22, 14)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let card = egui::Frame::NONE
                            .fill(CARD_BG)
                            .stroke(egui::Stroke::new(1.0, LINE_C))
                            .corner_radius(egui::CornerRadius::same(3))
                            .inner_margin(egui::Margin::symmetric(16, 12));

                        // 输入
                        card.show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("输入").color(MUTED).size(13.0));
                                ui.add_space(8.0);
                                let name = self
                                    .src_path
                                    .as_ref()
                                    .map(|p| {
                                        p.file_name()
                                            .map(|n| n.to_string_lossy().to_string())
                                            .unwrap_or_else(|| p.display().to_string())
                                    })
                                    .unwrap_or_else(|| "未选择".to_string());
                                ui.label(
                                    egui::RichText::new(name)
                                        .size(15.5)
                                        .color(if self.src_path.is_some() { INK } else { MUTED }),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.button("粘贴正文").clicked() {
                                            self.show_paste = true;
                                        }
                                        if ui.button("选择文件").clicked() {
                                            if let Some(p) = rfd::FileDialog::new()
                                                .add_filter("文档", &["docx", "txt", "md"])
                                                .pick_file()
                                            {
                                                self.open_path(p);
                                            }
                                        }
                                    },
                                );
                            });
                            ui.label(
                                egui::RichText::new("支持 docx / txt / md，可直接把文件拖进窗口；按住 Shift 拖入 docx 可读取其格式。")
                                    .size(12.0)
                                    .color(MUTED),
                            );
                        });
                        ui.add_space(10.0);

                        // 输出
                        card.show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("输出").color(MUTED).size(13.0));
                                ui.add_space(8.0);
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.output_name)
                                        .desired_width(220.0)
                                        .hint_text("结果.docx"),
                                );
                                ui.label(
                                    egui::RichText::new(
                                        self.output_dir
                                            .as_ref()
                                            .map(|p| p.display().to_string())
                                            .unwrap_or_else(|| "未选择保存位置".into()),
                                    )
                                    .size(12.5)
                                    .color(MUTED),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.button("选择文件夹").clicked() {
                                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                                self.output_dir = Some(dir);
                                            }
                                        }
                                    },
                                );
                            });
                        });

                        ui.add_space(14.0);
                        let w = ui.available_width();
                        let primary = egui::Button::new(
                            egui::RichText::new("开始排版并保存")
                                .size(18.0)
                                .color(egui::Color32::WHITE),
                        )
                        .fill(ACCENT)
                        .stroke(egui::Stroke::NONE)
                        .corner_radius(egui::CornerRadius::same(3))
                        .min_size(egui::vec2(w, 46.0));
                        if ui.add(primary).clicked() {
                            self.save_output();
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if ui.button("打印预览（Word / WPS）").clicked() {
                                self.log.clear();
                                if self.blocks.is_empty() {
                                    self.push_log("没有内容可预览：请先打开文档或抓取网页。");
                                } else {
                                    // 每次预览都按当前内容重新排版，避免预览到上一份稿子
                                    let dir = std::env::temp_dir().join("公文排版助手");
                                    let _ = std::fs::create_dir_all(&dir);
                                    if let Ok(rd) = std::fs::read_dir(&dir) {
                                        for e in rd.flatten() {
                                            let p = e.path();
                                            let name = p
                                                .file_name()
                                                .map(|n| n.to_string_lossy().to_string())
                                                .unwrap_or_default();
                                            if name.starts_with("预览_") && name.ends_with(".docx") {
                                                let old = e
                                                    .metadata()
                                                    .ok()
                                                    .and_then(|m| m.modified().ok())
                                                    .and_then(|t| t.elapsed().ok())
                                                    .map(|d| d.as_secs() > 3600)
                                                    .unwrap_or(false);
                                                if old {
                                                    let _ = std::fs::remove_file(&p);
                                                }
                                            }
                                        }
                                    }
                                    let ts = std::time::SystemTime::now()
                                        .duration_since(std::time::UNIX_EPOCH)
                                        .map(|d| d.as_millis())
                                        .unwrap_or(0);
                                    let out = dir.join(format!("预览_{ts}.docx"));
                                    match docx::write_docx(&self.blocks, &self.spec, &out) {
                                        Ok(()) => {
                                            self.last_out = Some(out.clone());
                                            self.push_log(format!(
                                                "已按当前内容重新排版：{}",
                                                out.display()
                                            ));
                                            crate::office::open_precise(&out, &mut self.log);
                                        }
                                        Err(e) => self.push_log(format!("生成预览稿失败：{e}")),
                                    }
                                }
                            }
                            if ui.button("对当前内容重新清洗").clicked() {
                                let mut blocks = self.blocks.clone();
                                normalize_blocks(&mut blocks, &self.spec);
                                self.blocks = blocks;
                                classify_blocks(&mut self.blocks);
                                self.rebuild();
                                self.push_log("已重新清洗标点与序号。");
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "{} 字 · 约 {} 页",
                                            char_count(&self.blocks),
                                            self.layout.page_count()
                                        ))
                                        .size(12.5)
                                        .color(MUTED),
                                    );
                                },
                            );
                        });

                        ui.add_space(16.0);
                        ui.label(egui::RichText::new("格式预设").size(13.0).color(MUTED));
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            let names: Vec<(String, String)> = self
                                .store
                                .presets
                                .iter()
                                .map(|p| (p.name.clone(), p.name.clone()))
                                .collect();
                            for (key, name) in names {
                                let sel = self.preset_sel == key;
                                let btn = egui::Button::new(
                                    egui::RichText::new(name.split('（').next().unwrap_or(&name))
                                        .size(15.0)
                                        .color(if sel { ACCENT } else { INK }),
                                )
                                .fill(if sel {
                                    egui::Color32::from_rgb(0xF7, 0xE3, 0xD2)
                                } else {
                                    egui::Color32::from_rgb(0xFF, 0xFC, 0xF5)
                                })
                                .stroke(egui::Stroke::new(1.0, if sel { ACCENT } else { LINE_C }))
                                .corner_radius(egui::CornerRadius::same(3))
                                .min_size(egui::vec2(132.0, 34.0));
                                if ui.add(btn).clicked() {
                                    if let Some(s) = self.store.find(&key) {
                                        self.spec = s.clone();
                                        self.preset_sel = key.clone();
                                        self.rename_buf = key;
                                        self.rebuild();
                                    }
                                }
                            }
                        });

                        ui.add_space(16.0);
                        card.show(ui, |ui| {
                            ui.label(
                                egui::RichText::new("网页重排版")
                                    .font(egui::FontId::new(
                                        16.0,
                                        egui::FontFamily::Name("Song".into()),
                                    ))
                                    .color(INK),
                            );
                            ui.label(
                                egui::RichText::new("输入政府 / 政策 / 法规网页地址，抽取正文后按当前预设排版，导出 docx。")
                                    .size(12.0)
                                    .color(MUTED),
                            );
                            ui.add_space(4.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.url_buf)
                                    .hint_text("https://www.gov.cn/…")
                                    .desired_width(f32::INFINITY),
                            );
                            ui.horizontal(|ui| {
                                if ui.button("抓取并排版").clicked() {
                                    self.start_fetch();
                                }
                                if ui.button("改用粘贴正文").clicked() {
                                    self.show_paste = true;
                                }
                                ui.label(
                                    egui::RichText::new("只排正文主体；表格保留，图片跳过。")
                                        .size(12.0)
                                        .color(MUTED),
                                );
                            });
                        });

                        ui.add_space(18.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("预览").size(13.0).color(MUTED));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.add(egui::Slider::new(&mut self.zoom, 0.4..=2.2).fixed_decimals(2));
                                    ui.label(egui::RichText::new("缩放").size(12.0).color(MUTED));
                                },
                            );
                        });
                        ui.add_space(4.0);
                        self.draw_pages(ui);
                    });
            });

        if self.show_paste {
            let mut open = true;
            egui::Window::new("粘贴正文")
                .open(&mut open)
                .default_size([640.0, 500.0])
                .show(ctx, |ui| {
                    ui.label("适用于网页抽取失败的情况：把正文粘进来，按当前预设排版。");
                    egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut self.paste_buf)
                            .desired_rows(18)
                            .desired_width(f32::INFINITY)
                            .hint_text("在此粘贴公文正文……"),
                        );
                    });
                    if ui.button("排版这段内容").clicked() {
                        self.apply_pasted_text();
                    }
                });
            if !open {
                self.show_paste = false;
            }
        }

        if self.show_about {
            let mut open = true;
            egui::Window::new("关于 / 许可")
                .open(&mut open)
                .default_size([560.0, 420.0])
                .show(ctx, |ui| {
                    ui.heading("公文排版助手（Rust 版）");
                    ui.label("一键整理公文格式：页边距、字体字号、行距、缩进、标题层级、标点与序号。");
                    ui.separator();
                    ui.label("原始项目：docformat-gui（GitHub: KaguraNanaga/docformat-gui）");
                    ui.label("原作者：KaguraNanaga　　许可证：PolyForm Noncommercial 1.0.0");
                    ui.label("本版本由 JohnCallen-ai 与 AI 协作完成 Rust 重写与功能优化创新。");
                    ui.separator();
                    ui.label("许可说明：本程序仅限个人与非商业用途使用，不得销售或收费分发。");
                    ui.label("数据处理：所有文档解析与排版均在本机完成，不上传任何内容。");
                    ui.label("结果建议人工复核后使用。");
                });
            if !open {
                self.show_about = false;
            }
        }
    }
}

fn paper_label(p: &PageSpec) -> String {
    format!("{:.0}×{:.0} mm", p.paper_w(), p.paper_h())
}

fn type_editor(ui: &mut egui::Ui, kind: ParaKind, fmt: &mut TypeFmt) {
    egui::Grid::new(format!("grid_{kind:?}"))
        .num_columns(2)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            ui.label("中文字体");
            ui.add(egui::TextEdit::singleline(&mut fmt.font_cn).desired_width(160.0));
            ui.end_row();
            ui.label("西文字体");
            ui.add(egui::TextEdit::singleline(&mut fmt.font_en).desired_width(160.0));
            ui.end_row();
            ui.label("字号（磅）");
            ui.add(egui::DragValue::new(&mut fmt.size).range(6.0..=72.0).speed(0.5));
            ui.end_row();
            ui.label("对齐");
            egui::ComboBox::from_id_salt(format!("align_{kind:?}"))
                .selected_text(fmt.align.label())
                .show_ui(ui, |ui| {
                    for a in Align::ALL {
                        if ui.selectable_label(fmt.align == a, a.label()).clicked() {
                            fmt.align = a;
                        }
                    }
                });
            ui.end_row();
            ui.label("首行缩进（字符）");
            ui.add(egui::DragValue::new(&mut fmt.indent_chars).range(0.0..=6.0).speed(0.1));
            ui.end_row();
            ui.label("加粗");
            ui.checkbox(&mut fmt.bold, "");
            ui.end_row();
            ui.label("行距");
            ui.horizontal(|ui| {
                let mut exact = fmt.line_spacing.is_some();
                if ui.checkbox(&mut exact, "固定值").changed() {
                    fmt.line_spacing = if exact { Some((fmt.size * 1.75).round()) } else { None };
                }
                let mut v = fmt.line_spacing.unwrap_or((fmt.size * 1.5).round());
                if ui.add_enabled(exact, egui::DragValue::new(&mut v).range(8.0..=80.0).speed(0.5)).changed() {
                    fmt.line_spacing = Some(v);
                }
                ui.label("磅");
            });
            ui.end_row();
        });
}

impl App {
    fn draw_pages(&self, ui: &mut egui::Ui) {
        let scale = 96.0 / 72.0 * self.zoom;
        let page_w = self.layout.page_w * scale;
        let page_h = self.layout.page_h * scale;
        ui.add_space(8.0);
        for (idx, page) in self.layout.pages.iter().enumerate() {
            let (rect, _resp) = ui.allocate_exact_size(
                egui::vec2(page_w + 40.0, page_h + 40.0),
                egui::Sense::hover(),
            );
            let paper = egui::Rect::from_min_size(
                egui::pos2(rect.min.x + 20.0, rect.min.y + 16.0),
                egui::vec2(page_w, page_h),
            );
            let painter = ui.painter_at(rect);
            painter.rect_filled(paper, 2.0, egui::Color32::WHITE);
            painter.rect_stroke(
                paper,
                2.0,
                egui::Stroke::new(1.0, egui::Color32::from_gray(200)),
                egui::StrokeKind::Outside,
            );
            // 版心参考线
            let content = egui::Rect::from_min_size(
                egui::pos2(
                    paper.min.x + self.layout.ml * scale,
                    paper.min.y + self.layout.mt * scale,
                ),
                egui::vec2(
                    self.layout.content_w * scale,
                    self.layout.content_h * scale,
                ),
            );
            painter.rect_stroke(
                content,
                0.0,
                egui::Stroke::new(1.0, egui::Color32::from_rgb(235, 232, 225)),
                egui::StrokeKind::Inside,
            );

            for item in &page.items {
                match item {
                    Placed::Para {
                        y,
                        lines,
                        line_h,
                        size,
                        family,
                        bold,
                        lead_family,
                    } => {
                        let font = egui::FontId::new(
                            (size * scale).max(4.0),
                            egui::FontFamily::Name(family.clone().into()),
                        );
                        for (i, line) in lines.iter().enumerate() {
                            let pos = egui::pos2(
                                content.min.x + line.x * scale,
                                content.min.y + (*y + i as f32 * *line_h) * scale + (*line_h - *size) * 0.5 * scale,
                            );
                            let color = if *bold {
                                egui::Color32::BLACK
                            } else {
                                egui::Color32::from_gray(30)
                            };
                            if line.lead > 0 {
                                // 合段式小标题：首行前 lead 字用小标题字体，其余仍用正文字体
                                let cs: Vec<char> = line.text.chars().collect();
                                let cut = line.lead.min(cs.len());
                                let head: String = cs[..cut].iter().collect();
                                let rest: String = cs[cut..].iter().collect();
                                let head_font = egui::FontId::new(
                                    (size * scale).max(4.0),
                                    egui::FontFamily::Name(lead_family.clone().into()),
                                );
                                painter.text(
                                    pos,
                                    egui::Align2::LEFT_TOP,
                                    &head,
                                    head_font,
                                    color,
                                );
                                if !rest.is_empty() {
                                    let dx = crate::text::text_w(&head, *size) * scale;
                                    painter.text(
                                        pos + egui::vec2(dx, 0.0),
                                        egui::Align2::LEFT_TOP,
                                        &rest,
                                        font.clone(),
                                        color,
                                    );
                                }
                            } else {
                                painter.text(
                                    pos,
                                    egui::Align2::LEFT_TOP,
                                    &line.text,
                                    font.clone(),
                                    color,
                                );
                            }
                        }
                    }
                    Placed::Table { y, height, data } => {
                        let start = egui::pos2(
                            content.min.x,
                            content.min.y + *y * scale,
                        );
                        let stroke = egui::Stroke::new(1.0, egui::Color32::from_gray(90));
                        let total_w = data.col_w * data.cols as f32;
                        let mut rows_y = Vec::with_capacity(data.row_heights.len() + 1);
                        let mut acc = 0.0;
                        for h in &data.row_heights {
                            rows_y.push(acc);
                            acc += h;
                        }
                        rows_y.push(acc);
                        for r in 0..rows_y.len() {
                            let yy = start.y + rows_y[r] * scale;
                            painter.line_segment(
                                [egui::pos2(start.x, yy), egui::pos2(start.x + total_w * scale, yy)],
                                stroke,
                            );
                        }
                        for c in 0..=data.cols {
                            let xx = start.x + data.col_w * c as f32 * scale;
                            painter.line_segment(
                                [egui::pos2(xx, start.y), egui::pos2(xx, start.y + acc * scale)],
                                stroke,
                            );
                        }
                        let font = egui::FontId::new(
                            (data.font_size * scale).max(4.0),
                            egui::FontFamily::Name(preview::family_for("仿宋").into()),
                        );
                        for (ri, row) in data.grid_lines.iter().enumerate() {
                            for (ci, cell) in row.iter().enumerate() {
                                if cell.is_empty() {
                                    continue;
                                }
                                let cx = start.x + (data.col_w * ci as f32 + data.col_w / 2.0) * scale;
                                let cy = start.y + rows_y[ri] * scale + 3.0 * scale;
                                for (li, line) in cell.split('\n').enumerate() {
                                    painter.text(
                                        egui::pos2(cx, cy + li as f32 * data.font_size * 1.35 * scale),
                                        egui::Align2::CENTER_TOP,
                                        line,
                                        font.clone(),
                                        egui::Color32::BLACK,
                                    );
                                }
                            }
                        }
                        let _ = height;
                    }
                }
            }

            // 页码
            if self.spec.page.num.enabled {
                let n = idx + 1;
                let text = self
                    .spec
                    .page
                    .num
                    .pattern
                    .replace("{n}", &n.to_string());
                let font = egui::FontId::new(
                    self.spec.page.num.size * scale,
                    egui::FontFamily::Name(preview::family_for(&self.spec.page.num.font).into()),
                );
                let y = paper.max.y - self.layout.mb * scale * 0.65;
                let (x, align) = match self.spec.page.num.align {
                    PageNumAlign::Center => (paper.center().x, egui::Align2::CENTER_TOP),
                    _ => (
                        paper.max.x - self.layout.mr * scale,
                        egui::Align2::RIGHT_TOP,
                    ),
                };
                painter.text(egui::pos2(x, y), align, text, font, egui::Color32::from_gray(40));
            }
            ui.add_space(10.0);
        }
        let _ = PT_PER_MM;
    }
}
