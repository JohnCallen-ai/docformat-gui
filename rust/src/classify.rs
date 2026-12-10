//! 段落类型识别（确定性规则，不依赖外部模型）。

use crate::model::{Block, Para, ParaKind};
use crate::text::normalize_punct;
use regex::Regex;
use std::sync::OnceLock;

struct Rules {
    h1: Regex,
    h2: Regex,
    h4: Regex,
    h3: Regex,
    date: Regex,
    chapter: Regex,
    title_kind: Regex,
    closing: Regex,
    source: Regex,
    docnum: Regex,
    article: Regex,
}

fn rules() -> &'static Rules {
    static R: OnceLock<Rules> = OnceLock::new();
    R.get_or_init(|| Rules {
        h1: Regex::new(r"^[一二三四五六七八九十百]{1,4}、").unwrap(),
        h2: Regex::new(r"^[（(][一二三四五六七八九十百]{1,4}[）)]").unwrap(),
        h4: Regex::new(r"^[（(]\d{1,2}[）)]").unwrap(),
        h3: Regex::new(r"^\d{1,2}\.\s*[\u{4e00}-\u{9fff}（(“]").unwrap(),
        date: Regex::new(r"^[〇零一二三四五六七八九○0-9]{2,4}\s*年\s*[一二三四五六七八九十0-9]{1,2}\s*月\s*[一二三四五六七八九十0-9]{1,2}\s*日(印发|$|（|\s)").unwrap(),
        chapter: Regex::new(r"^第[〇零一二三四五六七八九十百千0-9]{1,8}[章编部篇卷]").unwrap(),
        title_kind: Regex::new(r"(通知|通报|决定|意见|报告|请示|批复|函|命令|纪要|方案|办法|规定|公告|通告|议案|决议)").unwrap(),
        closing: Regex::new(r"^(特此|以上(意见|通知|报告|请示|批复|函|方案|办法)|妥否|当否|请予|请批示|请审阅)").unwrap(),
        source: Regex::new(r"^(来源|责任编辑|发布时间|发布机构|【?来源)").unwrap(),
        docnum: Regex::new(r"^[\u{4e00}-\u{9fff}]{1,10}〔\s*\d{4}\s*〕\s*第?\d+号$").unwrap(),
        article: Regex::new(r"^第[〇零一二三四五六七八九十百千0-9]{1,8}条").unwrap(),
    })
}

fn is_blank(text: &str) -> bool {
    text.trim().is_empty()
}

/// 段落序号所属层级（1=一、2=（一）/一是 3=1. 4=（1）），非序号段落返回 None。
fn seq_level(t: &str) -> Option<u8> {
    if rules().h1.is_match(t) {
        return Some(1);
    }
    if rules().h2.is_match(t) {
        return Some(2);
    }
    if rules().h4.is_match(t) {
        return Some(4);
    }
    if rules().h3.is_match(t) {
        return Some(3);
    }
    for p in ["一是", "二是", "三是", "四是", "五是", "六是", "七是", "八是"] {
        if t.starts_with(p) {
            return Some(2);
        }
    }
    None
}


/// 序号“族”：同一个排比系列里的序号共用一族（（一）（二）… / 一是二是… / 1. 2. …）。
fn seq_family(t: &str) -> Option<&'static str> {
    if rules().h1.is_match(t) {
        return Some("h1");
    }
    if rules().h2.is_match(t) {
        return Some("h2");
    }
    if rules().h4.is_match(t) {
        return Some("h4");
    }
    if rules().h3.is_match(t) {
        return Some("h3");
    }
    for p in ["一是", "二是", "三是", "四是", "五是", "六是", "七是", "八是"] {
        if t.starts_with(p) {
            return Some("yishi");
        }
    }
    None
}

/// 段首标题句的字数（到第一个句末标点为止，含该标点）；没有标点时取整段长度。
fn title_sentence_len(t: &str) -> usize {
    for (i, c) in t.chars().enumerate() {
        if matches!(c, '。' | '；' | '！' | '？' | ';' | '!' | '?') {
            return i + 1;
        }
    }
    t.chars().count()
}

/// 序号段落的形态：独立短标题 / 标题句与正文同段 / 普通正文。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SeqShape {
    Heading,
    Inline(usize),
    Plain,
}

