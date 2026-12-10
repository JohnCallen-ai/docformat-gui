//! 纯文本层面的规范化：标点、序号、字宽。

use regex::Regex;
use std::sync::OnceLock;

pub fn is_wide(c: char) -> bool {
    matches!(
        c as u32,
        0x1100..=0x115F
            | 0x2E80..=0x303E
            | 0x3041..=0x33FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xA000..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE4F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1F9FF
            | 0x20000..=0x2FA1F
    )
    || c == '“'
    || c == '”'
    || c == '‘'
    || c == '’'
    || c == '…'
    || c == '—'
}

pub fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0x20000..=0x2FA1F)
}

/// 估算字宽（磅）。全角按字号，半角按 0.5 字号。
pub fn char_w(c: char, size: f32) -> f32 {
    if c == '\t' {
        size * 2.0
    } else if is_wide(c) {
        size
    } else {
        size * 0.5
    }
}

pub fn text_w(s: &str, size: f32) -> f32 {
    s.chars().map(|c| char_w(c, size)).sum()
}

fn prev_char(cs: &[char], i: usize) -> Option<char> {
    if i == 0 {
        None
    } else {
        Some(cs[i - 1])
    }
}

fn next_char(cs: &[char], i: usize) -> Option<char> {
    cs.get(i + 1).copied()
}

fn is_cjk_ctx(c: Option<char>) -> bool {
    matches!(c, Some(ch) if is_cjk(ch) || is_wide(ch) && ch != ' ')
}

/// 标点规范化：英文标点按中文语境转为全角，省略号、破折号统一。
/// 章/编/部标题统一为“第十一章　章名”“第一编　总则”，序号与名称之间一个全角空格。
pub fn fix_chapter_heading(input: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"^(第[〇零一二三四五六七八九十百千0-9]{1,8}[章编部篇卷])(?:[ 　　]*)(.*)$").unwrap()
    });
    let Some(c) = re.captures(input) else {
        return input.to_string();
    };
    let head = c.get(1).map(|m| m.as_str()).unwrap_or("");
    let rest: Vec<char> = c
        .get(2)
        .map(|m| m.as_str())
        .unwrap_or("")
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .collect();
    if rest.is_empty() {
        return head.to_string();
    }

    let rest_s: String = rest.into_iter().collect();
    format!("{head}　{rest_s}")
}

/// 条文“第X条”与条文之间统一用一个全角空格。
pub fn fix_article_prefix(input: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"^(第[〇零一二三四五六七八九十百千0-9]{1,8}条(?:之[一二三四五六七八九十]{1,2})?)(?:[ 　　]*)(.*)$")
            .unwrap()
    });
    if let Some(c) = re.captures(input) {
        let head = c.get(1).map(|m| m.as_str()).unwrap_or("");
        let rest = c.get(2).map(|m| m.as_str()).unwrap_or("");
        if rest.is_empty() {
            return head.to_string();
        }
        return format!("{head}　{rest}");
    }
    input.to_string()
}

