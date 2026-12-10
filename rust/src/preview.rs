//! 自绘排版引擎：把文档模型 + 排版参数算成分页的行级版面。

use crate::model::{Block, ParaKind};
use crate::spec::{Align, FormatSpec};
use crate::text::char_w;

pub const PT_PER_MM: f32 = 2.834_646;
/// 1 厘米 = 28.3465 磅
pub const PT_PER_CM: f32 = 28.346_457;

#[derive(Clone, Debug)]
pub struct Line {
    pub text: String,
    /// 相对版心左边界的横坐标（磅）
    pub x: f32,
    pub w: f32,
    /// 本行开头 lead 个字用小标题字体（合段式小标题）
    pub lead: usize,
}

#[derive(Clone, Debug)]
pub struct TableRender {
    pub cols: usize,
    pub rows: Vec<Vec<String>>,
    pub row_heights: Vec<f32>,
    pub col_w: f32,
    pub font_size: f32,
    pub grid_lines: Vec<Vec<String>>,
}

#[derive(Clone, Debug)]
pub enum Placed {
    Para {
        y: f32,
        lines: Vec<Line>,
        line_h: f32,
        size: f32,
        family: String,
        bold: bool,
        lead_family: String,
    },
    Table {
        y: f32,
        height: f32,
        data: TableRender,
    },
}

#[derive(Clone, Debug, Default)]
pub struct Page {
    pub items: Vec<Placed>,
    pub used_h: f32,
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub pages: Vec<Page>,
    pub page_w: f32,
    pub page_h: f32,
    pub ml: f32,
    pub mr: f32,
    pub mt: f32,
    pub mb: f32,
    pub content_w: f32,
    pub content_h: f32,
}

impl Layout {
    pub fn empty(spec: &FormatSpec) -> Self {
        let page_w = spec.page.paper_w() * PT_PER_MM;
        let page_h = spec.page.paper_h() * PT_PER_MM;
        let ml = spec.page.left * PT_PER_CM;
        let mr = spec.page.right * PT_PER_CM;
        let mt = spec.page.top * PT_PER_CM;
        let mb = spec.page.bottom * PT_PER_CM;
        Self {
            pages: vec![Page::default()],
            page_w,
            page_h,
            ml,
            mr,
            mt,
            mb,
            content_w: page_w - ml - mr,
            content_h: page_h - mt - mb,
        }
    }
}

pub fn family_for(font_cn: &str) -> String {
    let f = font_cn.to_lowercase();
    if f.contains("仿宋") {
        "FangSong".into()
    } else if f.contains("小标宋") || f.contains("标宋") {
        "XiaoBiaoSong".into()
    } else if f.contains("黑体") || f.contains("雅黑") {
        "Hei".into()
    } else if f.contains("楷") {
        "Kai".into()
    } else if f.contains("宋") {
        "Song".into()
    } else {
        "Song".into()
    }
}

fn is_no_break_start(c: char) -> bool {
    "、，。；：？！）】》”’…—".contains(c)
}

