//! DOCX 读写：直接操作 OOXML，不依赖 Word / WPS。

use crate::model::{Block, Para, ParaKind, Table};
use crate::spec::{Align, FormatSpec, PageNumAlign, PageNumCfg, PageSpec};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

// -------------------------------------------------------------------------------
// 读取
// ---------------------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct ParaSample {
    pub kind: ParaKind,
    pub font_cn: Option<String>,
    pub size: Option<f32>,
    pub bold: bool,
    pub align: Option<Align>,
    pub indent_chars: Option<f32>,
    pub line_spacing: Option<f32>,
}

pub struct ReadOut {
    pub blocks: Vec<Block>,
    pub samples: Vec<ParaSample>,
    pub page: Option<PageSpec>,
}

fn local(q: &[u8]) -> &[u8] {
    match q.iter().position(|&b| b == b':') {
        Some(i) => &q[i + 1..],
        None => q,
    }
}

fn attr_val(e: &BytesStart, key: &str) -> Option<String> {
    for a in e.attributes().with_checks(false).flatten() {
        if local(a.key.as_ref()) == key.as_bytes() {
            return a.unescape_value().ok().map(|v| v.into_owned());
        }
    }
    None
}

fn twips_to_cm(v: f32) -> f32 {
    v / 566.929
}

pub fn read_docx(path: &Path) -> Result<ReadOut, String> {
    let file = File::open(path).map_err(|e| format!("打开文件失败：{e}"))?;
    let mut zip = ZipArchive::new(file).map_err(|e| format!("不是有效的 docx 文件：{e}"))?;
    let mut xml = String::new();
    {
        let mut entry = zip
            .by_name("word/document.xml")
            .map_err(|_| "docx 内缺少 word/document.xml".to_string())?;
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        xml = String::from_utf8_lossy(&bytes).into_owned();
    }
    parse_document(&xml)
}