fn seq_shape(t: &str) -> SeqShape {
    const MAX_TITLE: usize = 24;
    const MIN_BODY: usize = 6;
    let cs: Vec<char> = t.chars().collect();
    let n = cs.len();
    let mut cut: Option<usize> = None;
    for (i, c) in cs.iter().enumerate() {
        if matches!(c, '。' | '；' | '！' | '？' | ';' | '!' | '?') {
            cut = Some(i + 1);
            break;
        }
    }
    match cut {
        // 段内有句末标点：前面那句若短、后面还有正文 → 合段式小标题
        Some(l) => {
            if l <= MAX_TITLE && n.saturating_sub(l) >= MIN_BODY {
                SeqShape::Inline(l)
            } else {
                SeqShape::Plain
            }
        }
        // 无句末标点且足够短 → 独立标题
        None => {
            if n <= MAX_TITLE {
                SeqShape::Heading
            } else {
                SeqShape::Plain
            }
        }
    }
}

fn title_score(text: &str) -> bool {
    let t = text.trim();
    let n = t.chars().count();
    if n == 0 || n > 80 {
        return false;
    }
    if t.ends_with('。') || t.ends_with('，') {
        return false;
    }
    rules().title_kind.is_match(t) || (t.starts_with("关于") && n < 60)
}

/// 首段兜底判定：含文种关键词、无句末标点，允许较长标题（括注不拆分）。
fn first_para_title_like(text: &str) -> bool {
    let t = text.trim();
    let n = t.chars().count();
    if n == 0 || n > 160 {
        return false;
    }
    if t.ends_with('。') || t.ends_with('，') || t.ends_with('：') || t.ends_with(':') {
        return false;
    }
    if t.ends_with('；') || t.ends_with('、') || t.ends_with('，') {
        return false;
    }
    rules().title_kind.is_match(t)
}

fn recipient_like(text: &str) -> bool {
    let t = text.trim();
    let n = t.chars().count();
    if n == 0 || n > 60 {
        return false;
    }
    if !(t.ends_with('：') || t.ends_with(':')) {
        return false;
    }
    if t.contains('。') {
        return false;
    }
    t.starts_with("各")
        || t.starts_with("有关")
        || t.starts_with("中共")
        || t.starts_with("省")
        || t.starts_with("市")
        || t.starts_with("县")
        || t.starts_with("区")
        || t.starts_with("国务院")
        || t.starts_with("公司")
        || t.starts_with("集团")
        || t.contains("人民政府")
        || t.contains("委员会")
        || t.contains("部门")
}

fn signature_like(text: &str) -> bool {
    let t = text.trim();
    let n = t.chars().count();
    if n == 0 || n > 40 {
        return false;
    }
    if t.ends_with('。') || t.ends_with('，') || t.ends_with('：') {
        return false;
    }
    let suffixes = [
        "政府", "办公厅", "办公室", "委员会", "管理局", "局", "厅", "部", "委", "院", "公司", "中心",
        "集团", "协会", "总队", "支队", "大队", "处", "科", "所", "站", "校", "医院", "银行", "联社",
        "联社（公章）", "（公章）", "指挥部", "领导小组",
    ];
    let stripped = t.trim_end_matches("（公章）").trim_end_matches("(公章)").trim();
    suffixes.iter().any(|s| stripped.ends_with(s))
}

