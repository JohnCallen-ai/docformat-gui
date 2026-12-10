//! 网页正文抓取与结构化（政府门户优先）。

use crate::model::{Block, Para, ParaKind, Table};
use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use std::io::Read;
use std::sync::OnceLock;

pub struct WebDoc {
    pub title: String,
    pub blocks: Vec<Block>,
    pub source_url: String,
}

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";

fn decode(bytes: &[u8], content_type: &str) -> String {
    let mut charset = String::new();
    if let Some(pos) = content_type.to_lowercase().find("charset=") {
        let rest = &content_type[pos + 8..];
        charset = rest
            .split([';', ' '])
            .next()
            .unwrap_or("")
            .trim_matches('"')
            .to_string();
    }
    if charset.is_empty() {
        let head_len = bytes.len().min(4096);
        let head = String::from_utf8_lossy(&bytes[..head_len]).to_lowercase();
        if let Some(idx) = head.find("charset=") {
            let rest = &head[idx + 8..];
            let cs: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            charset = cs;
        }
    }
    let enc = if charset.is_empty() {
        if std::str::from_utf8(bytes).is_ok() {
            encoding_rs::UTF_8
        } else {
            encoding_rs::GB18030
        }
    } else {
        encoding_rs::Encoding::for_label(charset.as_bytes()).unwrap_or(encoding_rs::UTF_8)
    };
    let (text, _, _) = enc.decode(bytes);
    text.into_owned()
}

pub fn fetch(url: &str) -> Result<WebDoc, String> {
    let url = url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("请输入以 http:// 或 https:// 开头的网址".into());
    }
    let tls = ureq::native_tls::TlsConnector::new().map_err(|e| format!("初始化 TLS 失败：{e}"))?;
    let agent = ureq::AgentBuilder::new()
        .user_agent(UA)
        .timeout(std::time::Duration::from_secs(30))
        .tls_connector(std::sync::Arc::new(tls))
        .build();
    let resp = agent
        .get(url)
        .set("Accept", "text/html,application/xhtml+xml,*/*")
        .set("Accept-Language", "zh-CN,zh;q=0.9")
        .call()
        .map_err(|e| format!("请求失败：{e}"))?;
    let ct = resp.header("content-type").unwrap_or("").to_string();
    let mut bytes = Vec::new();
    resp.into_reader()
        .take(12 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("读取响应失败：{e}"))?;
    let html = decode(&bytes, &ct);
    let (title, blocks) = extract(&html)?;
    Ok(WebDoc {
        title,
        blocks,
        source_url: url.to_string(),
    })
}

fn clean_pre() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?is)<script[^>]*>.*?</script>|<style[^>]*>.*?</style>|<noscript[^>]*>.*?</noscript>|<iframe[^>]*>.*?</iframe>|<svg[^>]*>.*?</svg>",
        )
        .unwrap()
    })
}

fn tag_strip() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)<[^>]+>").unwrap())
}

fn index_noise() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\d{6}/\d{4}-\d{5}(-\d+)?$").unwrap())
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

fn noise_line(line: &str) -> bool {
    let t = line.trim();
    let dense = squash(t);
    if dense.chars().count() <= 2 {
        return true;
    }
    let prefixes = [
        "来源", "责任编辑", "编辑", "发布时间", "浏览次数", "字号", "打印", "分享", "扫一扫",
        "返回顶部", "上一篇", "下一篇", "相关链接", "网站地图", "版权", "主办", "承办", "ICP备",
        "公安备案", "点击量", "阅读量", "字体", "收藏", "关闭", "首页", "当前位置", "浏览",
        "索引号", "主题分类", "发文机关", "成文日期", "发文字号", "发布日期", "标题", "主题词",
        "扫二维码", "使用微信", "下载", "附件下载", "政策咨询", "政务服务",
    ];
    if prefixes.iter().any(|p| dense.starts_with(p)) {
        return true;
    }
    if index_noise().is_match(&dense) {
        return true;
    }
    if dense.contains('>') && dense.contains("政策") && dense.chars().count() < 40 {
        return true;
    }
    if dense
        .chars()
        .all(|c| c.is_ascii_digit() || "年月日时分:/.-— ".contains(c))
    {
        return true;
    }
    false
}