fn parse_document(xml: &str) -> Result<ReadOut, String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut blocks: Vec<Block> = Vec::new();
    let mut samples: Vec<ParaSample> = Vec::new();

    let mut in_p = false;
    let mut in_t = false;
    let mut in_ppr = false;
    let mut in_rpr = false;
    let mut in_sect = false;
    let mut in_cell = false;

    let mut tbl_depth = 0usize;
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell_text = String::new();

    let mut para_text = String::new();
    let mut p_align: Option<Align> = None;
    let mut p_indent_chars: Option<f32> = None;
    let mut p_line_pt: Option<f32> = None;
    let mut p_center = false;

    let mut run_font: Option<String> = None;
    let mut run_size: Option<f32> = None;
    let mut run_bold = false;
    let mut first_font: Option<String> = None;
    let mut first_size: Option<f32> = None;
    let mut first_bold = false;

    let mut page_tw: Option<f32> = None;
    let mut page_th: Option<f32> = None;
    let mut m_top = 0.0f32;
    let mut m_bottom = 0.0f32;
    let mut m_left = 0.0f32;
    let mut m_right = 0.0f32;
    let mut has_margin = false;

    loop {
        let ev = reader.read_event().map_err(|e| format!("解析 XML 失败：{e}"))?;
        match ev {
            Event::Start(ref e) => {
                let name = local(e.name().as_ref()).to_vec();
                match name.as_slice() {
                    b"p" => {
                        in_p = true;
                        para_text.clear();
                        p_align = None;
                        p_indent_chars = None;
                        p_line_pt = None;
                        p_center = false;
                        first_font = None;
                        first_size = None;
                        first_bold = false;
                    }
                    b"pPr" => in_ppr = true,
                    b"rPr" => in_rpr = true,
                    b"r" => {
                        run_font = None;
                        run_size = None;
                        run_bold = false;
                    }
                    b"jc" if in_ppr => {
                        p_align = match attr_val(e, "val").as_deref() {
                            Some("center") => Some(Align::Center),
                            Some("right") | Some("end") => Some(Align::Right),
                            Some("both") | Some("justify") => Some(Align::Justify),
                            Some("left") | Some("start") => Some(Align::Left),
                            _ => p_align,
                        };
                        if p_align == Some(Align::Center) {
                            p_center = true;
                        }
                    }
                    b"ind" if in_ppr => {
                        if let Some(v) = attr_val(e, "firstLineChars") {
                            if let Ok(n) = v.parse::<f32>() {
                                p_indent_chars = Some(n / 100.0);
                            }
                        } else if let Some(v) = attr_val(e, "firstLine") {
                            if let Ok(n) = v.parse::<f32>() {
                                let base = first_size.unwrap_or(16.0) * 20.0;
                                if base > 0.0 {
                                    p_indent_chars = Some((n / base).round().max(0.0));
                                }
                            }
                        }
                    }
                    b"spacing" if in_ppr => {
                        if let Some(v) = attr_val(e, "line") {
                            if let Ok(n) = v.parse::<f32>() {
                                let rule = attr_val(e, "lineRule").unwrap_or_default();
                                if rule == "exact" || rule == "atLeast" {
                                    p_line_pt = Some(n / 20.0);
                                } else {
                                    p_line_pt = Some(n / 240.0);
                                }
                            }
                        }
                    }
                    b"rFonts" => {
                        if let Some(v) = attr_val(e, "eastAsia") {
                            if !v.is_empty() {
                                run_font = Some(v);
                            }
                        }
                    }
                    b"sz" => {
                        if let Some(v) = attr_val(e, "val") {
                            if let Ok(n) = v.parse::<f32>() {
                                run_size = Some(n / 2.0);
                            }
                        }
                    }
                    b"b" => {
                        let on = attr_val(e, "val").map(|v| v != "0" && v != "false").unwrap_or(true);
                        run_bold = on;
                    }
                    b"tbl" => {
                        tbl_depth += 1;
                        if tbl_depth == 1 {
                            rows.clear();
                            in_table_reset(&mut row, &mut cell_text);
                        }
                    }
                    b"tr" if tbl_depth == 1 => row.clear(),
                    b"tc" if tbl_depth == 1 => {
                        in_cell = true;
                        cell_text.clear();
                    }
                    b"sectPr" => in_sect = true,
                    b"pgMar" if in_sect => {
                        m_top = attr_val(e, "top").and_then(|v| v.parse().ok()).unwrap_or(0.0);
                        m_bottom = attr_val(e, "bottom").and_then(|v| v.parse().ok()).unwrap_or(0.0);
                        m_left = attr_val(e, "left").and_then(|v| v.parse().ok()).unwrap_or(0.0);
                        m_right = attr_val(e, "right").and_then(|v| v.parse().ok()).unwrap_or(0.0);
                        has_margin = true;
                    }
                    b"pgSz" if in_sect => {
                        page_tw = attr_val(e, "w").and_then(|v| v.parse().ok());
                        page_th = attr_val(e, "h").and_then(|v| v.parse().ok());
                    }
                    _ => {}
                }
                if name == b"t" {
                    in_t = true;
                }
            }
            Event::End(ref e) => {
                let name = local(e.name().as_ref()).to_vec();
                match name.as_slice() {
                    b"pPr" => in_ppr = false,
                    b"rPr" => in_rpr = false,
                    b"r" => {
                        if first_font.is_none() && run_font.is_some() {
                            first_font = run_font.clone();
                        }
                        if first_size.is_none() && run_size.is_some() {
                            first_size = run_size;
                        }
                        if run_bold {
                            first_bold = true;
                        }
                    }
                    b"p" => {
                        in_p = false;
                        let text = para_text.trim().to_string();
                        if !text.is_empty() {
                            if in_cell && tbl_depth == 1 {
                                if !cell_text.is_empty() {
                                    cell_text.push('\n');
                                }
                                cell_text.push_str(&text);
                            } else if tbl_depth == 0 {
                                samples.push(ParaSample {
                                    kind: ParaKind::Body,
                                    font_cn: first_font.clone(),
                                    size: first_size,
                                    bold: first_bold,
                                    align: p_align,
                                    indent_chars: p_indent_chars,
                                    line_spacing: p_line_pt,
                                });
                                blocks.push(Block::Para(Para {
                                    kind: ParaKind::Body,
                                    text,
                                    was_centered: p_center,
                                    lead_chars: 0,
                                    lead_level: 2,
                                }));
                            }
                        }
                    }
                    b"tc" if tbl_depth == 1 => {
                        row.push(cell_text.trim().to_string());
                        in_cell = false;
                    }
                    b"tr" if tbl_depth == 1 => {
                        if !row.is_empty() {
                            rows.push(std::mem::take(&mut row));
                        }
                    }
                    b"tbl" => {
                        tbl_depth = tbl_depth.saturating_sub(1);
                        if tbl_depth == 0 {
                            let t = Table {
                                rows: std::mem::take(&mut rows),
                            };
                            if !t.is_empty() {
                                blocks.push(Block::Table(t));
                            }
                        }
                    }
                    b"sectPr" => in_sect = false,
                    _ => {}
                }
                if name == b"t" {
                    in_t = false;
                }
            }
            Event::Text(ref t) => {
                if in_t {
                    if let Ok(s) = t.unescape() {
                        para_text.push_str(&s);
                    }
                }
            }
            Event::Empty(ref e) => {
                let name = local(e.name().as_ref()).to_vec();
                if name == b"b" {
                    run_bold = attr_val(e, "val").map(|v| v != "0" && v != "false").unwrap_or(true);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }

    let page = if has_margin {
        let (w, h) = match (page_tw, page_th) {
            (Some(w), Some(h)) => (twips_to_cm(w) * 10.0, twips_to_cm(h) * 10.0),
            _ => (210.0, 297.0),
        };
        Some(PageSpec {
            width_mm: w.round(),
            height_mm: h.round(),
            top: (twips_to_cm(m_top) * 10.0 * 10.0).round() / 10.0,
            bottom: (twips_to_cm(m_bottom) * 10.0 * 10.0).round() / 10.0,
            left: (twips_to_cm(m_left) * 10.0 * 10.0).round() / 10.0,
            right: (twips_to_cm(m_right) * 10.0 * 10.0).round() / 10.0,
            landscape: w > h,
            num: PageNumCfg {
                enabled: true,
                align: PageNumAlign::Outside,
                font: "宋体".to_string(),
                size: 14.0,
                pattern: "— {n} —".to_string(),
            },
        })
    } else {
        None
    };

    Ok(ReadOut {
        blocks,
        samples,
        page,
    })
}

fn in_table_reset(row: &mut Vec<String>, cell: &mut String) {
    row.clear();
    cell.clear();
}

// -------------------------------------------------------------------------------
// 写入
// ---------------------------------------------------------------------------------------
pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' => {}
            _ => out.push(c),
        }
    }
    out
}