/// 识别所有段落类型。`para_indices` 为文档中段落的顺序索引。
pub fn classify_blocks(blocks: &mut [Block]) {
    // 收集段落位置
    let mut idx: Vec<usize> = Vec::new();
    let mut texts: Vec<String> = Vec::new();
    for (i, b) in blocks.iter().enumerate() {
        if let Block::Para(p) = b {
            idx.push(i);
            texts.push(p.text.trim().to_string());
        }
    }
    if idx.is_empty() {
        return;
    }
    let non_empty: Vec<usize> = (0..texts.len()).filter(|&k| !texts[k].is_empty()).collect();
    if non_empty.is_empty() {
        return;
    }

    // 保留上游已判定的特殊类型（如拆出的“标题括注”）
    let mut kinds: Vec<ParaKind> = idx
        .iter()
        .map(|&bi| match &blocks[bi] {
            Block::Para(p) => p.kind,
            _ => ParaKind::Body,
        })
        .collect();
    // 合段式小标题：段首标题句字数与该句所属层级
    let mut leads: Vec<usize> = vec![0; kinds.len()];
    let mut lead_levels: Vec<u8> = vec![2; kinds.len()];

    // 1) 标题：第一个非空段落，且像标题
    let first = non_empty[0];
    let centered_first = match &blocks[idx[first]] {
        Block::Para(p) => p.was_centered,
        _ => false,
    };
    if title_score(&texts[first]) || (centered_first && texts[first].chars().count() <= 80) {
        kinds[first] = ParaKind::Title;
    } else if first_para_title_like(&texts[first]) {
        // 首段较长（含“（2019年…修正）”等括注）时，按文种关键词兜底判定
        kinds[first] = ParaKind::Title;
    }

    // 2) 主送机关：标题之后两段内
    let title_pos = non_empty.iter().position(|&k| k == first).unwrap_or(0);
    for &k in non_empty.iter().skip(title_pos + 1).take(2) {
        if recipient_like(&texts[k]) {
            kinds[k] = ParaKind::Recipient;
            break;
        }
    }

    // 3) 结构标记
    for k in 0..texts.len() {
        let t = texts[k].as_str();
        if t.is_empty() || kinds[k] != ParaKind::Body {
            continue;
        }
        if t.starts_with("附件") {
            kinds[k] = ParaKind::Attachment;
            continue;
        }
        if rules().closing.is_match(t) {
            kinds[k] = ParaKind::Closing;
            continue;
        }
        if rules().source.is_match(t) || (t.starts_with('（') && t.contains("来源")) {
            kinds[k] = ParaKind::SourceNote;
            continue;
        }
        if rules().docnum.is_match(t) {
            kinds[k] = ParaKind::DocNumber;
            continue;
        }
        if rules().chapter.is_match(t) {
            kinds[k] = ParaKind::Chapter;
            continue;
        }
        if let Some(level) = seq_level(t) {
            match seq_shape(t) {
                SeqShape::Heading => {
                    kinds[k] = match level {
                        1 => ParaKind::H1,
                        3 => ParaKind::H3,
                        4 => ParaKind::H4,
                        _ => ParaKind::H2,
                    };
                }
                SeqShape::Inline(n) => {
                    // 标题句与正文同段：整段按正文，段首 n 字用该级标题字体（run 级混排）
                    kinds[k] = ParaKind::Body;
                    leads[k] = n;
                    lead_levels[k] = level;
                }
                SeqShape::Plain => {
                    // 以句末标点收尾的列举项 → 正文
                    kinds[k] = ParaKind::Body;
                }
            }
            continue;
        }
    }

    // 3.6) 排比小标题：连续 3 段以上同族序号、标题句字数接近（差 ≤4），且其中至少一处
    //      “标题句+正文”同段，则整组按合段式小标题处理（段首那一句换小标题字体）。
    {
        let mut i = 0usize;
        while i < non_empty.len() {
            let fam = seq_family(&texts[non_empty[i]]);
            let mut j = i + 1;
            if fam.is_some() {
                while j < non_empty.len() && seq_family(&texts[non_empty[j]]) == fam {
                    j += 1;
                }
            }
            if fam.is_some() && j - i >= 3 {
                let ks: Vec<usize> = non_empty[i..j].to_vec();
                let lens: Vec<usize> = ks.iter().map(|&k| title_sentence_len(&texts[k])).collect();
                let mx = *lens.iter().max().unwrap();
                let mn = *lens.iter().min().unwrap();
                let has_rest = ks
                    .iter()
                    .zip(lens.iter())
                    .any(|(&k, &l)| texts[k].chars().count() > l + 5);
                if mx <= 24 && mx - mn <= 4 && has_rest {
                    for (&k, &l) in ks.iter().zip(lens.iter()) {
                        if kinds[k] == ParaKind::Body && l > 0 {
                            leads[k] = l;
                            lead_levels[k] = seq_level(&texts[k]).unwrap_or(2);
                        }
                    }
                }
            }
            i = if j > i { j } else { i + 1 };
        }
    }

    // 3.5) 附件说明的续行（2.××× / （2）×××）沿上一行附件说明
    for pos in 1..non_empty.len() {
        let (prev, k) = (non_empty[pos - 1], non_empty[pos]);
        if matches!(kinds[k], ParaKind::Body | ParaKind::H3)
            && kinds[prev] == ParaKind::Attachment
            && crate::text::attachment_continuation(&texts[k])
        {
            kinds[k] = ParaKind::Attachment;
        }
    }

    // 4) 落款与日期：机关名后紧跟日期或括注（如“（本文有删减）”）。
    for pos in 0..non_empty.len() {
        let k = non_empty[pos];
        if kinds[k] != ParaKind::Body {
            continue;
        }
        let t = texts[k].as_str();
        if rules().date.is_match(t) {
            kinds[k] = ParaKind::Date;
            continue;
        }
        if !signature_like(t) || t.chars().count() > 24 {
            continue;
        }
        if t.starts_with('（') || t.starts_with('(') {
            continue;
        }
        let mut ok = pos + 1 == non_empty.len();
        for &nk in non_empty.iter().skip(pos + 1).take(2) {
            let nt = texts[nk].as_str();
            if rules().date.is_match(nt) || nt.starts_with('（') || nt.starts_with('(') {
                ok = true;
                break;
            }
        }
        if ok {
            kinds[k] = ParaKind::Signature;
        }
    }

    // 4.5) 附件标题：落款/日期之后，独立的短标题
    let mut after_sig = false;
    for k in 0..texts.len() {
        let t = texts[k].as_str();
        if t.is_empty() {
            continue;
        }
        if matches!(kinds[k], ParaKind::Signature | ParaKind::Date) {
            after_sig = true;
            continue;
        }
        if after_sig && kinds[k] == ParaKind::Body && attachment_title_like(t) {
            kinds[k] = ParaKind::AttachmentTitle;
            after_sig = false;
        }
    }

    // 4.6) 通知正文之后附《办法》《条例》等文本：标题后紧跟章/条，按附件标题处理
    for pos in 0..non_empty.len() {
        let k = non_empty[pos];
        if kinds[k] != ParaKind::Body {
            continue;
        }
        let t = texts[k].as_str();
        if !regulation_title_like(t) {
            continue;
        }
        let mut followed = false;
        for &nk in non_empty.iter().skip(pos + 1).take(2) {
            let nt = texts[nk].as_str();
            if rules().chapter.is_match(nt) || rules().article.is_match(nt) {
                followed = true;
                break;
            }
        }
        if followed {
            kinds[k] = ParaKind::AttachmentTitle;
        }
    }

    // 5) 回写
    for (n, &bi) in idx.iter().enumerate() {
        if let Block::Para(p) = &mut blocks[bi] {
            p.kind = kinds[n];
            p.lead_chars = leads[n];
            p.lead_level = lead_levels[n];
        }
    }

    // 6) 发文字号属于版头，应排在标题之上
    if idx.len() >= 2 {
        let (a, b) = (idx[0], idx[1]);
        let swap = match (&blocks[a], &blocks[b]) {
            (Block::Para(x), Block::Para(y)) => {
                x.kind == ParaKind::Title && y.kind == ParaKind::DocNumber
            }
            _ => false,
        };
        if swap {
            blocks.swap(a, b);
        }
    }
}