fn text_of(el: ElementRef) -> String {
    let raw: String = el.text().collect::<Vec<_>>().join("");
    let cut = tag_strip().replace(&raw, "");
    html_unescape(&cut)
        .replace('\u{3000}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn html_unescape(s: &str) -> String {
    let mut out = s.to_string();
    for (a, b) in [
        ("&nbsp;", " "),
        ("&amp;", "&"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&ldquo;", "“"),
        ("&rdquo;", "”"),
        ("&mdash;", "—"),
        ("&hellip;", "…"),
        ("&middot;", "·"),
    ] {
        out = out.replace(a, b);
    }
    out
}

fn candidate_selectors() -> Vec<(&'static str, Selector)> {
    let list = [
        "div#UCAP-CONTENT",
        "div#zoom",
        "div.pages_content",
        "div.trs_editor",
        "div.TRS_Editor",
        "div.trs_editor_view",
        "div#barrierfree_container",
        "div.content",
        "div#content",
        "div.article-content",
        "div.article",
        "div.detail",
        "div#detail",
        "div.view",
        "div.main-content",
        "article",
        "div#mainText",
        "div.zoom",
    ];
    list.iter()
        .filter_map(|s| Selector::parse(s).ok().map(|sel| (*s, sel)))
        .collect()
}

fn link_selector() -> &'static Selector {
    static S: OnceLock<Selector> = OnceLock::new();
    S.get_or_init(|| Selector::parse("a").unwrap())
}

fn p_selector() -> &'static Selector {
    static S: OnceLock<Selector> = OnceLock::new();
    S.get_or_init(|| Selector::parse("p").unwrap())
}

fn div_selector() -> &'static Selector {
    static S: OnceLock<Selector> = OnceLock::new();
    S.get_or_init(|| Selector::parse("div").unwrap())
}

const SKIP_CLASS_HINTS: [&str; 12] = [
    "share",
    "crumb",
    "position",
    "breadcrumb",
    "mxxgk",
    "pctoubukuang",
    "related",
    "footer",
    "header",
    "sidebar",
    "tools",
    "nav",
];

fn should_skip(el: &ElementRef) -> bool {
    let class = el.value().attr("class").unwrap_or("").to_lowercase();
    let id = el.value().attr("id").unwrap_or("").to_lowercase();
    let hit = |s: &str| SKIP_CLASS_HINTS.iter().any(|h| s.contains(h));
    hit(&class) || hit(&id)
}

/// 递归统计有效正文字数（跳过导航、分享、信息公开元数据等容器）。
fn useful_text_len(node: ego_tree::NodeRef<scraper::node::Node>) -> usize {
    match node.value() {
        scraper::node::Node::Text(t) => t.text.chars().filter(|c| !c.is_whitespace()).count(),
        scraper::node::Node::Element(_) => {
            let mut n = 0usize;
            for child in node.children() {
                if let Some(el) = ElementRef::wrap(child) {
                    if should_skip(&el) {
                        continue;
                    }
                }
                n += useful_text_len(child);
            }
            n
        }
        _ => 0,
    }
}

fn link_text_len(el: ElementRef) -> usize {
    el.select(link_selector())
        .map(|a| a.text().collect::<Vec<_>>().join("").chars().count())
        .sum()
}

fn paragraph_chars(el: ElementRef) -> usize {
    el.select(p_selector())
        .map(|p| text_of(p).chars().count())
        .sum()
}