fn twips_cm(cm: f32) -> i64 {
    (cm * 566.929).round() as i64
}

fn run_props(font_cn: &str, font_en: &str, size: f32, bold: bool) -> String {
    format!(
        "<w:rPr><w:rFonts w:ascii=\"{en}\" w:hAnsi=\"{en}\" w:eastAsia=\"{cn}\" w:cs=\"{en}\"/>{bold}<w:sz w:val=\"{sz}\"/><w:szCs w:val=\"{sz}\"/></w:rPr>",
        en = esc(font_en),
        cn = esc(font_cn),
        bold = if bold { "<w:b/><w:bCs/>" } else { "" },
        sz = (size * 2.0).round() as i32
    )
}

fn para_xml(text: &str, fmt: &crate::spec::TypeFmt, page_break: bool) -> String {
    para_xml_at(text, fmt, page_break, 0.0)
}

/// 单个 <w:ind>，把左缩进/首行缩进/右缩进合到一个元素里（Word 对重复 w:ind 只认最后一个）。
fn ind_xml(fmt: &crate::spec::TypeFmt, left_chars: f32) -> String {
    let mut s = String::from("<w:ind");
    let first_chars = if left_chars > 0.0 { 0.0 } else { fmt.indent_chars };
    if left_chars > 0.0 {
        s.push_str(&format!(
            " w:leftChars=\"{}\" w:left=\"{}\" w:firstLineChars=\"0\" w:firstLine=\"0\"",
            (left_chars * 100.0).round() as i64,
            (left_chars * fmt.size * 20.0).round() as i64
        ));
    } else if first_chars > 0.0 {
        s.push_str(&format!(
            " w:firstLineChars=\"{}\" w:firstLine=\"{}\"",
            (first_chars * 100.0).round() as i64,
            (first_chars * fmt.size * 20.0).round() as i64
        ));
    } else {
        s.push_str(" w:firstLineChars=\"0\" w:firstLine=\"0\"");
    }
    if fmt.right_indent_chars > 0.0 {
        s.push_str(&format!(
            " w:rightChars=\"{}\" w:right=\"{}\"",
            (fmt.right_indent_chars * 100.0).round() as i64,
            (fmt.right_indent_chars * fmt.size * 20.0).round() as i64
        ));
    }
    s.push_str("/>");
    s
}

