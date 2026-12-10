//! 排版参数模型与格式预设库。

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Align {
    Left,
    Center,
    Right,
    Justify,
}

impl Align {
    pub fn jc(self) -> &'static str {
        match self {
            Align::Left => "left",
            Align::Center => "center",
            Align::Right => "right",
            Align::Justify => "both",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Align::Left => "左对齐",
            Align::Center => "居中",
            Align::Right => "右对齐",
            Align::Justify => "两端对齐",
        }
    }
    pub const ALL: [Align; 4] = [Align::Left, Align::Center, Align::Right, Align::Justify];
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TypeFmt {
    pub font_cn: String,
    pub font_en: String,
    /// 字号（磅，1 磅 = 1/72 英寸）
    pub size: f32,
    pub bold: bool,
    pub align: Align,
    /// 首行缩进（字符数）
    pub indent_chars: f32,
    /// 右缩进（字符数），用于落款、日期右空
    #[serde(default)]
    pub right_indent_chars: f32,
    /// 固定行距（磅）；None 表示单倍行距
    pub line_spacing: Option<f32>,
}

impl TypeFmt {
    pub fn new(font: &str, size: f32, align: Align, indent: f32) -> Self {
        Self {
            font_cn: font.to_string(),
            font_en: "Times New Roman".to_string(),
            size,
            bold: false,
            align,
            indent_chars: indent,
            right_indent_chars: 0.0,
            line_spacing: None,
        }
    }
    /// 单行实际高度（磅）
    pub fn line_h(&self) -> f32 {
        self.line_spacing.unwrap_or(self.size * 1.5)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PageNumAlign {
    Center,
    Right,
    Outside,
}

impl PageNumAlign {
    pub fn label(self) -> &'static str {
        match self {
            PageNumAlign::Center => "居中",
            PageNumAlign::Right => "居右",
            PageNumAlign::Outside => "外侧（奇右偶左）",
        }
    }
    pub const ALL: [PageNumAlign; 3] = [
        PageNumAlign::Center,
        PageNumAlign::Right,
        PageNumAlign::Outside,
    ];
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PageNumCfg {
    pub enabled: bool,
    pub align: PageNumAlign,
    pub font: String,
    pub size: f32,
    /// 自定义前后修饰，{n} 代表页码数字
    pub pattern: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PageSpec {
    pub width_mm: f32,
    pub height_mm: f32,
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
    pub landscape: bool,
    pub num: PageNumCfg,
}

impl PageSpec {
    pub fn paper_w(&self) -> f32 {
        if self.landscape {
            self.height_mm
        } else {
            self.width_mm
        }
    }
    pub fn paper_h(&self) -> f32 {
        if self.landscape {
            self.width_mm
        } else {
            self.height_mm
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TableFmt {
    pub font_cn: String,
    pub size: f32,
    pub header_bold: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FormatSpec {
    pub name: String,
    pub page: PageSpec,
    pub title: TypeFmt,
    pub recipient: TypeFmt,
    pub h1: TypeFmt,
    pub h2: TypeFmt,
    pub h3: TypeFmt,
    pub h4: TypeFmt,
    pub chapter: TypeFmt,
    pub body: TypeFmt,
    pub signature: TypeFmt,
    pub date: TypeFmt,
    pub attachment: TypeFmt,
    pub closing: TypeFmt,
    pub source_note: TypeFmt,
    pub doc_number: TypeFmt,
    pub attachment_title: TypeFmt,
    #[serde(default = "default_title_note")]
    pub title_note: TypeFmt,
    pub table: TableFmt,
    #[serde(default)]
    pub attachment_new_page: bool,
    pub merge_lines: bool,
    pub normalize_punct: bool,
    pub normalize_numbering: bool,
}

impl Default for FormatSpec {
    fn default() -> Self {
        official()
    }
}

fn default_title_note() -> TypeFmt {
    let mut f = TypeFmt::new("仿宋_GB2312", 16.0, Align::Center, 0.0);
    f.line_spacing = Some(28.0);
    f
}

fn body_common() -> TypeFmt {
    TypeFmt {
        font_cn: "仿宋_GB2312".to_string(),
        font_en: "Times New Roman".to_string(),
        size: 16.0,
        bold: false,
        align: Align::Justify,
        indent_chars: 2.0,
        right_indent_chars: 0.0,
        line_spacing: Some(28.0),
    }
}

pub fn official() -> FormatSpec {
    let num = PageNumCfg {
        enabled: true,
        align: PageNumAlign::Outside,
        font: "宋体".to_string(),
        size: 14.0,
        pattern: "— {n} —".to_string(),
    };
    let mut h1 = body_common();
    h1.font_cn = "黑体".to_string();
    h1.indent_chars = 2.0;
    h1.align = Align::Left;
    let mut h2 = body_common();
    h2.font_cn = "楷体_GB2312".to_string();
    h2.align = Align::Left;
    let mut h3 = body_common();
    h3.align = Align::Left;
    let mut h4 = body_common();
    h4.align = Align::Left;
    let mut chapter = body_common();
    chapter.font_cn = "黑体".to_string();
    chapter.align = Align::Center;
    chapter.indent_chars = 0.0;
    let mut title = TypeFmt::new("方正小标宋简体", 22.0, Align::Center, 0.0);
    title.bold = false;
    title.line_spacing = Some(34.0);
    let mut recipient = body_common();
    recipient.align = Align::Left;
    recipient.indent_chars = 0.0;
    let mut signature = body_common();
    signature.align = Align::Right;
    signature.indent_chars = 0.0;
    signature.right_indent_chars = 4.0;
    signature.bold = false;
    let mut date = body_common();
    date.align = Align::Right;
    date.indent_chars = 0.0;
    date.right_indent_chars = 2.0;
    let mut attachment = body_common();
    attachment.align = Align::Left;
    attachment.indent_chars = 2.0;
    let mut closing = body_common();
    closing.align = Align::Left;
    closing.indent_chars = 2.0;
    let mut source_note = body_common();
    source_note.align = Align::Left;
    source_note.indent_chars = 0.0;
    source_note.size = 14.0;
    source_note.line_spacing = Some(24.0);

    // 发文字号：三号仿宋，居中，位于发文机关标志下
    let mut doc_number = body_common();
    doc_number.align = Align::Center;
    doc_number.indent_chars = 0.0;
    // 附件标题：二号小标宋，居中
    let mut attachment_title = TypeFmt::new("方正小标宋简体", 22.0, Align::Center, 0.0);
    attachment_title.line_spacing = Some(34.0);

    FormatSpec {
        name: "公文格式（GB/T 9704—2012）".to_string(),
        page: PageSpec {
            width_mm: 210.0,
            height_mm: 297.0,
            top: 3.7,
            bottom: 3.5,
            left: 2.8,
            right: 2.6,
            landscape: false,
            num,
        },
        title,
        recipient,
        h1,
        h2,
        h3,
        h4,
        chapter,
        body: body_common(),
        signature,
        date,
        attachment,
        closing,
        source_note,
        doc_number,
        attachment_title,
        title_note: default_title_note(),
        attachment_new_page: true,
        table: TableFmt {
            font_cn: "仿宋_GB2312".to_string(),
            size: 12.0,
            header_bold: true,
        },
        merge_lines: false,
        normalize_punct: true,
        normalize_numbering: true,
    }
}

pub fn generic() -> FormatSpec {
    let mut s = official();
    s.name = "通用文档（宋体小四·1.5倍）".to_string();
    for f in [
        &mut s.title,
        &mut s.recipient,
        &mut s.h1,
        &mut s.h2,
        &mut s.h3,
        &mut s.h4,
        &mut s.chapter,
        &mut s.body,
        &mut s.signature,
        &mut s.date,
        &mut s.attachment,
        &mut s.closing,
        &mut s.source_note,
        &mut s.doc_number,
        &mut s.attachment_title,
    ] {
        f.font_cn = "宋体".to_string();
        f.size = 12.0;
        f.line_spacing = None;
        f.indent_chars = 2.0;
        f.bold = false;
        f.align = Align::Justify;
    }
    s.title.size = 18.0;
    s.title.align = Align::Center;
    s.title.indent_chars = 0.0;
    s.title.line_spacing = None;
    s.h1.font_cn = "黑体".to_string();
    s.h1.size = 14.0;
    s.chapter.font_cn = "黑体".to_string();
    s.chapter.size = 14.0;
    s.chapter.align = Align::Center;
    s.chapter.indent_chars = 0.0;
    s.doc_number.align = Align::Center;
    s.doc_number.indent_chars = 0.0;
    s.attachment_title.size = 18.0;
    s.attachment_title.align = Align::Center;
    s.attachment_title.indent_chars = 0.0;
    s.signature.align = Align::Right;
    s.signature.indent_chars = 0.0;
    s.date.align = Align::Right;
    s.date.indent_chars = 0.0;
    s.table.size = 10.5;
    s.merge_lines = false;
    s
}

/// 学术论文格式（对应原版 academic 预设）
pub fn academic() -> FormatSpec {
    let mut s = official();
    s.name = "学术论文格式".to_string();
    s.page.top = 2.5;
    s.page.bottom = 2.5;
    s.page.left = 2.5;
    s.page.right = 2.5;
    s.page.num.enabled = false;

    let mut t = TypeFmt::new("黑体", 18.0, Align::Center, 0.0);
    t.bold = true;
    s.title = t;
    s.recipient = TypeFmt::new("宋体", 12.0, Align::Left, 0.0);

    let mut h1 = TypeFmt::new("黑体", 15.0, Align::Left, 0.0);
    h1.bold = true;
    s.h1 = h1;
    let mut h2 = TypeFmt::new("黑体", 14.0, Align::Left, 0.0);
    h2.bold = true;
    s.h2 = h2;
    s.h3 = TypeFmt::new("黑体", 12.0, Align::Left, 0.0);
    s.h4 = TypeFmt::new("宋体", 12.0, Align::Left, 0.0);
    s.chapter = TypeFmt::new("黑体", 14.0, Align::Center, 0.0);

    let mut body = TypeFmt::new("宋体", 12.0, Align::Justify, 2.0);
    body.line_spacing = None;
    s.body = body;
    s.signature = TypeFmt::new("宋体", 12.0, Align::Right, 0.0);
    s.date = TypeFmt::new("宋体", 12.0, Align::Right, 0.0);
    s.attachment = TypeFmt::new("宋体", 12.0, Align::Left, 0.0);
    let mut closing = TypeFmt::new("宋体", 12.0, Align::Left, 2.0);
    closing.line_spacing = None;
    s.closing = closing;
    s.doc_number = TypeFmt::new("宋体", 12.0, Align::Center, 0.0);
    s.attachment_title = TypeFmt::new("黑体", 14.0, Align::Center, 0.0);
    s.attachment_new_page = false;
    s.table.font_cn = "宋体".to_string();
    s.table.size = 10.5;
    s.merge_lines = false;
    s
}

/// 法律文书 / 法规格式（对应原版 legal 预设）
pub fn legal() -> FormatSpec {
    let mut s = official();
    s.name = "法律文书格式".to_string();
    s.page.top = 3.0;
    s.page.bottom = 2.5;
    s.page.left = 3.0;
    s.page.right = 2.5;

    let mut t = TypeFmt::new("宋体", 22.0, Align::Center, 0.0);
    t.bold = true;
    s.title = t;
    s.recipient = TypeFmt::new("宋体", 14.0, Align::Left, 0.0);
    s.h1 = TypeFmt::new("黑体", 14.0, Align::Left, 0.0);
    s.h2 = TypeFmt::new("黑体", 14.0, Align::Left, 0.0);
    s.h3 = TypeFmt::new("宋体", 14.0, Align::Left, 0.0);
    s.h4 = TypeFmt::new("宋体", 14.0, Align::Left, 0.0);
    s.chapter = TypeFmt::new("黑体", 14.0, Align::Center, 0.0);

    let mut body = TypeFmt::new("宋体", 14.0, Align::Justify, 2.0);
    body.line_spacing = None;
    s.body = body;
    s.signature = TypeFmt::new("宋体", 14.0, Align::Right, 0.0);
    s.date = TypeFmt::new("宋体", 14.0, Align::Right, 0.0);
    s.attachment = TypeFmt::new("宋体", 14.0, Align::Left, 0.0);
    let mut closing = TypeFmt::new("宋体", 14.0, Align::Left, 2.0);
    closing.line_spacing = None;
    s.closing = closing;
    s.doc_number = TypeFmt::new("宋体", 14.0, Align::Center, 0.0);
    s.attachment_title = TypeFmt::new("宋体", 18.0, Align::Center, 0.0);
    s.attachment_new_page = true;
    s.table.font_cn = "宋体".to_string();
    s.table.size = 10.5;
    s.merge_lines = false;
    s
}

impl FormatSpec {
    pub fn type_fmt(&self, kind: crate::model::ParaKind) -> &TypeFmt {
        use crate::model::ParaKind as K;
        match kind {
            K::Title => &self.title,
            K::Recipient => &self.recipient,
            K::H1 => &self.h1,
            K::H2 => &self.h2,
            K::H3 => &self.h3,
            K::H4 => &self.h4,
            K::Chapter => &self.chapter,
            K::Body => &self.body,
            K::Signature => &self.signature,
            K::Date => &self.date,
            K::Attachment => &self.attachment,
            K::Closing => &self.closing,
            K::SourceNote => &self.source_note,
            K::DocNumber => &self.doc_number,
            K::AttachmentTitle => &self.attachment_title,
            K::TitleNote => &self.title_note,
        }
    }

    pub fn type_fmt_mut(&mut self, kind: crate::model::ParaKind) -> &mut TypeFmt {
        use crate::model::ParaKind as K;
        match kind {
            K::Title => &mut self.title,
            K::Recipient => &mut self.recipient,
            K::H1 => &mut self.h1,
            K::H2 => &mut self.h2,
            K::H3 => &mut self.h3,
            K::H4 => &mut self.h4,
            K::Chapter => &mut self.chapter,
            K::Body => &mut self.body,
            K::Signature => &mut self.signature,
            K::Date => &mut self.date,
            K::Attachment => &mut self.attachment,
            K::Closing => &mut self.closing,
            K::SourceNote => &mut self.source_note,
            K::DocNumber => &mut self.doc_number,
            K::AttachmentTitle => &mut self.attachment_title,
            K::TitleNote => &mut self.title_note,
        }
    }
}

// ---------------------------------------------------------------------------
// 预设库
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PresetStore {
    pub presets: Vec<FormatSpec>,
    #[serde(default)]
    pub last_name: String,
}

pub fn config_dir() -> PathBuf {
    let base = std::env::var("APPDATA")
        .ok()
        .map(PathBuf::from)
        .or_else(|| std::env::var("XDG_CONFIG_HOME").ok().map(PathBuf::from))
        .or_else(|| std::env::var("HOME").ok().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("公文排版助手")
}

impl PresetStore {
    pub fn load() -> Self {
        let path = config_dir().join("formats.json");
        let mut store: PresetStore = match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
            Err(_) => PresetStore::default(),
        };
        if store.presets.is_empty() {
            store.presets = vec![official(), generic(), academic(), legal()];
        } else {
            // 老配置里缺少新版内置预设时补齐
            for builtin in [official(), generic(), academic(), legal()] {
                if !store.presets.iter().any(|p| p.name == builtin.name) {
                    store.presets.push(builtin);
                }
            }
        }
        store
    }

    pub fn save(&self) -> Result<(), String> {
        let dir = config_dir();
        std::fs::create_dir_all(&dir).map_err(|e| format!("创建配置目录失败：{e}"))?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("formats.json"), text).map_err(|e| format!("写入配置失败：{e}"))
    }

    pub fn find(&self, name: &str) -> Option<&FormatSpec> {
        self.presets.iter().find(|p| p.name == name)
    }

    pub fn upsert(&mut self, spec: FormatSpec) {
        if let Some(slot) = self.presets.iter_mut().find(|p| p.name == spec.name) {
            *slot = spec;
        } else {
            self.presets.push(spec);
        }
    }

    pub fn rename(&mut self, old: &str, new: &str) -> bool {
        let new = new.trim();
        if new.is_empty() {
            return false;
        }
        if self.presets.iter().any(|p| p.name == new) {
            return false;
        }
        if let Some(item) = self.presets.iter_mut().find(|p| p.name == old) {
            item.name = new.to_string();
            true
        } else {
            false
        }
    }
}