/// 返回 (标题, 块列表)
fn extract(html: &str) -> Result<(String, Vec<Block>), String> {
    let stripped = clean_pre().replace_all(html, "");
    let doc = Html::parse_document(&stripped);
    let debug = std::env::var("DOCFMT_DEBUG").is_ok();

    // ---- 标题 ----
    let mut title = String::new();
    for sel in ["h1", "div.article-title", "div#title", "div.title"] {
        if let Ok(s) = Selector::parse(sel) {
            for el in doc.select(&s) {
                let t = text_of(el);
                if !t.is_empty() && t.chars().count() <= 120 && !noise_line(&t) {
                    title = t;
                    break;
                }
            }
            if !title.is_empty() {
                break;
            }
        }
    }
    if title.is_empty() {
        if let Ok(s) = Selector::parse("title") {
            if let Some(el) = doc.select(&s).next() {
                let t = text_of(el);
                title = t
                    .split(['_', '|', '—'])
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_string();
            }
        }
    }

    // ---- 正文容器：模板选择器 + 全 div 密度评分 ----
    let mut best: Option<ElementRef> = None;
    let mut best_score: f32 = 0.0;
    for (name, sel) in candidate_selectors() {
        for el in doc.select(&sel) {
            let len = useful_text_len(*el) as f32;
            let links = link_text_len(el) as f32;
            let score = len - links * 1.2 + paragraph_chars(el) as f32 * 0.15;
            if debug {
                eprintln!("[cand] {name} useful={len} score={score}");
            }
            if score > best_score {
                best_score = score;
                best = Some(el);
            }
        }
    }
    for el in doc.select(div_selector()) {
        let len = useful_text_len(*el) as f32;
        let links = link_text_len(el) as f32;
        let score = len - links * 1.2 + paragraph_chars(el) as f32 * 0.15;
        if score > best_score && len >= 120.0 {
            best_score = score;
            best = Some(el);
        }
    }

    let mut container = best.ok_or_else(|| {
        "未能定位正文区域（可能被反爬页或登录页拦截）。可改用「粘贴正文」方式排版。".to_string()
    })?;

    // 向下收敛到真正承载正文的内层容器
    loop {
        let parent_len = useful_text_len(*container);
        if parent_len == 0 {
            break;
        }
        let mut inner: Option<ElementRef> = None;
        for el in container.select(div_selector()) {
            let l = useful_text_len(*el);
            if l > 0 && l < parent_len && (l as f32) >= parent_len as f32 * 0.9 {
                inner = Some(el);
                break;
            }
        }
        match inner {
            Some(el) => container = el,
            None => break,
        }
    }
    if debug {
        eprintln!(
            "[debug] container useful={} text={}",
            useful_text_len(*container),
            text_of(container).chars().count()
        );
    }

    // ---- 正文块 ----
    let inner_html = container.inner_html();
    let frag = Html::parse_fragment(&inner_html);
    let mut blocks: Vec<Block> = Vec::new();
    for node in frag.root_element().children() {
        collect_node(node, &mut blocks);
    }

    if blocks.is_empty() {
        let with_breaks = Regex::new(r"(?i)<br\s*/?>|</p>|</div>|</h\d>")
            .unwrap()
            .replace_all(&inner_html, "\n")
            .to_string();
        let plain = html_unescape(&tag_strip().replace_all(&with_breaks, ""));
        for line in plain.split('\n') {
            let t = line.trim();
            if !noise_line(t) {
                blocks.push(Block::Para(Para {
                    kind: ParaKind::Body,
                    text: t.to_string(),
                    was_centered: false,
                    lead_chars: 0,
                    lead_level: 2,
                }));
            }
        }
    }

    merge_title_blocks(&mut blocks, &title);
    ensure_title_block(&mut blocks, &title);
    dedupe_blocks(&mut blocks);

    blocks.retain(|b| match b {
        Block::Para(p) => !noise_line(&p.text),
        Block::Table(t) => !t.is_empty(),
    });

    let chars: usize = blocks
        .iter()
        .map(|b| match b {
            Block::Para(p) => p.text.chars().count(),
            Block::Table(t) => t.rows.iter().flatten().map(|c| c.chars().count()).sum(),
        })
        .sum();
    if chars < 80 {
        return Err(format!(
            "抽到的正文过短（{chars} 字），可能不是文章正文页。可改用「粘贴正文」方式排版。"
        ));
    }
    Ok((title, blocks))
}

/// 网站常把标题拆成多个 <p>，按已知标题做前缀合并。
fn merge_title_blocks(blocks: &mut Vec<Block>, title: &str) {
    let want: Vec<char> = squash(title).chars().collect();
    if want.is_empty() {
        return;
    }
    let mut acc: Vec<char> = Vec::new();
    let mut k = 0usize;
    while k < blocks.len() {
        let seg = match &blocks[k] {
            Block::Para(p) => squash(&p.text).chars().collect::<Vec<char>>(),
            Block::Table(_) => break,
        };
        if seg.is_empty() {
            k += 1;
            continue;
        }
        if acc.len() + seg.len() > want.len() {
            break;
        }
        acc.extend(seg.iter().copied());
        if acc == want {
            if let Block::Para(p) = &mut blocks[0] {
                p.text = title.trim().to_string();
                p.was_centered = true;
            }
            blocks.drain(1..=k);
            return;
        }
        if !want.starts_with(&acc) {
            return;
        }
        k += 1;
    }
}