fn ppr_xml(fmt: &crate::spec::TypeFmt, page_break: bool, left_chars: f32) -> String {
    let mut ppr = String::from("<w:pPr>");
    if page_break {
        ppr.push_str("<w:pageBreakBefore/>");
    }
    ppr.push_str(&format!(
        "<w:spacing w:before=\"0\" w:after=\"0\" w:line=\"{}\" w:lineRule=\"exact\"/>",
        (fmt.line_h() * 20.0).round() as i64
    ));
    ppr.push_str(&ind_xml(fmt, left_chars));
    ppr.push_str(&format!("<w:jc w:val=\"{}\"/>", fmt.align.jc()));
    ppr.push_str(&run_props(&fmt.font_cn, &fmt.font_en, fmt.size, fmt.bold));
    ppr.push_str("</w:pPr>");
    ppr
}

fn run_xml(seg: &str, fmt: &crate::spec::TypeFmt) -> String {
    format!(
        "<w:r>{}<w:t xml:space=\"preserve\">{}</w:t></w:r>",
        run_props(&fmt.font_cn, &fmt.font_en, fmt.size, fmt.bold),
        esc(seg)
    )
}

/// 附加左缩进（字符）的段落，用于附件说明续行与“1.”对齐。
fn para_xml_at(
    text: &str,
    fmt: &crate::spec::TypeFmt,
    page_break: bool,
    left_chars: f32,
    ) -> String {
    let mut p = String::from("<w:p>");
    p.push_str(&ppr_xml(fmt, page_break, left_chars));
    for (i, seg) in text.split('\n').enumerate() {
        if i > 0 {
            p.push_str("<w:r><w:br/></w:r>");
        }
        if seg.is_empty() {
            continue;
        }
        p.push_str(&run_xml(seg, fmt));
    }
    p.push_str("</w:p>");
    p
}

/// 合段式小标题：段首 lead_chars 个字用 lead_fmt（如楷体二级），其余用正文格式。
fn para_xml_lead(
    text: &str,
    lead_chars: usize,
    lead_fmt: &crate::spec::TypeFmt,
    fmt: &crate::spec::TypeFmt,
    page_break: bool,
    left_chars: f32,
) -> String {
    let cs: Vec<char> = text.chars().collect();
    let cut = lead_chars.min(cs.len());
    let lead: String = cs[..cut].iter().collect();
    let rest: String = cs[cut..].iter().collect();
    let mut p = String::from("<w:p>");
    p.push_str(&ppr_xml(fmt, page_break, left_chars));
    if !lead.is_empty() {
        p.push_str(&run_xml(&lead, lead_fmt));
    }
    if !rest.is_empty() {
        p.push_str(&run_xml(&rest, fmt));
    }
    p.push_str("</w:p>");
    p
}