pub fn normalize_punct(input: &str) -> String {
    if input.is_empty() {
        return String::new();
    }
    let cs: Vec<char> = input.chars().collect();
    let mut out: Vec<char> = Vec::with_capacity(cs.len());
    let mut i = 0usize;
    let mut dq_open = true;
    let mut sq_open = true;
    while i < cs.len() {
        let c = cs[i];
        match c {
            '.' => {
                // 连续句点 → 省略号
                let mut j = i;
                while j < cs.len() && cs[j] == '.' {
                    j += 1;
                }
                if j - i >= 2 {
                    out.push('…');
                    out.push('…');
                    i = j;
                    continue;
                }
                let prev = prev_char(&cs, i);
                let next = next_char(&cs, i);
                if prev.map(is_cjk).unwrap_or(false)
                    && !matches!(next, Some(n) if n.is_ascii_digit() || n == '.' || n == ' ')
                {
                    out.push('。');
                } else {
                    out.push('.');
                }
            }
            '-' | '―' => {
                let mut j = i;
                while j < cs.len() && (cs[j] == '-' || cs[j] == '―') {
                    j += 1;
                }
                let prev = prev_char(&cs, i);
                let next = cs.get(j).copied();
                if j - i >= 2 || (prev.map(is_cjk).unwrap_or(false) && next.map(is_cjk).unwrap_or(false)) {
                    out.push('—');
                    out.push('—');
                } else {
                    out.push('-');
                }
                i = j;
                continue;
            }
            ',' => {
                let prev = prev_char(&cs, i);
                let next = next_char(&cs, i);
                if is_cjk_ctx(prev) || is_cjk_ctx(next) {
                    out.push('，');
                } else {
                    out.push(',');
                }
            }
            ';' => {
                if is_cjk_ctx(prev_char(&cs, i)) || is_cjk_ctx(next_char(&cs, i)) {
                    out.push('；');
                } else {
                    out.push(';');
                }
            }
            ':' => {
                let prev = prev_char(&cs, i);
                let next = next_char(&cs, i);
                if prev.map(|p| p.is_ascii_digit()).unwrap_or(false) {
                    out.push(':'); // 时间 10:30
                } else if is_cjk_ctx(prev) || is_cjk_ctx(next) {
                    out.push('：');
                } else {
                    out.push(':');
                }
            }
            '?' => {
                if is_cjk_ctx(prev_char(&cs, i)) {
                    out.push('？');
                } else {
                    out.push('?');
                }
            }
            '!' => {
                if is_cjk_ctx(prev_char(&cs, i)) {
                    out.push('！');
                } else {
                    out.push('!');
                }
            }
            '(' => {
                if is_cjk_ctx(next_char(&cs, i)) {
                    out.push('（');
                } else {
                    out.push('(');
                }
            }
            ')' => {
                if is_cjk_ctx(prev_char(&cs, i)) {
                    out.push('）');
                } else {
                    out.push(')');
                }
            }
            '"' => {
                if dq_open {
                    out.push('“');
                } else {
                    out.push('”');
                }
                dq_open = !dq_open;
            }
            '\'' => {
                if sq_open {
                    out.push('‘');
                } else {
                    out.push('’');
                }
                sq_open = !sq_open;
            }
            ' ' | '\u{3000}' => {
                // 删除标点前后的多余空格，正文中间压缩为一个半角空格
                let next = next_char(&cs, i);
                if matches!(next, Some(n) if is_cjk(n) || "，。、；：？！）】》”’".contains(n)) {
                    i += 1;
                    continue;
                }
                if matches!(
                    out.last().copied(),
                    Some(p) if is_cjk(p) || "，。、；：？！（【《“‘".contains(p)
                ) {
                    i += 1;
                    continue;
                }
                if !matches!(out.last().copied(), Some(' ')) {
                    out.push(' ');
                }
            }
            '．' => out.push('.'),
            '。' => {
                // 连续句号压缩
                if out.last().copied() != Some('。') {
                    out.push('。');
                }
            }
            _ => out.push(c),
        }
        i += 1;
    }
    // 去掉句首句尾空白
    let s: String = out.into_iter().collect();
    s.trim().to_string()
}

fn re_arabic_paren() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[（(]\s*(\d{1,2})\s*[）)]").unwrap())
}
fn re_arabic_marker() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(\d{1,2})\s*[、,．.．)）]").unwrap())
}
fn re_cn_marker() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^([一二三四五六七八九十百]{1,6})\s*[、,．.．]").unwrap())
}
fn re_cn_paren() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[（(]\s*([一二三四五六七八九十百]{1,6})\s*[）)]").unwrap())
}

/// 序号规范化：阿拉伯序号统一为「1.」，中文序号统一为「一、」「（一）」。
pub fn normalize_numbering(input: &str) -> String {
    let t = input.trim_start_matches([' ', '\u{3000}']);
    if let Some(caps) = re_arabic_paren().captures(t) {
        let n = &caps[1];
        let rest = &t[caps.get(0).unwrap().end()..];
        return format!("（{n}）{}", rest.trim_start());
    }
    if let Some(caps) = re_cn_paren().captures(t) {
        let n = &caps[1];
        let rest = &t[caps.get(0).unwrap().end()..];
        return format!("（{n}）{}", rest.trim_start());
    }
    if let Some(caps) = re_arabic_marker().captures(t) {
        let n = &caps[1];
        let rest = &t[caps.get(0).unwrap().end()..];
        return format!("{n}.{}", rest.trim_start());
    }
    if let Some(caps) = re_cn_marker().captures(t) {
        let n = &caps[1];
        let rest = &t[caps.get(0).unwrap().end()..];
        return format!("{n}、{}", rest.trim_start());
    }
    t.to_string()
}