/// 网页正文常不含标题节点，标题只出现在 <title>/<h1> 里；缺失时补一条标题。
fn ensure_title_block(blocks: &mut Vec<Block>, title: &str) {
    let t = squash(title);
    if t.is_empty() || t.chars().count() > 160 {
        return;
    }
    if let Some(Block::Para(p)) = blocks.first() {
        let head: String = t.chars().take(6).collect();
        if squash(&p.text).contains(&head) {
            return;
        }
    }
    blocks.insert(
        0,
        Block::Para(Para {
            kind: ParaKind::Title,
            text: title.trim().to_string(),
            was_centered: true,
            lead_chars: 0,
            lead_level: 2,
        }),
    );
}

fn block_key(b: &Block) -> String {
    match b {
        Block::Para(p) => squash(&p.text),
        Block::Table(t) => t.rows.iter().flatten().map(|c| squash(c)).collect(),
    }
}

/// 部分页面把正文重复渲染两遍（PC 版 + 附件预览），去掉后半段完全相同的副本。
fn dedupe_blocks(blocks: &mut Vec<Block>) {
    let n = blocks.len();
    if n < 8 {
        return;
    }
    for half in (4..=n / 2).rev() {
        if block_key(&blocks[0]) != block_key(&blocks[half]) {
            continue;
        }
        let head: Vec<String> = blocks[..half].iter().map(block_key).collect();
        let tail: Vec<String> = blocks[half..half * 2].iter().map(block_key).collect();
        if head == tail {
            blocks.truncate(half);
            return;
        }
    }
}

fn parse_table(el: ElementRef) -> Option<Table> {
    let tr_sel = Selector::parse("tr").ok()?;
    let cell_sel = Selector::parse("td, th").ok()?;
    let mut rows: Vec<Vec<String>> = Vec::new();
    for tr in el.select(&tr_sel) {
        let mut cells: Vec<String> = Vec::new();
        for td in tr.select(&cell_sel) {
            cells.push(text_of(td));
        }
        if !cells.is_empty() {
            rows.push(cells);
        }
    }
    if rows.is_empty() {
        None
    } else {
        Some(Table { rows })
    }
}

/// 版面表格（用于排版而非数据）应继续向内取正文。
fn is_layout_table(el: ElementRef) -> bool {
    if el.select(p_selector()).count() >= 2 {
        return true;
    }
    if let Ok(tr_sel) = Selector::parse("tr") {
        for tr in el.select(&tr_sel) {
            if text_of(tr).chars().count() > 120 {
                return true;
            }
        }
    }
    let tr_sel = Selector::parse("tr").unwrap();
    let cell_sel = Selector::parse("td, th").unwrap();
    let rows = el.select(&tr_sel).count();
    let cols = el
        .select(&tr_sel)
        .next()
        .map(|tr| tr.select(&cell_sel).count())
        .unwrap_or(0);
    rows <= 1 || cols <= 1
}

fn collect_node(node: ego_tree::NodeRef<scraper::node::Node>, blocks: &mut Vec<Block>) {
    match node.value() {
        scraper::node::Node::Element(e) => {
            let name = e.name();
            let wrap = ElementRef::wrap(node);
            if let Some(el) = wrap {
                if should_skip(&el) {
                    return;
                }
            }
            match name {
                "table" => {
                    if let Some(el) = wrap {
                        if is_layout_table(el) {
                            for child in node.children() {
                                collect_node(child, blocks);
                            }
                        } else if let Some(t) = parse_table(el) {
                            blocks.push(Block::Table(t));
                        }
                    }
                    return;
                }
                "p" | "h1" | "h2" | "h3" | "h4" | "li" => {
                    if let Some(el) = wrap {
                        let t = text_of(el);
                        if !noise_line(&t) {
                            blocks.push(Block::Para(Para {
                                kind: ParaKind::Body,
                                text: t,
                                was_centered: false,
                                lead_chars: 0,
                                lead_level: 2,
                            }));
                        }
                    }
                    return;
                }
                _ => {}
            }
            for child in node.children() {
                collect_node(child, blocks);
            }
        }
        scraper::node::Node::Text(t) => {
            let s = t.text.trim();
            if s.is_empty() {
                return;
            }
            let txt = html_unescape(s);
            if noise_line(&txt) {
                return;
            }
            if let Some(Block::Para(last)) = blocks.last_mut() {
                if !last.text.is_empty() && !last.text.ends_with('。') {
                    last.text.push_str(&txt);
                    return;
                }
            }
            blocks.push(Block::Para(Para {
                kind: ParaKind::Body,
                text: txt,
                was_centered: false,
                lead_chars: 0,
                lead_level: 2,
            }));
        }
        _ => {
            for child in node.children() {
                collect_node(child, blocks);
            }
        }
    }
}