fn table_xml(t: &Table, spec: &FormatSpec, usable_twips: i64) -> String {
    let cols = t.cols().max(1);
    let col_w = usable_twips / cols as i64;
    let font = &spec.table.font_cn;
    let size = spec.table.size;
    let mut x = String::new();
    x.push_str("<w:tbl><w:tblPr>");
    x.push_str("<w:tblW w:w=\"5000\" w:type=\"pct\"/>");
    x.push_str("<w:jc w:val=\"center\"/>");
    x.push_str("<w:tblBorders>");
    for edge in ["top", "left", "bottom", "right", "insideH", "insideV"] {
        x.push_str(&format!(
            "<w:{edge} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"000000\"/>"
        ));
    }
    x.push_str("</w:tblBorders>");
    x.push_str("<w:tblCellMar><w:top w:w=\"28\" w:type=\"dxa\"/><w:left w:w=\"85\" w:type=\"dxa\"/><w:bottom w:w=\"28\" w:type=\"dxa\"/><w:right w:w=\"85\" w:type=\"dxa\"/></w:tblCellMar>");
    x.push_str("</w:tblPr>");
    x.push_str("<w:tblGrid>");
    for _ in 0..cols {
        x.push_str(&format!("<w:gridCol w:w=\"{col_w}\"/>"));
    }
    x.push_str("</w:tblGrid>");
    for (ri, row) in t.rows.iter().enumerate() {
        x.push_str("<w:tr>");
        for ci in 0..cols {
            let cell = row.get(ci).map(|s| s.as_str()).unwrap_or("");
            let bold = spec.table.header_bold && ri == 0;
            x.push_str("<w:tc><w:tcPr>");
            x.push_str(&format!("<w:tcW w:w=\"{col_w}\" w:type=\"dxa\"/>"));
            x.push_str("<w:vAlign w:val=\"center\"/>");
            x.push_str("</w:tcPr>");
            let mut fmt = crate::spec::TypeFmt::new(font, size, Align::Center, 0.0);
            fmt.bold = bold;
            fmt.line_spacing = Some(size * 1.35);
            for (i, seg) in cell.split('\n').enumerate() {
                if i > 0 {
                    x.push_str("<w:p><w:r><w:br/></w:r></w:p>");
                }
                if seg.is_empty() {
                    x.push_str(&para_xml("", &fmt, false).replace("<w:p>", "<w:p>"));
                } else {
                    x.push_str(&para_xml(seg, &fmt, false));
                }
            }
            x.push_str("</w:tc>");
        }
        x.push_str("</w:tr>");
    }
    x.push_str("</w:tbl>");
    // 表格后留一个空行，避免与后续正文粘连
    let mut empty = crate::spec::TypeFmt::new(&spec.body.font_cn, 10.5, Align::Left, 0.0);
    empty.line_spacing = Some(12.0);
    x.push_str(&para_xml("", &empty, false));
    x
}

fn footer_xml(num: &PageNumCfg, align_right: bool) -> String {
    let prefix = num
        .pattern
        .split("{n}")
        .next()
        .unwrap_or("")
        .to_string();
    let suffix = num.pattern.split("{n}").nth(1).unwrap_or("").to_string();
    let jc = if align_right { "right" } else { "center" };
    let props = run_props(&num.font, "Times New Roman", num.size, false);
    let mut x = String::new();
    x.push_str(&format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:ftr xmlns:w=\"{W_NS}\" xmlns:r=\"{R_NS}\">"
    ));
    x.push_str(&format!("<w:p><w:pPr><w:jc w:val=\"{jc}\"/>{props}</w:pPr>"));
    if !prefix.is_empty() {
        x.push_str(&format!(
            "<w:r>{props}<w:t xml:space=\"preserve\">{}</w:t></w:r>",
            esc(&prefix)
        ));
    }
    x.push_str(&format!("<w:r>{props}<w:fldChar w:fldCharType=\"begin\"/></w:r>"));
    x.push_str(&format!(
        "<w:r>{props}<w:instrText xml:space=\"preserve\"> PAGE </w:instrText></w:r>"
    ));
    x.push_str(&format!("<w:r>{props}<w:fldChar w:fldCharType=\"separate\"/></w:r>"));
    x.push_str(&format!("<w:r>{props}<w:t>1</w:t></w:r>"));
    x.push_str(&format!("<w:r>{props}<w:fldChar w:fldCharType=\"end\"/></w:r>"));
    if !suffix.is_empty() {
        x.push_str(&format!(
            "<w:r>{props}<w:t xml:space=\"preserve\">{}</w:t></w:r>",
            esc(&suffix)
        ));
    }
    x.push_str("</w:p></w:ftr>");
    x
}

const CONTENT_TYPES_HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/><Override PartName=\"/word/settings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml\"/><Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/><Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/>";

