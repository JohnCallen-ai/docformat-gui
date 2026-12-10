//! 公文排版助手（Rust 版）核心库。
//! 只包含与界面无关的文档模型、排版引擎与 DOCX 读写，便于在云主机上做无界面验证。

pub mod classify;
pub mod docx;
pub mod model;
pub mod preview;
pub mod sample;
pub mod spec;
pub mod text;

#[cfg(feature = "desktop")]
pub mod app;
#[cfg(feature = "desktop")]
pub mod office;
#[cfg(feature = "desktop")]
pub mod ui_fonts;
#[cfg(feature = "net")]
pub mod web;

#[cfg(all(feature = "desktop", feature = "gui"))]
pub use ui_fonts::install_fonts;

/// 把文本或 docx 统一排版后输出。
pub fn convert_file(
    input: &std::path::Path,
    output: &std::path::Path,
    spec: &spec::FormatSpec,
    merge_lines: bool,
) -> Result<(usize, usize), String> {
    let mut blocks = load_blocks(input, merge_lines)?;
    classify::classify_blocks(&mut blocks);
    normalize_blocks(&mut blocks, spec);
    classify::classify_blocks(&mut blocks);
    docx::write_docx(&blocks, spec, output)?;
    let pages = preview::layout(&blocks, spec).page_count();
    let chars: usize = blocks
        .iter()
        .map(|b| match b {
            model::Block::Para(p) => p.text.chars().count(),
            model::Block::Table(t) => t.rows.iter().flatten().map(|c| c.chars().count()).sum(),
        })
        .sum();
    Ok((chars, pages))
}

pub fn load_blocks(
    input: &std::path::Path,
    merge_lines: bool,
) -> Result<Vec<model::Block>, String> {
    let ext = input
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "docx" => {
            let out = docx::read_docx(input)?;
            Ok(out.blocks)
        }
        "txt" | "md" | "text" => {
            let bytes = std::fs::read(input).map_err(|e| format!("读取文本失败：{e}"))?;
            let text = decode_text(&bytes);
            Ok(classify::blocks_from_text(&text, merge_lines, true))
        }
        _ => Err(format!(
            "不支持的文件类型 .{ext}（仅 docx / txt / md；doc、wps 请先另存为 docx）"
        )),
    }
}

pub fn normalize_blocks(blocks: &mut Vec<model::Block>, spec: &spec::FormatSpec) {
    split_title_note_block(blocks);
    for b in blocks {
        if let model::Block::Para(p) = b {
            if spec.normalize_punct {
                p.text = text::normalize_punct(&p.text);
            }
            if spec.normalize_numbering {
                p.text = text::normalize_numbering(&p.text);
            }
            p.text = text::fix_article_prefix(&p.text);
            p.text = text::fix_chapter_heading(&p.text);
        }
    }
}

/// 首段的法规括注拆成独立的“标题括注”段落，便于单独排版。
pub fn split_title_note_block(blocks: &mut Vec<model::Block>) {
    use model::{Block, ParaKind};
    let pos = blocks
        .iter()
        .position(|b| matches!(b, Block::Para(p) if !p.text.trim().is_empty()));
    let Some(i) = pos else { return };
    let (head, note) = match &blocks[i] {
        Block::Para(p) => match text::split_title_note(&p.text) {
            Some(v) => v,
            None => return,
        },
        _ => return,
    };
    if let Block::Para(p) = &mut blocks[i] {
        let mut note_para = p.clone();
        note_para.kind = ParaKind::TitleNote;
        note_para.was_centered = true;
        p.text = head;
        note_para.text = note;
        blocks.insert(i + 1, Block::Para(note_para));
    }
}

pub fn decode_text(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => {
            #[cfg(feature = "net")]
            {
                let (cow, _, _) = encoding_rs::GB18030.decode(bytes);
                cow.into_owned()
            }
            #[cfg(not(feature = "net"))]
            {
                String::from_utf8_lossy(bytes).into_owned()
            }
        }
    }
}