/// 处理从 PDF / 网页复制来的硬换行：上一行没有句末标点时并入下一行。
pub fn merge_hard_breaks(lines: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut buf = String::new();
    let ends_sentence = |s: &str| {
        s.chars()
            .last()
            .map(|c| "。！？；：…”’」』】".contains(c))
            .unwrap_or(false)
    };
    let starts_block = |s: &str| {
        re_arabic_marker().is_match(s)
            || re_cn_marker().is_match(s)
            || re_cn_paren().is_match(s)
            || re_arabic_paren().is_match(s)
            || s.starts_with("第")
            || s.starts_with("附件")
            || s.starts_with("主题词")
    };
    for line in lines {
        let t = line.trim();
        if t.is_empty() {
            if !buf.is_empty() {
                out.push(std::mem::take(&mut buf));
            }
            continue;
        }
        if buf.is_empty() {
            buf.push_str(t);
        } else if ends_sentence(&buf) || starts_block(t) || buf.chars().count() < 10 {
            out.push(std::mem::take(&mut buf));
            buf.push_str(t);
        } else {
            // 中英文之间拼接不加空格
            buf.push_str(t);
        }
    }
    if !buf.is_empty() {
        out.push(buf);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn punct_basic() {
        assert_eq!(normalize_punct("这是,一个(测试)!"), "这是，一个（测试）！");
        assert_eq!(normalize_punct("等等...结束."), "等等……结束。");
        assert_eq!(normalize_punct("他说:\"好\""), "他说：“好”");
        assert_eq!(normalize_punct("比例 3.5% 和 A,B"), "比例 3.5% 和 A,B");
    }

    #[test]
    fn numbering_basic() {
        assert_eq!(normalize_numbering("1、总体要求"), "1.总体要求");
        assert_eq!(normalize_numbering("(一)指导思想"), "（一）指导思想");
        assert_eq!(normalize_numbering("（2）具体措施"), "（2）具体措施");
        assert_eq!(normalize_numbering("三.工作目标"), "三、工作目标");
    }
}

/// 拆出标题末尾的法规括注，如“（2019年4月12日…修正）”。
/// 返回（标题主体, 括注）。仅在括注以四位年份开头时拆分。
pub fn split_title_note(text: &str) -> Option<(String, String)> {
    let t = text.trim();
    let cs: Vec<char> = t.chars().collect();
    if cs.len() < 12 {
        return None;
    }
    let mut start: Option<usize> = None;
    for i in 0..cs.len().saturating_sub(6) {
        if cs[i] == '（' && cs.get(i + 5) == Some(&'年') {
            if cs[i + 1..i + 5].iter().all(|c| c.is_ascii_digit()) {
                start = Some(i);
                break;
            }
        }
    }
    let s = start?;
    if s == 0 {
        return None;
    }
    let tail: String = cs[s..].iter().collect();
    if !tail.ends_with('）') || tail.chars().count() < 10 {
        return None;
    }
    let head: String = cs[..s].iter().collect();
    Some((head.trim().to_string(), tail.trim().to_string()))
}

/// 附件说明的续行：形如“2.名称”“（2）名称”，需与首行“1.”对齐。
pub fn attachment_continuation(text: &str) -> bool {
    let t = text.trim_start();
    let cs: Vec<char> = t.chars().collect();
    if cs.len() >= 3 && cs[0].is_ascii_digit() {
        let mut i = 0;
        while i < cs.len() && cs[i].is_ascii_digit() {
            i += 1;
        }
        if i < cs.len() && matches!(cs[i], '.' | '．' | '、' | ')' | '）') {
            return true;
        }
    }
    if cs.len() >= 4 && (cs[0] == '（' || cs[0] == '(') {
        let mut i = 1;
        while i < cs.len() && cs[i].is_ascii_digit() {
            i += 1;
        }
        if i > 1 && i < cs.len() && (cs[i] == '）' || cs[i] == ')') {
            return true;
        }
    }
    false
}