fn styles_xml(spec: &FormatSpec) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:styles xmlns:w=\"{W_NS}\"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Times New Roman\" w:hAnsi=\"Times New Roman\" w:eastAsia=\"{}\" w:cs=\"Times New Roman\"/><w:sz w:val=\"{}\"/><w:szCs w:val=\"{}\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:line=\"{}\" w:lineRule=\"exact\"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/><w:pPr><w:spacing w:line=\"{}\" w:lineRule=\"exact\"/><w:jc w:val=\"both\"/></w:pPr><w:rPr><w:rFonts w:ascii=\"Times New Roman\" w:hAnsi=\"Times New Roman\" w:eastAsia=\"{}\"/><w:sz w:val=\"{}\"/></w:rPr></w:style></w:styles>",
        esc(&spec.body.font_cn),
        (spec.body.size * 2.0).round() as i64,
        (spec.body.size * 2.0).round() as i64,
        (spec.body.line_h() * 20.0).round() as i64,
        (spec.body.line_h() * 20.0).round() as i64,
        esc(&spec.body.font_cn),
        (spec.body.size * 2.0).round() as i64,
    )
}

fn settings_xml(even_odd: bool) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:settings xmlns:w=\"{W_NS}\"><w:zoom w:percent=\"100\"/><w:defaultTabStop w:val=\"420\"/><w:characterSpacingControl w:val=\"compressPunctuation\"/>{}<w:compat><w:compatSetting w:name=\"compatibilityMode\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"15\"/></w:compat></w:settings>",
        if even_odd { "<w:evenAndOddHeaders/>" } else { "" }
    )
}

fn core_xml(title: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><dc:title>{}</dc:title><dc:creator>公文排版助手（Rust 版）</dc:creator></cp:coreProperties>",
        esc(title)
    )
}

const APP_XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>公文排版助手</Application></Properties>";

pub fn write_docx(blocks: &[Block], spec: &FormatSpec, out: &Path) -> Result<(), String> {
    let bytes = build_docx(blocks, spec)?;
    std::fs::write(out, bytes).map_err(|e| format!("写入失败：{e}"))
}

