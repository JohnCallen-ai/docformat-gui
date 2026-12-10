//! 从「已排好版」的样本文件反向提取排版参数（格式预设）。

use crate::docx::ParaSample;
use crate::model::{Block, ParaKind};
use crate::spec::{Align, FormatSpec, PageSpec, TypeFmt};
use std::collections::HashMap;

fn mode_of<T: std::hash::Hash + Eq + Clone>(items: &mut Vec<T>) -> Option<T> {
    if items.is_empty() {
        return None;
    }
    let mut counts: HashMap<T, usize> = HashMap::new();
    for it in items.iter() {
        *counts.entry(it.clone()).or_insert(0) += 1;
    }
    counts
        .into_iter()
        .max_by_key(|(_, c)| *c)
        .map(|(v, _)| v)
}

fn f32_key(v: f32) -> i32 {
    (v * 10.0).round() as i32
}

pub fn spec_from_sample(
    samples: &[ParaSample],
    blocks: &[Block],
    page: Option<PageSpec>,
    base: &FormatSpec,
) -> (FormatSpec, String) {
    let mut spec = base.clone();
    spec.name = base.name.clone();
    if let Some(p) = page {
        spec.page.width_mm = p.width_mm;
        spec.page.height_mm = p.height_mm;
        spec.page.top = p.top;
        spec.page.bottom = p.bottom;
        spec.page.left = p.left;
        spec.page.right = p.right;
        spec.page.landscape = p.landscape;
    }

    // 样本与段落一一对应（都按段落顺序生成）
    let para_kinds: Vec<ParaKind> = blocks
        .iter()
        .filter_map(|b| match b {
            Block::Para(p) => Some(p.kind),
            _ => None,
        })
        .collect();

    let mut notes: Vec<String> = Vec::new();
    let mut by_kind: HashMap<ParaKind, Vec<&ParaSample>> = HashMap::new();
    for (i, s) in samples.iter().enumerate() {
        if let Some(k) = para_kinds.get(i) {
            by_kind.entry(*k).or_default().push(s);
        }
    }

    for kind in ParaKind::EDITABLE {
        let Some(list) = by_kind.get(&kind) else { continue };
        if list.is_empty() {
            continue;
        }
        let mut fonts: Vec<String> = list.iter().filter_map(|s| s.font_cn.clone()).collect();
        let mut sizes: Vec<i32> = list
            .iter()
            .filter_map(|s| s.size.map(f32_key))
            .collect();
        let mut aligns: Vec<Align> = list.iter().filter_map(|s| s.align).collect();
        let mut indents: Vec<i32> = list
            .iter()
            .filter_map(|s| s.indent_chars.map(f32_key))
            .collect();
        let mut lines: Vec<i32> = list
            .iter()
            .filter_map(|s| s.line_spacing.map(f32_key))
            .collect();
        let bold_ratio = list.iter().filter(|s| s.bold).count() as f32 / list.len() as f32;

        let fmt: &mut TypeFmt = spec.type_fmt_mut(kind);
        let _ = list.len();
        if let Some(f) = mode_of(&mut fonts) {
            fmt.font_cn = f;
        }
        if let Some(sz) = mode_of(&mut sizes) {
            fmt.size = sz as f32 / 10.0;
        }
        if let Some(a) = mode_of(&mut aligns) {
            fmt.align = a;
        }
        if let Some(i) = mode_of(&mut indents) {
            fmt.indent_chars = i as f32 / 10.0;
        }
        if let Some(l) = mode_of(&mut lines) {
            let pt = l as f32 / 10.0;
            if pt > 1.5 {
                fmt.line_spacing = Some(pt);
            }
        }
        fmt.bold = bold_ratio > 0.6;
        notes.push(format!("{}×{}", kind.label(), list.len()));
    }

    (spec, notes.join("、"))
}