fn wrap(text: &str, width: f32, size: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut w = 0.0f32;
    for c in text.chars() {
        let cw = char_w(c, size);
        if w + cw > width && !cur.is_empty() && !is_no_break_start(c) {
            lines.push(std::mem::take(&mut cur));
            w = 0.0;
        }
        if c == '\n' {
            lines.push(std::mem::take(&mut cur));
            w = 0.0;
            continue;
        }
        cur.push(c);
        w += cw;
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// 居中的标题：多行时按总宽度均衡分行，优先梯形（首行略长），避免断在数字串中间。
/// 常见公文词组，避免标题断行把词拆开。
const WORD_PAIRS: &[&str] = &[
    "养护", "公路", "农村", "农业", "乡村", "三农", "现代", "代化", "专项", "整治", "工作",
    "通知", "通报", "印发", "关于", "规划", "建设", "管理", "发展", "改革", "交通", "运输",
    "安全", "生产", "生态", "保护", "治理", "服务", "保障", "资金", "项目", "政策", "实施",
    "推进", "加强", "完善", "落实", "有关", "单位", "部门", "人民", "政府", "意见", "决定",
    "报告", "请示", "批复", "方案", "办法", "规定", "条例", "制度", "机制", "标准", "规范",
    "工作", "指导", "监督", "检查", "评估", "考核", "应急", "防汛", "抗旱", "港口", "航道",
    "路网", "桥梁", "隧道", "养护", "施工", "许可", "审查", "审批", "机关", "会议", "精神",
    "承诺", "容缺", "诺制", "办理", "模式", "暂行", "营商", "政务", "体制", "效能", "服务型",
];

fn splits_word(a: char, b: char) -> bool {
    let pair: String = [a, b].iter().collect();
    WORD_PAIRS.iter().any(|w| *w == pair)
}

pub fn wrap_balanced(text: &str, width: f32, size: f32) -> Vec<String> {
    let total = crate::text::text_w(text, size);
    if total <= width || text.chars().count() <= 1 {
        return vec![text.to_string()];
    }
    let n = (total / width).ceil().max(1.0) as usize;
    let cs: Vec<char> = text.chars().collect();
    let mut prefix: Vec<f32> = Vec::with_capacity(cs.len() + 1);
    prefix.push(0.0);
    for c in &cs {
        let w = *prefix.last().unwrap() + crate::text::char_w(*c, size);
        prefix.push(w);
    }
    if n == 2 {
        // 优先在语义边界断行（引号、书名号、顿号、逗号处），且两行都不至于过短
        let mut best_sem: Option<usize> = None;
        let mut sem_score = f32::MAX;
        for k in 1..cs.len() {
            if is_no_break_start(cs[k]) || (k > 0 && cs[k].is_ascii_digit() && cs[k - 1].is_ascii_digit()) {
                continue;
            }
            let w1 = prefix[k];
            let w2 = total - w1;
            if w1 > width || w2 > width || w1 < width * 0.52 || w2 < width * 0.52 {
                continue;
            }
            let semantic = matches!(cs[k], '“' | '《' | '（' | '(')
                || matches!(cs[k - 1], '》' | '”' | '，' | '、' | '；' | '。' | '：');
            if !semantic {
                continue;
            }
            let score = (w1 - w2).abs();
            if score < sem_score {
                sem_score = score;
                best_sem = Some(k);
            }
        }
        if let Some(k) = best_sem {
            return vec![
                cs[..k].iter().collect::<String>().trim().to_string(),
                cs[k..].iter().collect::<String>().trim().to_string(),
            ];
        }
        let mut best_k = 1usize;
        let mut best_score = f32::MAX;
        for k in 1..cs.len() {
            if k > 0 && splits_word(cs[k - 1], cs[k]) {
                continue;
            }
            if is_no_break_start(cs[k]) {
                continue;
            }
            if k > 0 && cs[k].is_ascii_digit() && cs[k - 1].is_ascii_digit() {
                continue;
            }
            let w1 = prefix[k];
            let w2 = total - w1;
            if w1 > width || w2 > width {
                continue;
            }
            let mut score = (w1 - w2).abs();
            if w1 < w2 {
                score += size * 0.6; // 首行略长更符合公文梯形版式
            }
            if score < best_score {
                best_score = score;
                best_k = k;
            }
        }
        return vec![
            cs[..best_k].iter().collect::<String>().trim().to_string(),
            cs[best_k..].iter().collect::<String>().trim().to_string(),
        ];
    }
    // 三行及以上：动态规划选断点，保证每行不超宽、尽量均衡，且不拆词拆数字
    let avg = total / n as f32;
    let valid_break = |k: usize| -> bool {
        if k == 0 || k >= cs.len() {
            return false;
        }
        if is_no_break_start(cs[k]) {
            return false;
        }
        if splits_word(cs[k - 1], cs[k]) {
            return false;
        }
        if cs[k].is_ascii_digit() && cs[k - 1].is_ascii_digit() {
            return false;
        }
        true
    };
    let inf = f32::MAX / 4.0;
    let len = cs.len();
    let mut cost = vec![vec![inf; n + 2]; len + 1];
    let mut prev = vec![vec![usize::MAX; n + 2]; len + 1];
    cost[0][0] = 0.0;
    for l in 1..=n {
        for p in 1..=len {
            let mut best = inf;
            let mut best_q = usize::MAX;
            for q in 0..p {
                if cost[q][l - 1] >= inf {
                    continue;
                }
                if q > 0 && !valid_break(q) {
                    continue;
                }
                let w = prefix[p] - prefix[q];
                if w > width {
                    continue;
                }
                let mut c = (w - avg).abs();
                if p == len && w < avg * 0.75 {
                    c += avg * 0.4;
                }
                let total_c = cost[q][l - 1] + c;
                if total_c < best {
                    best = total_c;
                    best_q = q;
                }
            }
            cost[p][l] = best;
            prev[p][l] = best_q;
        }
    }
    let mut best_l = 0usize;
    let mut best_cost = inf;
    for l in 1..=n {
        if cost[len][l] < best_cost {
            best_cost = cost[len][l];
            best_l = l;
        }
    }
    if best_l == 0 {
        // 极端情况（版心过窄）退回硬切
        let mut lines = Vec::new();
        let mut cur = String::new();
        let mut w = 0.0f32;
        for c in cs {
            let cw = crate::text::char_w(c, size);
            if w + cw > width && !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
                w = 0.0;
            }
            cur.push(c);
            w += cw;
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
        return lines;
    }
    let mut cuts = Vec::new();
    let mut p = len;
    let mut l = best_l;
    while l > 0 && p > 0 {
        let q = prev[p][l];
        if q == usize::MAX {
            break;
        }
        cuts.push(q);
        p = q;
        l -= 1;
    }
    cuts.reverse();
    let mut lines = Vec::with_capacity(cuts.len() + 1);
    let mut start = 0usize;
    for k in cuts {
        let line: String = cs[start..k].iter().collect();
        lines.push(line.trim().to_string());
        start = k;
    }
    let tail: String = cs[start..].iter().collect();
    lines.push(tail.trim().to_string());
    lines.retain(|l| !l.is_empty());
    lines
}

pub fn layout(blocks: &[Block], spec: &FormatSpec) -> Layout {
    let mut out = Layout::empty(spec);
    let content_w = out.content_w;
    let content_h = out.content_h;
    let mut page = Page::default();
    let mut y = 0.0f32;

    // Layout::empty 里预置了一个空页，这里清空后按需生成
    out.pages.clear();

    let mut prev_title = false;
    for b in blocks {
        match b {
            Block::Para(p) => {
                if p.text.trim().is_empty() {
                    continue;
                }
                if prev_title && !matches!(p.kind, ParaKind::Title | ParaKind::TitleNote | ParaKind::AttachmentTitle) {
                    y += spec.body.line_h();
                }
                prev_title = matches!(p.kind, ParaKind::Title | ParaKind::TitleNote | ParaKind::AttachmentTitle);
                let fmt = spec.type_fmt(p.kind);
                let att_left = if p.kind == ParaKind::Attachment
                    && crate::text::attachment_continuation(&p.text)
                {
                    5.0 * fmt.size
                } else {
                    0.0
                };
                let indent = if att_left > 0.0 { 0.0 } else { fmt.indent_chars * fmt.size };
                let right = fmt.right_indent_chars * fmt.size;
                let avail = (content_w - indent - right - att_left).max(fmt.size * 2.0);
                let raw_lines = if fmt.align == Align::Center {
                    wrap_balanced(&p.text, avail * 0.97, fmt.size)
                } else {
                    wrap(&p.text, avail, fmt.size)
                };
                if raw_lines.is_empty() {
                    continue;
                }
                let line_h = fmt.line_h();
                let h = raw_lines.len() as f32 * line_h;
                if spec.attachment_new_page && p.kind == ParaKind::AttachmentTitle && y > 0.0 {
                    let done = std::mem::take(&mut page);
                    out.pages.push(done);
                    y = 0.0;
                }
                if y + h > content_h && y > 0.0 {
                    let done = std::mem::take(&mut page);
                    out.pages.push(done);
                    y = 0.0;
                }
                let mut lines = Vec::with_capacity(raw_lines.len());
                for (i, text) in raw_lines.into_iter().enumerate() {
                    let w = crate::text::text_w(&text, fmt.size);
                    let x = match fmt.align {
                        Align::Center => (content_w - w) / 2.0,
                        Align::Right => content_w - right - w,
                        _ => {
                            if i == 0 {
                                indent + att_left
                            } else {
                                att_left
                            }
                        }
                    };
                    // 合段式小标题：只有首行的前 lead 个字换成小标题字体
                    let lead = if i == 0 && p.lead_chars > 0 {
                        p.lead_chars.min(text.chars().count())
                    } else {
                        0
                    };
                    lines.push(Line { text, x, w, lead });
                }
                page.items.push(Placed::Para {
                    y,
                    lines,
                    line_h,
                    size: fmt.size,
                    family: family_for(&fmt.font_cn),
                    bold: fmt.bold,
                    lead_family: family_for(&match p.lead_level {
                        1 => spec.h1.font_cn.clone(),
                        3 => spec.h3.font_cn.clone(),
                        4 => spec.h4.font_cn.clone(),
                        _ => spec.h2.font_cn.clone(),
                    }),
                });
                page.used_h = y + h;
                y += h;
            }
            Block::Table(t) => {
                if t.is_empty() {
                    continue;
                }
                let cols = t.cols().max(1);
                let col_w = content_w / cols as f32;
                let size = spec.table.size;
                let pad = size * 0.6;
                let cell_text_w = (col_w - pad * 2.0).max(size * 2.0);
                let mut row_heights = Vec::with_capacity(t.rows.len());
                let mut grid_lines = Vec::with_capacity(t.rows.len());
                for row in &t.rows {
                    let mut cells = Vec::with_capacity(cols);
                    let mut lines_h = 1.0f32;
                    for ci in 0..cols {
                        let raw = row.get(ci).cloned().unwrap_or_default();
                        let wrapped = if raw.trim().is_empty() {
                        vec![String::new()]
                        } else {
                            wrap(raw.trim(), cell_text_w, size)
                        };
                        if wrapped.len() as f32 > lines_h {
                            lines_h = wrapped.len() as f32;
                        }
                        cells.push(wrapped.join("\n"));
                    }
                    grid_lines.push(cells);
                    row_heights.push(lines_h * size * 1.35 + pad * 0.6);
                }
                let height: f32 = row_heights.iter().sum();
                if y + height > content_h && y > 0.0 {
                    let done = std::mem::take(&mut page);
                    out.pages.push(done);
                    y = 0.0;
                }
                page.items.push(Placed::Table {
                    y,
                    height,
                    data: TableRender {
                        cols,
                        rows: t.rows.clone(),
                        row_heights,
                        col_w,
                        font_size: size,
                        grid_lines,
                    },
                });
                page.used_h = y + height;
                y += height + size * 0.5;
            }
        }
    }
    if !page.items.is_empty() || out.pages.is_empty() {
        out.pages.push(page);
    }
    out
}

impl Layout {
    pub fn page_count(&self) -> usize {
        self.pages.len().max(1)
    }
}

/// 统计各类段落数量，用于界面概览。
pub fn kind_counts(blocks: &[Block]) -> Vec<(ParaKind, usize)> {
    let mut counts = Vec::new();
    for k in ParaKind::EDITABLE {
        let n = blocks
            .iter()
            .filter(|b| matches!(b, Block::Para(p) if p.kind == k))
            .count();
        if n > 0 || k == ParaKind::Body {
            counts.push((k, n));
        }
    }
    counts
}