/// 法规文本标题（办法、条例、规定等）。
fn regulation_title_like(text: &str) -> bool {
    let t = text.trim();
    let n = t.chars().count();
    if n == 0 || n > 70 {
        return false;
    }
    if t.ends_with('。') || t.ends_with('，') || t.ends_with('：') || t.contains('。') {
        return false;
    }
    const KW: [&str; 9] = [
        "办法", "条例", "规定", "规则", "细则", "规范", "规程", "纲要", "实施意见",
    ];
    KW.iter().any(|k| t.ends_with(k) || t.contains(&format!("《{}", k)) || t.contains(k))
}

/// 附件标题：独立成行、无句末标点、非注释括注。
fn attachment_title_like(text: &str) -> bool {
    let t = text.trim();
    let n = t.chars().count();
    if n == 0 || n > 45 {
        return false;
    }
    if t.starts_with('（') || t.starts_with('(') || t.starts_with("附件") {
        return false;
    }
    if t.ends_with('。') || t.ends_with('，') || t.ends_with('；') || t.ends_with('：') {
        return false;
    }
    if t.contains('：') || t.contains('。') {
        return false;
    }
    !t.contains("本文有删减")
}

/// 从纯文本构造文档模型：每行一段，可选智能合并硬换行。
pub fn blocks_from_text(raw: &str, merge_lines: bool, normalize: bool) -> Vec<Block> {
    let lines: Vec<String> = raw
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .split('\n')
        .map(|s| s.trim().to_string())
        .collect();
    let mut items: Vec<String> = if merge_lines {
        crate::text::merge_hard_breaks(&lines)
    } else {
        lines.into_iter().filter(|s| !s.is_empty()).collect()
    };
    if normalize {
        items = items
            .into_iter()
            .map(|s| crate::text::normalize_numbering(&crate::text::normalize_punct(&s)))
            .collect();
    }
    items
        .into_iter()
        .filter(|s| !s.trim().is_empty())
        .map(|text| {
            Block::Para(Para {
                kind: ParaKind::Body,
                text,
                was_centered: false,
                lead_chars: 0,
                lead_level: 2,
            })
        })
        .collect()
}
