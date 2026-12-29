//! Semantic HTML-to-block AST parser for ReadWise chapters.
//!
//! Converts `readwise-core` sanitized chapter HTML (with `<ruby>word\u{E000}gloss</ruby>`,
//! `<mark>text\u{E001}color</mark>`, `<reader_math m="...">`, `<readeralignon>`, headings,
//! blockquotes, tables, code blocks, images, links, bold/italic/code spans) into clean typed
//! blocks while keeping exact `rendered_text` byte offsets for highlights, search & context.

use std::collections::HashMap;
use std::sync::Arc;

use readwise_core::books::{AnchoredNote, Highlight};
use readwise_core::books::epub_meta::{TocEntry, code_block_text, split_blocks};
use readwise_core::vocab::annotate::{
    MARK_SEP, RUBY_SEP, annotate_html, flatten_lists, inject_colored_marks, rendered_text,
};
use readwise_core::vocab::lemma::{lemmatize, normalize_token};

#[derive(Clone, Debug, PartialEq)]
pub struct ReaderBlock {
    pub index: usize,
    pub kind: BlockKind,
    /// Canonical UTF-8 rendered plain text matching `readwise_core::vocab::annotate::rendered_text`.
    pub plain_text: String,
    /// Optional TOC / fragment anchors declared in this block (`id` or `name`).
    pub anchors: Vec<String>,
    /// Centered caption flag (`<readeralignon>`).
    pub centered: bool,
    /// True when this block is the continued tail of a paragraph split across a column/page break.
    pub continuation: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BlockKind {
    Heading {
        level: u8,
        inlines: Vec<InlineNode>,
    },
    Paragraph {
        inlines: Vec<InlineNode>,
    },
    Blockquote {
        inlines: Vec<InlineNode>,
    },
    CodeBlock {
        code: String,
        language: Option<String>,
        /// Full original source code when a tall listing is paginated across multiple spreads,
        /// so clicking Copy on any page copies the complete block.
        full_code: Option<Arc<str>>,
        /// 1-based `(part, total)` indicator for paginated multi-page code listings.
        part: Option<(usize, usize)>,
    },
    Table {
        rows: Vec<TableRowData>,
    },
    Image {
        src: String,
        alt: String,
    },
    HorizontalRule,
    /// PDF vector diagram figure projected by `readwise-math`.
    MathFigure {
        key: String,
        png_bytes: Arc<Vec<u8>>,
        width: u32,
        height: u32,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct TableRowData {
    pub cells: Vec<TableCellData>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TableCellData {
    pub is_header: bool,
    pub inlines: Vec<InlineNode>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InlineStyle {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub highlight: Option<String>,
    pub link: Option<String>,
    /// Anchored margin-dash notes covering this inline span: `(note_id, color)`.
    /// Rendered purely on hover / active inspection so reading prose stays clean at rest.
    pub note_anchors: Vec<(String, String)>,
}

impl Default for InlineStyle {
    fn default() -> Self {
        Self {
            bold: false,
            italic: false,
            code: false,
            highlight: None,
            link: None,
            note_anchors: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum InlineNode {
    Text {
        text: String,
        style: InlineStyle,
        /// Byte offset inside `ReaderBlock::plain_text`.
        byte_offset: usize,
    },
    Ruby {
        word: String,
        lemma: String,
        gloss: String,
        style: InlineStyle,
        byte_offset: usize,
    },
    InlineImage {
        src: String,
        alt: String,
    },
    MathFormula {
        svg: String,
        width_em: f32,
        height_em: f32,
        display: bool,
        copy_text: String,
    },
    LineBreak,
}

/// Optional map from `<reader_math m="key">` keys to projected formulas/figures.
#[derive(Clone, Default)]
pub struct MathAssets {
    pub formulas: HashMap<String, (String, f32, f32, bool, String)>,
    pub figures: HashMap<String, (Arc<Vec<u8>>, u32, u32)>,
}

/// Build structured `ReaderBlock`s for a chapter from raw sanitized chapter HTML.
pub fn parse_chapter_blocks(
    raw_html: &str,
    glosses: &HashMap<String, String>,
    known: &std::collections::HashSet<String>,
    gloss_enabled: bool,
    highlights: &[Highlight],
    math_assets: &MathAssets,
) -> Vec<ReaderBlock> {
    parse_chapter_blocks_with_notes(
        raw_html,
        glosses,
        known,
        gloss_enabled,
        highlights,
        &[],
        math_assets,
    )
}

/// Build structured `ReaderBlock`s with both permanent highlights and hover-activated anchored notes.
pub fn parse_chapter_blocks_with_notes(
    raw_html: &str,
    glosses: &HashMap<String, String>,
    known: &std::collections::HashSet<String>,
    gloss_enabled: bool,
    highlights: &[Highlight],
    anchored_notes: &[AnchoredNote],
    math_assets: &MathAssets,
) -> Vec<ReaderBlock> {
    let flat = flatten_lists(raw_html);
    let annotated = if gloss_enabled && !glosses.is_empty() {
        annotate_html(&flat, glosses, known)
    } else {
        flat
    };
    let raw_blocks = split_blocks(&annotated);
    let mut out = Vec::with_capacity(raw_blocks.len());

    for (block_idx, block_html) in raw_blocks.iter().enumerate() {
        let plain = rendered_text(block_html);
        let anchors = extract_anchors(block_html);
        let centered = block_html.contains("<readeralignon");

        // Compute highlight sub-ranges within this block using the canonical UTF-8 coordinate space.
        let mut block_hl_ranges: Vec<(usize, usize, String)> = Vec::new();
        for hl in highlights {
            if block_idx < hl.start_block || block_idx > hl.end_block {
                continue;
            }
            let from = if block_idx == hl.start_block {
                hl.start_char
            } else {
                0
            }
            .min(plain.len());
            let to = if block_idx == hl.end_block {
                hl.end_char
            } else {
                plain.len()
            }
            .min(plain.len());
            if from < to {
                block_hl_ranges.push((from, to, hl.color.clone()));
            }
        }

        let html_with_marks = if block_hl_ranges.is_empty() {
            block_html.clone()
        } else {
            let refs: Vec<(usize, usize, &str)> = block_hl_ranges
                .iter()
                .map(|(s, e, c)| (*s, *e, c.as_str()))
                .collect();
            inject_colored_marks(block_html, &refs)
        };

        let mut kind = parse_single_block(&html_with_marks, math_assets);

        // Attach hover-activated anchored note ranges cleanly onto inline nodes without altering
        // `plain_text` or permanent highlights.
        let mut block_note_ranges: Vec<(usize, usize, String, String)> = Vec::new();
        for note in anchored_notes {
            if block_idx < note.start_block || block_idx > note.end_block {
                continue;
            }
            let from = if block_idx == note.start_block {
                note.start_char
            } else {
                0
            }
            .min(plain.len());
            let to = if block_idx == note.end_block {
                note.end_char
            } else {
                plain.len()
            }
            .min(plain.len());
            if from < to {
                block_note_ranges.push((from, to, note.id.clone(), note.color.clone()));
            }
        }
        if !block_note_ranges.is_empty() {
            apply_note_anchors_to_block(&mut kind, &block_note_ranges);
        }

        out.push(ReaderBlock {
            index: block_idx,
            kind,
            plain_text: plain,
            anchors,
            centered,
            continuation: false,
        });
    }
    out
}

fn apply_note_anchors_to_block(
    kind: &mut BlockKind,
    ranges: &[(usize, usize, String, String)],
) {
    match kind {
        BlockKind::Paragraph { inlines }
        | BlockKind::Blockquote { inlines }
        | BlockKind::Heading { inlines, .. } => {
            *inlines = apply_note_anchors_to_inlines(inlines, ranges);
        }
        _ => {}
    }
}

fn snap_char_boundary(s: &str, idx: usize) -> usize {
    let mut i = idx.min(s.len());
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Split `InlineNode::Text` and tag `InlineNode::Ruby` nodes along each anchored note's UTF-8
/// byte range so hovering any right-edge note dash highlights ONLY its exact anchored text.
pub fn apply_note_anchors_to_inlines(
    inlines: &[InlineNode],
    ranges: &[(usize, usize, String, String)],
) -> Vec<InlineNode> {
    if ranges.is_empty() {
        return inlines.to_vec();
    }
    let mut out = Vec::with_capacity(inlines.len() + ranges.len() * 2);
    for node in inlines {
        match node {
            InlineNode::Text {
                text,
                style,
                byte_offset,
            } => {
                let node_start = *byte_offset;
                let node_end = node_start + text.len();
                let mut cuts = vec![0usize, text.len()];
                for (r_s, r_e, _, _) in ranges {
                    if *r_e <= node_start || *r_s >= node_end {
                        continue;
                    }
                    if *r_s > node_start && *r_s < node_end {
                        cuts.push(snap_char_boundary(text, *r_s - node_start));
                    }
                    if *r_e > node_start && *r_e < node_end {
                        cuts.push(snap_char_boundary(text, *r_e - node_start));
                    }
                }
                cuts.sort_unstable();
                cuts.dedup();
                for pair in cuts.windows(2) {
                    let (a, b) = (pair[0], pair[1]);
                    if a >= b {
                        continue;
                    }
                    let abs_s = node_start + a;
                    let abs_e = node_start + b;
                    let mut seg_style = style.clone();
                    for (r_s, r_e, nid, col) in ranges {
                        if *r_s < abs_e && *r_e > abs_s
                            && !seg_style.note_anchors.iter().any(|(id, _)| id == nid)
                        {
                            seg_style.note_anchors.push((nid.clone(), col.clone()));
                        }
                    }
                    out.push(InlineNode::Text {
                        text: text[a..b].to_string(),
                        style: seg_style,
                        byte_offset: abs_s,
                    });
                }
            }
            InlineNode::Ruby {
                word,
                lemma,
                gloss,
                style,
                byte_offset,
            } => {
                let abs_s = *byte_offset;
                let abs_e = abs_s + word.len();
                let mut ruby_style = style.clone();
                for (r_s, r_e, nid, col) in ranges {
                    if *r_s < abs_e && *r_e > abs_s
                        && !ruby_style.note_anchors.iter().any(|(id, _)| id == nid)
                    {
                        ruby_style.note_anchors.push((nid.clone(), col.clone()));
                    }
                }
                out.push(InlineNode::Ruby {
                    word: word.clone(),
                    lemma: lemma.clone(),
                    gloss: gloss.clone(),
                    style: ruby_style,
                    byte_offset: abs_s,
                });
            }
            other => out.push(other.clone()),
        }
    }
    out
}

fn parse_single_block(html: &str, math_assets: &MathAssets) -> BlockKind {
    let trimmed = html.trim();
    let lower_prefix: String = trimmed.chars().take(16).collect::<String>().to_ascii_lowercase();

    if lower_prefix.starts_with("<hr") {
        return BlockKind::HorizontalRule;
    }

    if let Some(code) = code_block_text(trimmed) {
        let language = crate::services::syntax_highlight::extract_code_language(trimmed);
        return BlockKind::CodeBlock {
            code,
            language,
            full_code: None,
            part: None,
        };
    }

    if lower_prefix.starts_with("<table") {
        let rows = parse_table(trimmed, math_assets);
        if !rows.is_empty() {
            return BlockKind::Table { rows };
        }
    }

    // Standalone math figure block.
    if let Some(key) = extract_single_math_key(trimmed)
        && let Some((png, w, h)) = math_assets.figures.get(&key)
    {
        return BlockKind::MathFigure {
            key,
            png_bytes: png.clone(),
            width: *w,
            height: *h,
        };
    }

    // Standalone image block.
    if let Some((src, alt)) = extract_standalone_image(trimmed) {
        return BlockKind::Image { src, alt };
    }

    if lower_prefix.starts_with("<blockquote") {
        let inlines = parse_inlines(trimmed, math_assets);
        return BlockKind::Blockquote { inlines };
    }

    for level in 1u8..=6 {
        let tag = format!("<h{level}");
        if lower_prefix.starts_with(&tag)
            && trimmed
                .as_bytes()
                .get(tag.len())
                .is_some_and(|b| b.is_ascii_whitespace() || *b == b'>')
        {
            let inlines = parse_inlines(trimmed, math_assets);
            return BlockKind::Heading { level, inlines };
        }
    }

    let inlines = parse_inlines(trimmed, math_assets);
    BlockKind::Paragraph { inlines }
}

fn extract_single_math_key(html: &str) -> Option<String> {
    let pos = html.find("<reader_math ")?;
    let end = html[pos..].find('>')? + pos;
    let tag = &html[pos..=end];
    let key = extract_attr(tag, "m")?;
    let rest_plain = rendered_text(html);
    if rest_plain.trim().is_empty() {
        Some(key)
    } else {
        None
    }
}

fn clean_callout_badge_label(raw: &str) -> Option<String> {
    let s = raw.trim();
    let unwrapped = s
        .strip_prefix('[')
        .and_then(|v| v.strip_suffix(']'))
        .or_else(|| s.strip_prefix('(').and_then(|v| v.strip_suffix(')')))
        .unwrap_or(s)
        .trim();
    if !unwrapped.is_empty()
        && unwrapped.len() <= 3
        && unwrapped.chars().all(|c| c.is_ascii_digit())
    {
        return Some(unwrapped.to_string());
    }
    if unwrapped.chars().count() == 1
        && unwrapped.chars().next().is_some_and(|ch| {
            ('\u{2460}'..='\u{2473}').contains(&ch)
                || ('\u{24EB}'..='\u{24F4}').contains(&ch)
                || ('\u{2776}'..='\u{2793}').contains(&ch)
        })
    {
        return Some(unwrapped.to_string());
    }
    None
}

fn callout_image_fallback_label(tag: &str, src: &str, alt: &str) -> Option<String> {
    let fname = src.rsplit('/').next().unwrap_or(src);
    let stem = fname
        .rsplit_once('.')
        .map(|(s, _)| s)
        .unwrap_or(fname)
        .to_ascii_lowercase();
    let stem_label = clean_callout_badge_label(&stem).or_else(|| {
        for prefix in [
            "callouts-",
            "callouts_",
            "callout-",
            "callout_",
            "callout",
            "number-",
            "number_",
            "num-",
            "num_",
            "co-",
            "co_",
        ] {
            if let Some(lbl) = stem.strip_prefix(prefix).and_then(clean_callout_badge_label) {
                return Some(lbl);
            }
        }
        None
    });
    let label = clean_callout_badge_label(alt).or_else(|| stem_label.clone())?;

    let tiny_attr = extract_attr(tag, "width")
        .and_then(|w| w.trim_end_matches("px").trim().parse::<f32>().ok())
        .zip(
            extract_attr(tag, "height")
                .and_then(|h| h.trim_end_matches("px").trim().parse::<f32>().ok()),
        )
        .is_some_and(|(w, h)| w > 0.0 && h > 0.0 && w <= 40.0 && h <= 40.0);
    let tiny_file = crate::services::reading_aids::probe_image_dimensions(src)
        .is_some_and(|(w, h)| w > 0 && h > 0 && w <= 48 && h <= 48);
    let class_callout = extract_attr(tag, "class").is_some_and(|cls| {
        cls.split(|c: char| c.is_ascii_whitespace() || c == '-' || c == '_')
            .any(|p| matches!(p.to_ascii_lowercase().as_str(), "co" | "callout"))
    });

    if stem_label.is_some() || tiny_attr || tiny_file || class_callout {
        Some(label)
    } else {
        None
    }
}

fn extract_standalone_image(html: &str) -> Option<(String, String)> {
    let img_pos = html.find("<img")?;
    let tag_end = html[img_pos..].find('>')? + img_pos;
    let tag = &html[img_pos..=tag_end];
    let src = extract_attr(tag, "src")?;
    let alt = extract_attr(tag, "alt").unwrap_or_default();
    if callout_image_fallback_label(tag, &src, &alt).is_some() {
        return None;
    }
    if rendered_text(html).trim().is_empty() {
        Some((src, alt))
    } else {
        None
    }
}

fn parse_table(html: &str, math_assets: &MathAssets) -> Vec<TableRowData> {
    let mut rows = Vec::new();
    let lower = html.to_ascii_lowercase();
    let mut i = 0;
    while let Some(tr_rel) = lower[i..].find("<tr") {
        let tr_start = i + tr_rel;
        let Some(tr_open_end) = html[tr_start..].find('>') else {
            break;
        };
        let content_start = tr_start + tr_open_end + 1;
        let tr_end = lower[content_start..]
            .find("</tr>")
            .map(|p| content_start + p)
            .unwrap_or(html.len());
        let row_slice = &html[content_start..tr_end];
        let row_lower = row_slice.to_ascii_lowercase();
        let mut cells = Vec::new();
        let mut ci = 0;
        while ci < row_slice.len() {
            let next_td = row_lower[ci..].find("<td");
            let next_th = row_lower[ci..].find("<th");
            let next = match (next_td, next_th) {
                (Some(a), Some(b)) => {
                    if a < b {
                        Some((a, false))
                    } else {
                        Some((b, true))
                    }
                }
                (Some(a), None) => Some((a, false)),
                (None, Some(b)) => Some((b, true)),
                (None, None) => None,
            };
            let Some((rel, is_header)) = next else { break };
            let cell_start = ci + rel;
            let Some(open_end) = row_slice[cell_start..].find('>') else {
                break;
            };
            let cell_body_start = cell_start + open_end + 1;
            let close_tag = if is_header { "</th>" } else { "</td>" };
            let cell_end = row_lower[cell_body_start..]
                .find(close_tag)
                .map(|p| cell_body_start + p)
                .unwrap_or(row_slice.len());
            let cell_html = &row_slice[cell_body_start..cell_end];
            cells.push(TableCellData {
                is_header,
                inlines: parse_inlines(cell_html, math_assets),
            });
            ci = (cell_end + close_tag.len()).min(row_slice.len());
        }
        if !cells.is_empty() {
            rows.push(TableRowData { cells });
        }
        i = (tr_end + 5).min(html.len());
    }
    rows
}

fn is_html_ascii_ws(ch: char) -> bool {
    matches!(ch, ' ' | '\t' | '\n' | '\r' | '\u{000C}')
}

/// Collapse HTML normal-flow ASCII whitespace (`\r`, `\n`, `\t`, repeated `' '`) into a single
/// ASCII space, trimming leading whitespace right after block start / prior space / `<br>`.
/// Preserves non-breaking spaces (`\u{00A0}`) and CJK full-width spaces (`\u{3000}`).
fn collapse_html_whitespace(input: &str, trim_leading: bool) -> String {
    let mut out = String::with_capacity(input.len());
    let mut pending_space = false;
    let mut emitted_any = !trim_leading;

    for ch in input.chars() {
        if is_html_ascii_ws(ch) {
            if emitted_any {
                pending_space = true;
            }
        } else {
            if pending_space {
                out.push(' ');
                pending_space = false;
            }
            out.push(ch);
            emitted_any = true;
        }
    }
    if pending_space && emitted_any {
        out.push(' ');
    }
    out
}

fn parse_inlines(html: &str, math_assets: &MathAssets) -> Vec<InlineNode> {
    parse_inlines_inner(html, math_assets, true, true)
}

fn parse_inlines_inner(
    html: &str,
    math_assets: &MathAssets,
    initial_prev_ws: bool,
    trim_trailing: bool,
) -> Vec<InlineNode> {
    let mut nodes = Vec::new();
    let mut style = InlineStyle::default();
    let mut bold_depth = 0usize;
    let mut italic_depth = 0usize;
    let mut code_depth = 0usize;
    let mut link_stack: Vec<String> = Vec::new();
    let mut byte_offset = 0usize;
    let mut prev_ended_ws = initial_prev_ws;
    let mut i = 0usize;

    while i < html.len() {
        let rest = &html[i..];
        if rest.starts_with('<') {
            let Some(gt_rel) = rest.find('>') else {
                break;
            };
            let tag = &rest[..=gt_rel];
            let inner = &tag[1..tag.len() - 1];
            let trimmed_inner = inner.trim();
            let is_close = trimmed_inner.starts_with('/');
            let name_src = trimmed_inner.strip_prefix('/').unwrap_or(trimmed_inner).trim_start();
            let name_len = name_src
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                .count();
            let name = name_src[..name_len].to_ascii_lowercase();

            match name.as_str() {
                "b" | "strong" => {
                    if is_close {
                        bold_depth = bold_depth.saturating_sub(1);
                    } else {
                        bold_depth += 1;
                    }
                    style.bold = bold_depth > 0;
                    i += gt_rel + 1;
                }
                "i" | "em" => {
                    if is_close {
                        italic_depth = italic_depth.saturating_sub(1);
                    } else {
                        italic_depth += 1;
                    }
                    style.italic = italic_depth > 0;
                    i += gt_rel + 1;
                }
                "code" | "reader_code" => {
                    if is_close {
                        code_depth = code_depth.saturating_sub(1);
                    } else {
                        code_depth += 1;
                    }
                    style.code = code_depth > 0;
                    i += gt_rel + 1;
                }
                "a" => {
                    if is_close {
                        link_stack.pop();
                    } else if let Some(href) = extract_attr(tag, "href") {
                        link_stack.push(href);
                    } else {
                        link_stack.push(String::new());
                    }
                    style.link = link_stack.last().filter(|h| !h.is_empty()).cloned();
                    i += gt_rel + 1;
                }
                "br" => {
                    nodes.push(InlineNode::LineBreak);
                    byte_offset += 1;
                    prev_ended_ws = true;
                    i += gt_rel + 1;
                }
                "img" => {
                    if let Some(src) = extract_attr(tag, "src") {
                        let alt = extract_attr(tag, "alt").unwrap_or_default();
                        if let Some(label) = callout_image_fallback_label(tag, &src, &alt) {
                            let mut badge_style = style.clone();
                            badge_style.bold = true;
                            nodes.push(InlineNode::Text {
                                text: format!("[{label}]"),
                                style: badge_style,
                                byte_offset,
                            });
                        } else {
                            nodes.push(InlineNode::InlineImage { src, alt });
                        }
                        prev_ended_ws = false;
                    }
                    i += gt_rel + 1;
                }
                "ruby" if !is_close => {
                    let content_start = i + gt_rel + 1;
                    if let Some(close_rel) = html[content_start..].find("</ruby>") {
                        let content = &html[content_start..content_start + close_rel];
                        let decoded = html_escape::decode_html_entities(content);
                        // `inject_colored_marks` appends `\u{E001}<color>` inside `<ruby>word\u{E000}gloss\u{E001}color</ruby>`.
                        // Strip it cleanly into `ruby_style.highlight` so the marker token never leaks into the gloss!
                        let (body, ruby_hl) = if let Some((b, col)) = decoded.rsplit_once(MARK_SEP) {
                            let c = col.trim();
                            (b, (!c.is_empty()).then(|| c.to_string()))
                        } else {
                            (decoded.as_ref(), None)
                        };
                        let (word_raw, gloss_raw) = if let Some((w, g)) = body.split_once(RUBY_SEP) {
                            (w.to_string(), g.to_string())
                        } else if let Some(attr_t) = extract_attr(tag, "t") {
                            (body.to_string(), attr_t)
                        } else {
                            (body.to_string(), String::new())
                        };
                        let mut ruby_style = style.clone();
                        if let Some(hl) = ruby_hl {
                            ruby_style.highlight = Some(hl);
                        }
                        let lemma = lemmatize(&normalize_token(&word_raw));
                        let word_len = word_raw.len();
                        nodes.push(InlineNode::Ruby {
                            word: word_raw,
                            lemma,
                            gloss: gloss_raw,
                            style: ruby_style,
                            byte_offset,
                        });
                        byte_offset += word_len;
                        prev_ended_ws = false;
                        i = content_start + close_rel + "</ruby>".len();
                    } else {
                        i += gt_rel + 1;
                    }
                }
                "mark" if !is_close => {
                    let content_start = i + gt_rel + 1;
                    if let Some(close_rel) = html[content_start..].find("</mark>") {
                        let content = &html[content_start..content_start + close_rel];
                        let (inner_html, color) = if let Some((body, col)) = content.rsplit_once(MARK_SEP) {
                            (body, col.trim().to_string())
                        } else {
                            (content, "yellow".to_string())
                        };
                        let mut hl_style = style.clone();
                        hl_style.highlight = Some(color);
                        // Parse nested nodes (e.g. ruby / spaces inside mark) while preserving
                        // boundary spaces relative to surrounding inline nodes (so `<ruby>audit</ruby><mark> is </mark><em><mark>complete</mark></em>`
                        // and `<ruby>partial</ruby><mark> </mark><ruby>audit</ruby>` never drop spaces!).
                        let nested =
                            parse_inlines_inner(inner_html, math_assets, prev_ended_ws, false);
                        for mut child in nested {
                            match &mut child {
                                InlineNode::Text {
                                    text,
                                    style: s,
                                    byte_offset: off,
                                } => {
                                    s.highlight = hl_style.highlight.clone();
                                    s.bold |= hl_style.bold;
                                    s.italic |= hl_style.italic;
                                    s.code |= hl_style.code;
                                    if s.link.is_none() {
                                        s.link = hl_style.link.clone();
                                    }
                                    *off = byte_offset;
                                    byte_offset += text.len();
                                }
                                InlineNode::Ruby {
                                    word,
                                    style: s,
                                    byte_offset: off,
                                    ..
                                } => {
                                    s.highlight = hl_style.highlight.clone();
                                    s.bold |= hl_style.bold;
                                    s.italic |= hl_style.italic;
                                    *off = byte_offset;
                                    byte_offset += word.len();
                                }
                                _ => {}
                            }
                            nodes.push(child);
                        }
                        prev_ended_ws = matches!(
                            nodes.last(),
                            Some(InlineNode::Text { text, .. }) if text.ends_with(' ')
                        ) || matches!(nodes.last(), Some(InlineNode::LineBreak));
                        i = content_start + close_rel + "</mark>".len();
                    } else {
                        i += gt_rel + 1;
                    }
                }
                "reader_math" if !is_close => {
                    if let Some(key) = extract_attr(tag, "m")
                        && let Some((svg, w_em, h_em, display, copy_text)) =
                            math_assets.formulas.get(&key)
                    {
                        byte_offset += copy_text.len();
                        nodes.push(InlineNode::MathFormula {
                            svg: svg.clone(),
                            width_em: *w_em,
                            height_em: *h_em,
                            display: *display,
                            copy_text: copy_text.clone(),
                        });
                        prev_ended_ws = false;
                    }
                    let close_end = html[i + gt_rel + 1..]
                        .find("</reader_math>")
                        .map(|p| i + gt_rel + 1 + p + "</reader_math>".len());
                    i = close_end.unwrap_or(i + gt_rel + 1);
                }
                "reader_math_hidden" if !is_close => {
                    let close_end = html[i + gt_rel + 1..]
                        .find("</reader_math_hidden>")
                        .map(|p| i + gt_rel + 1 + p + "</reader_math_hidden>".len());
                    i = close_end.unwrap_or(i + gt_rel + 1);
                }
                _ => {
                    i += gt_rel + 1;
                }
            }
            continue;
        }

        let next_lt = rest.find('<').unwrap_or(rest.len());
        let raw_text = &rest[..next_lt];
        let decoded = html_escape::decode_html_entities(raw_text);
        let raw_len = decoded.len();
        if raw_len > 0 {
            let normalized = collapse_html_whitespace(&decoded, prev_ended_ws);
            if !normalized.is_empty() {
                prev_ended_ws = normalized.ends_with(' ');
                nodes.push(InlineNode::Text {
                    text: normalized,
                    style: style.clone(),
                    byte_offset,
                });
            }
            byte_offset += raw_len;
        }
        i += next_lt;
    }

    // Trim trailing ASCII whitespace at the end of a top-level block so pretty-printed
    // `...\n</li>` never creates stray trailing blank space or empty lines, while keeping
    // boundary spaces inside nested `<mark>` highlight spans intact.
    if trim_trailing {
        while let Some(InlineNode::Text { text, .. }) = nodes.last_mut() {
            let trimmed = text.trim_end_matches(is_html_ascii_ws);
            if trimmed.is_empty() {
                nodes.pop();
            } else {
                if trimmed.len() != text.len() {
                    *text = trimmed.to_string();
                }
                break;
            }
        }
    }

    nodes
}

fn extract_anchors(html: &str) -> Vec<String> {
    let mut anchors = Vec::new();
    let mut i = 0;
    while let Some(lt) = html[i..].find('<') {
        let start = i + lt;
        let Some(gt) = html[start..].find('>') else {
            break;
        };
        let tag = &html[start..=start + gt];
        for attr in ["id", "name"] {
            if let Some(val) = extract_attr(tag, attr)
                && !val.is_empty()
                && !anchors.contains(&val)
            {
                anchors.push(val);
            }
        }
        i = start + gt + 1;
    }
    anchors
}

pub fn extract_attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let pattern = format!("{name}=");
    let mut search_from = 0;
    while let Some(pos) = lower[search_from..].find(&pattern) {
        let abs = search_from + pos;
        let preceded_ok = abs == 0
            || tag
                .as_bytes()
                .get(abs - 1)
                .is_some_and(|b| b.is_ascii_whitespace());
        if preceded_ok {
            let val_start = abs + pattern.len();
            let rest = tag[val_start..].trim_start();
            if let Some(stripped) = rest.strip_prefix('"') {
                let end = stripped.find('"')?;
                return Some(html_escape::decode_html_entities(&stripped[..end]).into_owned());
            } else if let Some(stripped) = rest.strip_prefix('\'') {
                let end = stripped.find('\'')?;
                return Some(html_escape::decode_html_entities(&stripped[..end]).into_owned());
            } else {
                let end = rest
                    .find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/')
                    .unwrap_or(rest.len());
                return Some(html_escape::decode_html_entities(&rest[..end]).into_owned());
            }
        }
        search_from = abs + pattern.len();
    }
    None
}

fn percent_decode_simple(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let h1 = (bytes[i + 1] as char).to_digit(16);
            let h2 = (bytes[i + 2] as char).to_digit(16);
            if let (Some(a), Some(b)) = (h1, h2) {
                out.push(((a << 4) | b) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_string())
}

fn normalize_heading_match(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Resolve a TOC entry (`fragment` and/or `title`) to its exact target block index within
/// `blocks`. Matches HTML `id`/`name` anchors first, then falls back to heading/block text
/// matching so sub-sections sharing one EPUB spine chapter jump to their exact page.
pub fn resolve_toc_target_block(
    blocks: &[ReaderBlock],
    fragment: Option<&str>,
    title: &str,
) -> usize {
    if let Some(raw_frag) = fragment
        .map(|f| f.trim().trim_start_matches('#'))
        .filter(|f| !f.is_empty())
    {
        let decoded = percent_decode_simple(raw_frag);
        if let Some(found) = blocks.iter().find(|b| {
            b.anchors.iter().any(|a| {
                a == raw_frag
                    || a == &decoded
                    || a.eq_ignore_ascii_case(raw_frag)
                    || a.eq_ignore_ascii_case(&decoded)
            })
        }) {
            return found.index;
        }
    }

    let norm_title = normalize_heading_match(title);
    if !norm_title.is_empty() {
        // 1. Exact match on a Heading block
        if let Some(found) = blocks.iter().find(|b| {
            matches!(b.kind, BlockKind::Heading { .. })
                && normalize_heading_match(&b.plain_text) == norm_title
        }) {
            return found.index;
        }
        // 2. Substring / suffix match on a Heading block (e.g. "2.1 Signals..." vs "Signals...")
        if norm_title.chars().count() >= 3
            && let Some(found) = blocks.iter().find(|b| {
                if !matches!(b.kind, BlockKind::Heading { .. }) {
                    return false;
                }
                let nb = normalize_heading_match(&b.plain_text);
                nb.contains(&norm_title) || norm_title.contains(&nb)
            })
        {
            return found.index;
        }
        // 3. Exact match on any block's plain text (e.g. styled <p> subheadings)
        if let Some(found) = blocks
            .iter()
            .find(|b| normalize_heading_match(&b.plain_text) == norm_title)
        {
            return found.index;
        }
    }

    0
}

/// Choose the SINGLE active TOC entry index for the reader's current chapter and visible block
/// range. Guarantees at most one entry is highlighted even when many sub-sections share the
/// same spine chapter index.
pub fn select_active_toc_entry(
    entries: &[TocEntry],
    cur_ch: usize,
    blocks: &[ReaderBlock],
    visible_range: (usize, usize),
    clicked_toc: Option<usize>,
) -> Option<usize> {
    if let Some(idx) = clicked_toc
        && entries.get(idx).is_some_and(|e| e.chapter == cur_ch)
    {
        return Some(idx);
    }

    let same_chapter: Vec<(usize, &TocEntry)> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.chapter == cur_ch)
        .collect();

    if !same_chapter.is_empty() {
        let mut best: Option<(usize, usize)> = None; // (toc_idx, target_block)
        for (toc_idx, entry) in &same_chapter {
            let blk = resolve_toc_target_block(blocks, entry.fragment.as_deref(), &entry.title);
            if blk <= visible_range.1 {
                match best {
                    None => best = Some((*toc_idx, blk)),
                    Some((_, best_blk)) => {
                        // Prefer a strictly later heading block; break ties at the same block
                        // (e.g. multiple unanchored entries at block 0) in favor of the earlier
                        // parent entry so only ONE row highlights.
                        if blk > best_blk {
                            best = Some((*toc_idx, blk));
                        }
                    }
                }
            }
        }
        return best.map(|(i, _)| i).or_else(|| Some(same_chapter[0].0));
    }

    entries
        .iter()
        .enumerate()
        .rev()
        .find(|(_, e)| e.chapter < cur_ch)
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_heading(index: usize, text: &str, anchor: Option<&str>) -> ReaderBlock {
        ReaderBlock {
            index,
            kind: BlockKind::Heading {
                level: 2,
                inlines: vec![InlineNode::Text {
                    text: text.into(),
                    style: InlineStyle::default(),
                    byte_offset: 0,
                }],
            },
            plain_text: text.into(),
            anchors: anchor.into_iter().map(String::from).collect(),
            centered: false,
            continuation: false,
        }
    }

    #[test]
    fn toc_highlights_only_one_entry_when_many_subsections_share_same_chapter() {
        let blocks = vec![
            mk_heading(0, "2. Foundations of Agentic Observability", Some("ch2")),
            mk_heading(5, "Observability Beyond Visibility", Some("sec-2-1")),
            mk_heading(12, "Signals, Semantics, and Decision Relevance", None),
            mk_heading(20, "Failure Modes, Limits, and Antipatterns", Some("sec-2-4")),
        ];
        let entries = vec![
            TocEntry {
                title: "1. Intro".into(),
                level: 0,
                chapter: 1,
                fragment: None,
            },
            TocEntry {
                title: "2. Foundations of Agentic Observability".into(),
                level: 0,
                chapter: 2,
                fragment: Some("ch2".into()),
            },
            TocEntry {
                title: "Observability Beyond Visibility".into(),
                level: 1,
                chapter: 2,
                fragment: Some("sec-2-1".into()),
            },
            TocEntry {
                title: "Signals, Semantics, and Decision Relevance".into(),
                level: 1,
                chapter: 2,
                fragment: Some("missing-frag".into()),
            },
            TocEntry {
                title: "Failure Modes, Limits, and Antipatterns".into(),
                level: 1,
                chapter: 2,
                fragment: Some("sec-2-4".into()),
            },
        ];

        // At start of Chapter 2: highlights ONLY entry 1 (the Chapter 2 heading)
        assert_eq!(select_active_toc_entry(&entries, 2, &blocks, (0, 3), None), Some(1));
        // On page covering block 12 ("Signals, Semantics..."): highlights ONLY entry 3 via title fallback
        assert_eq!(select_active_toc_entry(&entries, 2, &blocks, (10, 15), None), Some(3));
        // Clicking entry 4 highlights ONLY entry 4
        assert_eq!(select_active_toc_entry(&entries, 2, &blocks, (0, 3), Some(4)), Some(4));
        // Clicking another chapter's entry overrides cleanly
        assert_eq!(select_active_toc_entry(&entries, 1, &blocks, (0, 2), Some(4)), Some(0));
    }

    #[test]
    fn highlighted_ruby_strips_mark_separator_from_gloss_and_sets_highlight_color() {
        let mut glosses = HashMap::new();
        glosses.insert("trade-offs".to_string(), "权衡".to_string());
        let known = std::collections::HashSet::new();
        let html = "<p>The trade-offs it is permitted to make.</p>";
        let hl = Highlight {
            id: "hl-1".into(),
            start_block: 0,
            start_char: 0,
            end_block: 0,
            end_char: "The trade-offs it is permitted to make.".len(),
            color: "marker-blue".into(),
        };
        let blocks = parse_chapter_blocks(html, &glosses, &known, true, &[hl], &MathAssets::default());
        let BlockKind::Paragraph { inlines } = &blocks[0].kind else {
            panic!("expected paragraph");
        };
        let ruby = inlines
            .iter()
            .find_map(|n| match n {
                InlineNode::Ruby {
                    word, gloss, style, ..
                } if word == "trade-offs" => Some((gloss.as_str(), style.highlight.as_deref())),
                _ => None,
            })
            .expect("expected trade-offs ruby node");
        assert_eq!(ruby.0, "权衡", "gloss must never contain MARK_SEP or color tag");
        assert_eq!(ruby.1, Some("marker-blue"));
    }

    #[test]
    fn highlight_across_ruby_and_emphasis_preserves_every_boundary_space() {
        let html = "<p>The audit is <em>complete</em>, because a partial audit makes sense.</p>";
        let mut glosses = HashMap::new();
        glosses.insert("audit".into(), "审计".into());
        glosses.insert("partial".into(), "部分的".into());
        let known = std::collections::HashSet::new();
        let plain = rendered_text(html);
        let hl = Highlight {
            id: "hl-ruby-space".into(),
            start_block: 0,
            start_char: 0,
            end_block: 0,
            end_char: plain.len(),
            color: "marker-yellow".into(),
        };
        let blocks =
            parse_chapter_blocks(html, &glosses, &known, true, &[hl], &MathAssets::default());
        let BlockKind::Paragraph { inlines } = &blocks[0].kind else {
            panic!("expected paragraph");
        };
        let reconstructed: String = inlines
            .iter()
            .map(|n| match n {
                InlineNode::Text { text, .. } => text.as_str(),
                InlineNode::Ruby { word, .. } => word.as_str(),
                _ => "",
            })
            .collect();
        assert_eq!(
            reconstructed,
            "The audit is complete, because a partial audit makes sense.",
            "spaces around <ruby> and <em> inside <mark> must never be stripped"
        );
        // Every inline node inside the highlighted sentence must carry the highlight color
        for node in inlines {
            match node {
                InlineNode::Text { style, .. } | InlineNode::Ruby { style, .. } => {
                    assert_eq!(style.highlight.as_deref(), Some("marker-yellow"));
                }
                _ => {}
            }
        }
    }

    #[test]
    fn unordered_list_with_pretty_printed_p_does_not_insert_newline_after_bullet() {
        let html = r#"
            <ul>
              <li>
                <p><em>Authority tier</em> gets its formal treatment after Part II’s repeated usage.</p>
              </li>
              <li>
                <p><em>Decision budget</em> (introduced in "Decision Budgets and Reasoning").</p>
              </li>
            </ul>
        "#;
        let blocks = parse_chapter_blocks(
            html,
            &HashMap::new(),
            &std::collections::HashSet::new(),
            false,
            &[],
            &MathAssets::default(),
        );
        assert_eq!(blocks.len(), 2);
        for blk in &blocks {
            let BlockKind::Paragraph { inlines } = &blk.kind else {
                panic!("expected flattened list item paragraph");
            };
            assert!(
                !inlines.iter().any(|n| matches!(n, InlineNode::LineBreak)),
                "list item must not contain spurious LineBreak: {inlines:?}"
            );
            let joined = crate::services::reading_aids::inlines_plain_text(inlines);
            assert!(
                !joined.contains('\n'),
                "bullet list item must stay on the same line as bullet: {joined:?}"
            );
            assert!(
                joined.starts_with("• Authority tier") || joined.starts_with("• Decision budget"),
                "bullet must immediately precede italic term with single space: {joined:?}"
            );
        }
    }

    #[test]
    fn fallback_small_callout_image_never_becomes_standalone_block_image() {
        let html = r##"<p><a href="#comarker2" id="c02"><img alt="2" height="12" src="/tmp/res/2.png" width="12"/></a></p>"##;
        let blocks = parse_chapter_blocks(
            html,
            &HashMap::new(),
            &std::collections::HashSet::new(),
            false,
            &[],
            &MathAssets::default(),
        );
        assert_eq!(blocks.len(), 1);
        assert!(
            !matches!(blocks[0].kind, BlockKind::Image { .. }),
            "callout icon must never promote to BlockKind::Image: {:?}",
            blocks[0].kind
        );
        let BlockKind::Paragraph { inlines } = &blocks[0].kind else {
            panic!("expected paragraph fallback");
        };
        assert_eq!(crate::services::reading_aids::inlines_plain_text(inlines), "[2]");
    }

    #[test]
    fn anchored_notes_split_inline_runs_without_mutating_plain_text_or_highlights() {
        let html = "<p>specifies its inputs, outputs, confidence reporting, authority footprint,</p>";
        let notes = vec![
            AnchoredNote {
                id: "n1".into(),
                chapter: 0,
                start_block: 0,
                start_char: 14,
                end_block: 0,
                end_char: 29,
                color: "amber".into(),
                quote: "inputs, outputs".into(),
                note: "I/O 强类型".into(),
                created_at: 1000,
                updated_at: 1000,
            },
            AnchoredNote {
                id: "n2".into(),
                chapter: 0,
                start_block: 0,
                start_char: 31,
                end_block: 0,
                end_char: 51,
                color: "jade".into(),
                quote: "confidence reporting".into(),
                note: "置信度校准决定是否人工介入".into(),
                created_at: 2000,
                updated_at: 2000,
            },
        ];
        let blocks = parse_chapter_blocks_with_notes(
            html,
            &HashMap::new(),
            &std::collections::HashSet::new(),
            false,
            &[],
            &notes,
            &MathAssets::default(),
        );
        assert_eq!(
            blocks[0].plain_text,
            "specifies its inputs, outputs, confidence reporting, authority footprint,"
        );
        let BlockKind::Paragraph { inlines } = &blocks[0].kind else {
            panic!("expected paragraph");
        };
        let n1_text: String = inlines
            .iter()
            .filter_map(|n| match n {
                InlineNode::Text { text, style, .. }
                    if style.note_anchors.iter().any(|(id, _)| id == "n1") =>
                {
                    assert!(style.highlight.is_none(), "notes must stay separate from permanent highlights");
                    Some(text.as_str())
                }
                _ => None,
            })
            .collect();
        let n2_text: String = inlines
            .iter()
            .filter_map(|n| match n {
                InlineNode::Text { text, style, .. }
                    if style.note_anchors.iter().any(|(id, _)| id == "n2") =>
                {
                    Some(text.as_str())
                }
                _ => None,
            })
            .collect();
        assert_eq!(n1_text, "inputs, outputs");
        assert_eq!(n2_text, "confidence reporting");
    }
}
