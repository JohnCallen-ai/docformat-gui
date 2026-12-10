//! 文档内容模型。

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ParaKind {
    Title,
    Recipient,
    H1,
    H2,
    H3,
    H4,
    Chapter,
    Body,
    Signature,
    Date,
    Attachment,
    Closing,
    SourceNote,
    DocNumber,
    AttachmentTitle,
    TitleNote,
}

impl Default for ParaKind {
    fn default() -> Self {
        ParaKind::Body
    }
}

impl ParaKind {
    pub fn label(self) -> &'static str {
        match self {
            ParaKind::Title => "标题",
            ParaKind::Recipient => "主送机关",
            ParaKind::H1 => "一级标题",
            ParaKind::H2 => "二级标题",
            ParaKind::H3 => "三级标题",
            ParaKind::H4 => "四级标题",
            ParaKind::Chapter => "章标题",
            ParaKind::Body => "正文",
            ParaKind::Signature => "落款",
            ParaKind::Date => "成文日期",
            ParaKind::Attachment => "附件说明",
            ParaKind::Closing => "结束语",
            ParaKind::SourceNote => "来源/注释",
            ParaKind::DocNumber => "发文字号",
            ParaKind::AttachmentTitle => "附件标题",
            ParaKind::TitleNote => "标题括注",
        }
    }
    pub const EDITABLE: [ParaKind; 16] = [
        ParaKind::Title,
        ParaKind::Recipient,
        ParaKind::H1,
        ParaKind::H2,
        ParaKind::H3,
        ParaKind::H4,
        ParaKind::Chapter,
        ParaKind::Body,
        ParaKind::Signature,
        ParaKind::Date,
        ParaKind::Attachment,
        ParaKind::Closing,
        ParaKind::SourceNote,
        ParaKind::DocNumber,
        ParaKind::AttachmentTitle,
        ParaKind::TitleNote,
    ];
}

#[derive(Clone, Debug)]
pub struct Para {
    pub kind: ParaKind,
    pub text: String,
    /// 导入时是否来自居中的原段落（辅助判断标题）
    pub was_centered: bool,
    /// 合段式小标题：段首标题句的字符数（0 表示整段同一格式）。
    /// 例如“（一）加强领导，压实责任。各单位要……”时，前 12 字按二级标题字体排。
    pub lead_chars: usize,
    /// 合段式小标题所属层级：1=一级（黑体）、2=二级（楷体）、3=三级、4=四级
    pub lead_level: u8,
}

#[derive(Clone, Debug, Default)]
pub struct Table {
    pub rows: Vec<Vec<String>>,
}

impl Table {
    pub fn cols(&self) -> usize {
        self.rows.iter().map(|r| r.len()).max().unwrap_or(0)
    }
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty() || self.cols() == 0
    }
}

#[derive(Clone, Debug)]
pub enum Block {
    Para(Para),
    Table(Table),
}

pub struct DocModel {
    pub blocks: Vec<Block>,
}

impl DocModel {
    pub fn new() -> Self {
        Self { blocks: Vec::new() }
    }
    pub fn paragraphs(&self) -> impl Iterator<Item = &Para> {
        self.blocks.iter().filter_map(|b| match b {
            Block::Para(p) => Some(p),
            _ => None,
        })
    }
    pub fn para_count(&self) -> usize {
        self.blocks.iter().filter(|b| matches!(b, Block::Para(_))).count()
    }
    pub fn table_count(&self) -> usize {
        self.blocks.iter().filter(|b| matches!(b, Block::Table(_))).count()
    }
    pub fn char_count(&self) -> usize {
        self.paragraphs().map(|p| p.text.chars().count()).sum()
    }
}