pub fn build_docx(blocks: &[Block], spec: &FormatSpec) -> Result<Vec<u8>, String> {
    let usable_cm = spec.page.paper_w() / 10.0 - spec.page.left - spec.page.right;
    let usable_twips = twips_cm(usable_cm.max(1.0));

    let mut body = String::new();
    let mut prev_title = false;
    for b in blocks {
        match b {
            Block::Para(p) => {
                if p.text.trim().is_empty() {
                    continue;
                }
                if prev_title && !matches!(p.kind, ParaKind::Title | ParaKind::TitleNote | ParaKind::AttachmentTitle) {
                    body.push_str(&para_xml("", &spec.body, false));
                }
                prev_title = matches!(p.kind, ParaKind::Title | ParaKind::TitleNote | ParaKind::AttachmentTitle);
                let fmt = spec.type_fmt(p.kind);
                let brk = spec.attachment_new_page && p.kind == ParaKind::AttachmentTitle;
                let att_left = if p.kind == ParaKind::Attachment
                    && crate::text::attachment_continuation(&p.text)
                {
                    5.0
                } else {
                    0.0
                };
                // 居中标题：按均衡分行，逐行成段，保证 Word 与预览一致
                if fmt.align == crate::spec::Align::Center {
                    let avail_pt = usable_cm / 2.54 * 72.0 * 0.97;
                    let lines = crate::preview::wrap_balanced(&p.text, avail_pt, fmt.size);
                    if std::env::var("DOCFMT_DEBUG").is_ok() {
                        eprintln!("[title] usable_pt={:.1} size={} lines={:?}", avail_pt, fmt.size, lines);
                    }
                    for (i, line) in lines.iter().enumerate() {
                        body.push_str(&para_xml_at(line, fmt, brk && i == 0, att_left));
                    }
                    continue;
                }
                if p.lead_chars > 0 {
                    let lead_fmt = match p.lead_level {
                        1 => &spec.h1,
                        3 => &spec.h3,
                        4 => &spec.h4,
                        _ => &spec.h2,
                    };
                    body.push_str(&para_xml_lead(&p.text, p.lead_chars, lead_fmt, fmt, brk, att_left));
                } else {
                    body.push_str(&para_xml_at(&p.text, fmt, brk, att_left));
                }
            }
            Block::Table(t) => {
                if t.is_empty() {
                    continue;
                }
                body.push_str(&table_xml(t, spec, usable_twips));
            }
        }
    }

    let (pw, ph) = if spec.page.landscape {
        (spec.page.height_mm, spec.page.width_mm)
    } else {
        (spec.page.width_mm, spec.page.height_mm)
    };
    let sect = format!(
        "<w:sectPr>{footer_ref}<w:pgSz w:w=\"{pw}\" w:h=\"{ph}\"{orient}/><w:pgMar w:top=\"{top}\" w:right=\"{right}\" w:bottom=\"{bottom}\" w:left=\"{left}\" w:header=\"851\" w:footer=\"992\" w:gutter=\"0\"/><w:cols w:space=\"425\"/></w:sectPr>",
        footer_ref = if spec.page.num.enabled {
            if spec.page.num.align == PageNumAlign::Outside {
                "<w:footerReference w:type=\"default\" r:id=\"rId4\"/><w:footerReference w:type=\"even\" r:id=\"rId5\"/>".to_string()
            } else {
                "<w:footerReference w:type=\"default\" r:id=\"rId4\"/>".to_string()
            }
        } else {
            String::new()
        },
        pw = twips_cm(pw / 10.0),
        ph = twips_cm(ph / 10.0),
        orient = if spec.page.landscape { " w:orient=\"landscape\"" } else { "" },
        top = twips_cm(spec.page.top),
        right = twips_cm(spec.page.right),
        bottom = twips_cm(spec.page.bottom),
        left = twips_cm(spec.page.left),
    );

    let document = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:document xmlns:w=\"{W_NS}\" xmlns:r=\"{R_NS}\"><w:body>{body}{sect}</w:body></w:document>"
    );

    let mut rels = String::new();
    rels.push_str(&format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/><Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties\" Target=\"docProps/app.xml\"/></Relationships>"
    ));

    let mut doc_rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    );
    doc_rels.push_str("<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>");
    doc_rels.push_str("<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings\" Target=\"settings.xml\"/>");
    if spec.page.num.enabled {
        doc_rels.push_str("<Relationship Id=\"rId4\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer\" Target=\"footer1.xml\"/>");
        if spec.page.num.align == PageNumAlign::Outside {
            doc_rels.push_str("<Relationship Id=\"rId5\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer\" Target=\"footer2.xml\"/>");
        }
    }
    doc_rels.push_str("</Relationships>");

    let mut ct = String::from(CONTENT_TYPES_HEAD);
    if spec.page.num.enabled {
        ct.push_str("<Override PartName=\"/word/footer1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml\"/>");
        if spec.page.num.align == PageNumAlign::Outside {
            ct.push_str("<Override PartName=\"/word/footer2.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml\"/>");
        }
    }
    ct.push_str("</Types>");

    let mut buf: Vec<u8> = Vec::new();
    {
        let mut zw = ZipWriter::new(std::io::Cursor::new(&mut buf));
        let deflate = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let mut put = |name: &str, data: &str, opts: SimpleFileOptions| -> Result<(), String> {
            zw.start_file(name, opts).map_err(|e| e.to_string())?;
            zw.write_all(data.as_bytes()).map_err(|e| e.to_string())
        };
        put("[Content_Types].xml", &ct, deflate)?;
        put("_rels/.rels", &rels, deflate)?;
        put("word/document.xml", &document, deflate)?;
        put("word/styles.xml", &styles_xml(spec), deflate)?;
        put("word/settings.xml", &settings_xml(spec.page.num.align == PageNumAlign::Outside), deflate)?;
        put("docProps/core.xml", &core_xml(&spec.name), stored)?;
        put("docProps/app.xml", APP_XML, stored)?;
        put("word/_rels/document.xml.rels", &doc_rels, deflate)?;
        if spec.page.num.enabled {
            let right_odd = matches!(spec.page.num.align, PageNumAlign::Right | PageNumAlign::Outside);
            put("word/footer1.xml", &footer_xml(&spec.page.num, right_odd), deflate)?;
            if spec.page.num.align == PageNumAlign::Outside {
                put("word/footer2.xml", &footer_xml(&spec.page.num, false), deflate)?;
            }
        }
        zw.finish().map_err(|e| e.to_string())?;
    }
    Ok(buf)
}
