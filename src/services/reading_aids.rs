//! Reading aids inspired by Torto (小龟阅读):
//! - Sentence-by-sentence splitting over rich `InlineNode`s (preserving Ruby glosses, highlights,
//!   inline math, links, code spans, paired quotes, abbreviations, and decimals).
//! - GFM Markdown export & automatic numeric bar-chart extraction for `BlockKind::Table`.
//! - Unlinked figure/table reference detection (`Fig. N`, `Figure N`, `Table N`, `图 N`, `表 N`).
//! - Chapter `[§N]` context builder & assistant `[§N]` citation extractor for click-to-jump AI replies.
//! - Recursive folder scanner for batch importing EPUB/PDF libraries.

use std::collections::{HashMap, HashSet};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::services::html_blocks::{BlockKind, InlineNode, ReaderBlock, TableRowData};

/// Abbreviations where a trailing `.` does NOT end a sentence.
const ABBREVIATIONS: &[&str] = &[
    "mr", "mrs", "ms", "dr", "prof", "sr", "jr", "st", "vs", "etc", "fig", "figs", "eq", "eqs",
    "sec", "ch", "no", "vol", "pp", "al", "approx", "est", "e.g", "i.e", "cf", "ed", "eds", "inc",
    "ltd", "co", "jan", "feb", "mar", "apr", "jun", "jul", "aug", "sep", "sept", "oct", "nov",
    "dec",
];

fn is_closing_quote_or_bracket(ch: char) -> bool {
    matches!(
        ch,
        '"' | '\'' | '”' | '’' | ')' | ']' | '}' | '）' | '」' | '』' | '》' | '】' | '〉'
    )
}

fn is_cjk_sentence_end(ch: char) -> bool {
    matches!(ch, '。' | '！' | '？')
}

fn is_latin_sentence_end(ch: char) -> bool {
    matches!(ch, '.' | '!' | '?')
}

/// Check whether a `.` at `dot_idx` inside `text` looks like an abbreviation, decimal number,
/// initial (`J. K.`), or ellipsis (`...`) rather than a true sentence boundary.
fn is_non_terminal_dot(text: &str, dot_idx: usize) -> bool {
    let before = &text[..dot_idx];
    let after = &text[dot_idx + 1..];

    // Ellipsis or consecutive dots (`...`, `..`)
    if after.starts_with('.') || before.ends_with('.') {
        return true;
    }

    // Decimal or section numbers like `3.14` or `Fig. 4.2`
    let prev_digit = before.chars().next_back().is_some_and(|c| c.is_ascii_digit());
    let next_digit = after.chars().next().is_some_and(|c| c.is_ascii_digit());
    if prev_digit && next_digit {
        return true;
    }

    // Domain / identifier dots like `nsh.dev` or `std::io.rs` (no space/closing-quote after `.`)
    if let Some(next_ch) = after.chars().next()
        && !next_ch.is_whitespace()
        && !is_closing_quote_or_bracket(next_ch)
        && !matches!(next_ch, '[' | '(')
    {
        return true;
    }

    // Extract the word token immediately preceding the dot (allowing internal dots like `e.g`)
    let token_start = before
        .rfind(|c: char| !c.is_ascii_alphanumeric() && c != '.')
        .map_or(0, |i| i + 1);
    let token = &before[token_start..];
    if token.is_empty() {
        return false;
    }

    // Single ASCII letter initial like `A.` or `J.` (except standalone `I.` at end)
    if token.len() == 1 && token.as_bytes()[0].is_ascii_alphabetic() {
        let followed_by_cap = after
            .trim_start()
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_uppercase());
        if followed_by_cap {
            return true;
        }
    }

    let lower = token.to_ascii_lowercase();
    ABBREVIATIONS.contains(&lower.as_str())
}

/// Split a paragraph's `InlineNode` sequence into readable single-sentence runs while keeping
/// every `Ruby` gloss, highlight, inline code, link, and math formula completely intact.
pub fn split_inlines_into_sentences(inlines: &[InlineNode]) -> Vec<Vec<InlineNode>> {
    let mut sentences: Vec<Vec<InlineNode>> = Vec::new();
    let mut current: Vec<InlineNode> = Vec::new();

    let flush = |sentences: &mut Vec<Vec<InlineNode>>, current: &mut Vec<InlineNode>| {
        // Trim leading/trailing pure whitespace text nodes
        while let Some(InlineNode::Text { text, .. }) = current.first() {
            if text.trim().is_empty() {
                current.remove(0);
            } else {
                break;
            }
        }
        if let Some(InlineNode::Text {
            text,
            byte_offset,
            ..
        }) = current.first_mut()
        {
            let trimmed = text.trim_start();
            let diff = text.len() - trimmed.len();
            if diff > 0 {
                *text = trimmed.to_string();
                *byte_offset += diff;
            }
        }
        while let Some(InlineNode::Text { text, .. }) = current.last() {
            if text.trim().is_empty() {
                current.pop();
            } else {
                break;
            }
        }
        if let Some(InlineNode::Text { text, .. }) = current.last_mut() {
            let trimmed = text.trim_end();
            if trimmed.len() != text.len() {
                *text = trimmed.to_string();
            }
        }
        if !current.is_empty() {
            sentences.push(std::mem::take(current));
        }
    };

    for (node_idx, node) in inlines.iter().enumerate() {
        match node {
            InlineNode::LineBreak => {
                flush(&mut sentences, &mut current);
            }
            InlineNode::Text {
                text,
                style,
                byte_offset,
            } => {
                // Keep inline code spans atomic so dots in `foo.bar()` never split sentences.
                if style.code {
                    current.push(node.clone());
                    continue;
                }

                let mut seg_start = 0usize;
                let mut pos = 0usize;
                let next_node_starts_ws = matches!(
                    inlines.get(node_idx + 1),
                    None | Some(InlineNode::LineBreak)
                ) || matches!(
                    inlines.get(node_idx + 1),
                    Some(InlineNode::Text { text: nt, .. })
                        if nt.chars().next().is_some_and(char::is_whitespace)
                );

                while pos < text.len() {
                    let ch = text[pos..].chars().next().unwrap();
                    let next_pos = pos + ch.len_utf8();

                    let is_boundary = if is_cjk_sentence_end(ch) {
                        true
                    } else if is_latin_sentence_end(ch) {
                        let valid_dot = ch != '.' || !is_non_terminal_dot(text, pos);
                        if !valid_dot {
                            false
                        } else {
                            // Absorb trailing closing quotes/brackets or footnote citations like `[1]`
                            let mut probe = next_pos;
                            while probe < text.len() {
                                let pc = text[probe..].chars().next().unwrap();
                                if is_closing_quote_or_bracket(pc) {
                                    probe += pc.len_utf8();
                                } else {
                                    break;
                                }
                            }
                            if probe >= text.len() {
                                next_node_starts_ws
                            } else {
                                text[probe..]
                                    .chars()
                                    .next()
                                    .is_some_and(|c| c.is_whitespace() || (c as u32) >= 0x2E80)
                            }
                        }
                    } else {
                        false
                    };

                    if is_boundary {
                        // Absorb any immediately following paired closing quotes/brackets & repeat `!`/`?`
                        let mut end = next_pos;
                        while end < text.len() {
                            let pc = text[end..].chars().next().unwrap();
                            if is_closing_quote_or_bracket(pc)
                                || matches!(pc, '!' | '?' | '！' | '？')
                            {
                                end += pc.len_utf8();
                            } else {
                                break;
                            }
                        }
                        let piece = &text[seg_start..end];
                        if !piece.is_empty() {
                            current.push(InlineNode::Text {
                                text: piece.to_string(),
                                style: style.clone(),
                                byte_offset: byte_offset + seg_start,
                            });
                        }
                        flush(&mut sentences, &mut current);
                        seg_start = end;
                        pos = end;
                    } else {
                        pos = next_pos;
                    }
                }

                if seg_start < text.len() {
                    let rem = &text[seg_start..];
                    if !rem.is_empty() {
                        current.push(InlineNode::Text {
                            text: rem.to_string(),
                            style: style.clone(),
                            byte_offset: byte_offset + seg_start,
                        });
                    }
                }
            }
            _ => {
                current.push(node.clone());
            }
        }
    }

    flush(&mut sentences, &mut current);
    if sentences.is_empty() && !inlines.is_empty() {
        sentences.push(inlines.to_vec());
    }
    sentences
}

/// Extract plain text from a slice of `InlineNode`s (used by Markdown table export and chart parser).
pub fn inlines_plain_text(inlines: &[InlineNode]) -> String {
    let mut out = String::new();
    for node in inlines {
        match node {
            InlineNode::Text { text, .. } => out.push_str(text),
            InlineNode::Ruby { word, .. } => out.push_str(word),
            InlineNode::MathFormula { copy_text, .. } => out.push_str(copy_text),
            InlineNode::InlineImage { alt, .. } => out.push_str(alt),
            InlineNode::LineBreak => out.push(' '),
        }
    }
    out
}

/// Convert a `BlockKind::Table`'s rows into a clean GitHub-Flavored Markdown table.
pub fn table_to_markdown(rows: &[TableRowData]) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let col_count = rows.iter().map(|r| r.cells.len()).max().unwrap_or(0);
    if col_count == 0 {
        return String::new();
    }

    let sanitize_cell = |inlines: &[InlineNode]| -> String {
        inlines_plain_text(inlines)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .replace('|', "\\|")
    };

    let grid: Vec<Vec<String>> = rows
        .iter()
        .map(|row| {
            let mut vals: Vec<String> = row
                .cells
                .iter()
                .map(|c| sanitize_cell(&c.inlines))
                .collect();
            vals.resize(col_count, String::new());
            vals
        })
        .collect();

    let mut out = String::new();
    // Header row (always row 0 in GFM)
    out.push_str("| ");
    out.push_str(&grid[0].join(" | "));
    out.push_str(" |\n");

    // Separator row
    out.push_str("| ");
    out.push_str(&vec!["---"; col_count].join(" | "));
    out.push_str(" |\n");

    // Body rows
    for row in grid.iter().skip(1) {
        out.push_str("| ");
        out.push_str(&row.join(" | "));
        out.push_str(" |\n");
    }
    out.trim_end().to_string()
}

/// Parsed numeric data for rendering a `BlockKind::Table` as a native editorial horizontal bar chart.
#[derive(Clone, Debug, PartialEq)]
pub struct TableChartData {
    pub series_names: Vec<String>,
    pub categories: Vec<TableChartCategory>,
    pub max_abs: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TableChartCategory {
    pub label: String,
    /// One entry per series: `Option<(parsed_value, original_display_string)>`.
    pub values: Vec<Option<(f64, String)>>,
}

/// Parse a numeric table cell such as `"92.5%"`, `"$1,240"`, `"14.2 ms"`, `"+8.1"`, `"-3.5"`.
pub fn parse_numeric_cell(raw: &str) -> Option<f64> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    // Strip common currency/prefix signs while preserving leading +/-
    let stripped = s
        .trim_start_matches(['$', '€', '£', '¥', '~', '≈', '>', '<', '≥', '≤', ' '])
        .replace(',', "");
    // Extract the leading signed floating-point number
    let bytes = stripped.as_bytes();
    let mut i = 0usize;
    if i < bytes.len() && matches!(bytes[i], b'+' | b'-') {
        i += 1;
    }
    let start_digits = i;
    let mut saw_digit = false;
    let mut saw_dot = false;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_digit() {
            saw_digit = true;
            i += 1;
        } else if b == b'.' && !saw_dot {
            saw_dot = true;
            i += 1;
        } else {
            break;
        }
    }
    if !saw_digit || i == start_digits {
        return None;
    }
    // Reject dates/ranges/ratios like `2024-05-01`, `10/20`, `1.2.3`, `3:4`
    let rest = stripped[i..].trim();
    if rest.starts_with(['-', '/', ':', '.'])
        && rest
            .chars()
            .nth(1)
            .is_some_and(|c| c.is_ascii_digit())
    {
        return None;
    }
    // Allow short unit suffixes (`%`, `ms`, `s`, `x`, `×`, `GB`, `MB`, `K`, `M`, `B`, `亿`, `万`)
    if rest.chars().count() > 6 {
        return None;
    }
    stripped[..i].parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Inspect a table and extract visual bar-chart series if it contains at least 2 data rows
/// and 1 numeric series column.
pub fn extract_table_chart(rows: &[TableRowData]) -> Option<TableChartData> {
    if rows.len() < 2 {
        return None;
    }
    let col_count = rows.iter().map(|r| r.cells.len()).max().unwrap_or(0);
    if col_count < 2 {
        return None;
    }

    let text_grid: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            let mut row: Vec<String> = r
                .cells
                .iter()
                .map(|c| {
                    inlines_plain_text(&c.inlines)
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect();
            row.resize(col_count, String::new());
            row
        })
        .collect();

    // Treat row 0 as header if marked `is_header` OR if none of its columns > 0 parse as numbers.
    let first_row_is_header = rows[0].cells.iter().any(|c| c.is_header)
        || text_grid[0]
            .iter()
            .skip(1)
            .all(|s| parse_numeric_cell(s).is_none());

    let (headers, data_rows): (Vec<String>, &[Vec<String>]) = if first_row_is_header {
        (text_grid[0].clone(), &text_grid[1..])
    } else {
        (
            (0..col_count).map(|i| format!("Col {}", i + 1)).collect(),
            &text_grid[..],
        )
    };

    if data_rows.len() < 2 {
        return None;
    }

    // Identify columns (index >= 1) where at least half of data rows have numeric values.
    let mut numeric_cols = Vec::new();
    for c in 1..col_count {
        let num_hits = data_rows
            .iter()
            .filter(|r| parse_numeric_cell(&r[c]).is_some())
            .count();
        if num_hits >= 2 && num_hits * 2 >= data_rows.len() {
            numeric_cols.push(c);
        }
    }
    // Cap at 4 series to keep horizontal grouped bar charts crisp and legible.
    numeric_cols.truncate(4);
    if numeric_cols.is_empty() {
        return None;
    }

    let series_names: Vec<String> = numeric_cols
        .iter()
        .map(|&c| {
            let h = headers[c].trim();
            if h.is_empty() {
                format!("Series {}", c)
            } else {
                h.to_string()
            }
        })
        .collect();

    let mut max_abs = 0.0_f64;
    let mut categories = Vec::with_capacity(data_rows.len());
    for (ri, row) in data_rows.iter().enumerate() {
        let label = if row[0].trim().is_empty() {
            format!("#{}", ri + 1)
        } else {
            row[0].trim().to_string()
        };
        let mut values = Vec::with_capacity(numeric_cols.len());
        for &c in &numeric_cols {
            let raw = row[c].trim();
            if let Some(v) = parse_numeric_cell(raw) {
                max_abs = max_abs.max(v.abs());
                values.push(Some((v, raw.to_string())));
            } else {
                values.push(None);
            }
        }
        categories.push(TableChartCategory { label, values });
    }

    if max_abs <= 0.0 {
        return None;
    }

    Some(TableChartData {
        series_names,
        categories,
        max_abs,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MediaRefKind {
    Figure,
    Table,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaReference {
    pub kind: MediaRefKind,
    /// Human label as seen in text, e.g. `"Fig. 3.2"` or `"表 1"`.
    pub label: String,
    /// Extracted identifier, e.g. `"3.2"` or `"1"`.
    pub number: String,
}

/// Detect unlinked mentions of figures or tables inside a paragraph (`Fig. 1`, `Figure 2.3`,
/// `Table 4`, `图 3`, `表 2`) for Torto-style in-place `0` reference preview.
pub fn detect_media_reference(plain: &str) -> Option<MediaReference> {
    let lower = plain.to_ascii_lowercase();
    let patterns: &[(&str, MediaRefKind, &str)] = &[
        ("figure ", MediaRefKind::Figure, "Figure "),
        ("fig. ", MediaRefKind::Figure, "Fig. "),
        ("fig ", MediaRefKind::Figure, "Fig "),
        ("table ", MediaRefKind::Table, "Table "),
        ("tab. ", MediaRefKind::Table, "Tab. "),
    ];

    let mut best: Option<(usize, MediaReference)> = None;

    for (pat, kind, display_prefix) in patterns {
        let mut search_from = 0usize;
        while let Some(rel) = lower[search_from..].find(pat) {
            let start = search_from + rel;
            // Word boundary check before pattern
            let boundary_ok = start == 0
                || !lower[..start]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_ascii_alphanumeric());
            let after = &plain[start + pat.len()..];
            if boundary_ok && let Some(num) = take_ref_number(after) {
                let candidate = MediaReference {
                    kind: kind.clone(),
                    label: format!("{display_prefix}{num}"),
                    number: num,
                };
                if best.as_ref().is_none_or(|(pos, _)| start < *pos) {
                    best = Some((start, candidate));
                }
                break;
            }
            search_from = start + pat.len();
        }
    }

    // Also match Chinese `图 1` / `图1` / `表 2` / `表2`
    for (cjk_pat, kind) in [('图', MediaRefKind::Figure), ('表', MediaRefKind::Table)] {
        for (byte_idx, ch) in plain.char_indices() {
            if ch != cjk_pat {
                continue;
            }
            let after = plain[byte_idx + ch.len_utf8()..].trim_start();
            if let Some(num) = take_ref_number(after) {
                let candidate = MediaReference {
                    kind: kind.clone(),
                    label: format!("{cjk_pat} {num}"),
                    number: num,
                };
                if best.as_ref().is_none_or(|(pos, _)| byte_idx < *pos) {
                    best = Some((byte_idx, candidate));
                }
                break;
            }
        }
    }

    best.map(|(_, r)| r)
}

fn take_ref_number(s: &str) -> Option<String> {
    let trimmed = s.trim_start();
    let mut end = 0usize;
    let mut saw_digit = false;
    for (i, ch) in trimmed.char_indices() {
        if ch.is_ascii_digit() {
            saw_digit = true;
            end = i + ch.len_utf8();
        } else if matches!(ch, '.' | '-') && saw_digit {
            let rest = &trimmed[i + 1..];
            if rest.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                end = i + ch.len_utf8();
            } else {
                break;
            }
        } else {
            break;
        }
    }
    saw_digit.then(|| trimmed[..end].to_string())
}

/// Find the matching `Image`/`MathFigure` or `Table` block index in the chapter for a detected
/// `MediaReference`. Matches caption/alt text first, falling back to the Nth media block when
/// `reference.number` is a simple 1-based index.
pub fn find_referenced_block(
    blocks: &[ReaderBlock],
    reference: &MediaReference,
) -> Option<usize> {
    let num_needle = reference.number.to_ascii_lowercase();
    let is_kind = |blk: &ReaderBlock| match reference.kind {
        MediaRefKind::Figure => {
            matches!(blk.kind, BlockKind::Image { .. } | BlockKind::MathFigure { .. })
        }
        MediaRefKind::Table => matches!(blk.kind, BlockKind::Table { .. }),
    };

    let matches_caption = |text: &str| -> bool {
        let lower = text.to_ascii_lowercase();
        match reference.kind {
            MediaRefKind::Figure => {
                lower.contains(&format!("figure {num_needle}"))
                    || lower.contains(&format!("fig. {num_needle}"))
                    || lower.contains(&format!("fig {num_needle}"))
                    || text.contains(&format!("图{num_needle}"))
                    || text.contains(&format!("图 {num_needle}"))
            }
            MediaRefKind::Table => {
                lower.contains(&format!("table {num_needle}"))
                    || lower.contains(&format!("tab. {num_needle}"))
                    || text.contains(&format!("表{num_needle}"))
                    || text.contains(&format!("表 {num_needle}"))
            }
        }
    };

    // Pass 1: Match image alt text or immediate neighboring caption/heading block.
    for (idx, blk) in blocks.iter().enumerate() {
        if !is_kind(blk) {
            continue;
        }
        if let BlockKind::Image { alt, .. } = &blk.kind
            && matches_caption(alt)
        {
            return Some(idx);
        }
        if idx > 0 && matches_caption(&blocks[idx - 1].plain_text) {
            return Some(idx);
        }
        if idx + 1 < blocks.len() && matches_caption(&blocks[idx + 1].plain_text) {
            return Some(idx);
        }
    }

    // Pass 2: Fallback to Nth matching figure/table in the chapter (1-indexed).
    let matching_indices: Vec<usize> = blocks
        .iter()
        .enumerate()
        .filter_map(|(i, b)| is_kind(b).then_some(i))
        .collect();
    if let Ok(n) = reference.number.parse::<usize>()
        && n >= 1
        && n <= matching_indices.len()
    {
        return Some(matching_indices[n - 1]);
    }
    matching_indices.first().copied()
}

/// Extract unique 1-indexed passage citation numbers (`[§3]`, `[§ 12]`, `§5`) mentioned in an
/// AI assistant reply, preserving first-seen order.
pub fn extract_citation_numbers(text: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut rest = text;
    while let Some(pos) = rest.find('§') {
        let after = &rest[pos + '§'.len_utf8()..];
        let trimmed = after.trim_start();
        let digits_len = trimmed
            .bytes()
            .take_while(|b| b.is_ascii_digit())
            .count();
        if digits_len > 0
            && let Ok(n) = trimmed[..digits_len].parse::<usize>()
            && n >= 1
            && seen.insert(n)
        {
            out.push(n);
        }
        rest = after;
    }
    out
}

/// Build numbered `[§1] ...` chapter context centered around `focus_block` so Reader AI slash
/// commands produce grounded responses with clickable `[§N]` passage citations.
pub fn build_chapter_ai_context(
    blocks: &[ReaderBlock],
    focus_block: Option<usize>,
    max_chars: usize,
) -> String {
    if blocks.is_empty() {
        return String::new();
    }
    let center = focus_block.unwrap_or(0).min(blocks.len().saturating_sub(1));
    // Collect readable blocks around `center` (expanding outward to preserve reading order).
    let mut start = center.saturating_sub(4);
    let end = (center + 14).min(blocks.len());
    if start > 0 && end - start < 14 {
        start = end.saturating_sub(14);
    }

    let mut out = String::new();
    let mut total_chars = 0usize;
    for blk in &blocks[start..end] {
        let clean = blk.plain_text.trim();
        if clean.is_empty() {
            continue;
        }
        let marker = format!("[§{}] ", blk.index + 1);
        let remaining = max_chars.saturating_sub(total_chars + marker.len() + 2);
        if remaining < 40 {
            break;
        }
        let snippet: String = clean.chars().take(remaining).collect();
        out.push_str(&marker);
        out.push_str(&snippet);
        out.push_str("\n\n");
        total_chars += marker.len() + snippet.chars().count() + 2;
    }
    out.trim().to_string()
}

/// Recursively scan a folder (depth-bounded, ignoring hidden directories) and return sorted
/// supported book paths (`.epub`, `.pdf`).
pub fn collect_books_in_folder(dir: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        if depth > 16 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if let Some(name) = path.file_name().and_then(|n| n.to_str())
                && name.starts_with('.')
            {
                continue;
            }
            if path.is_dir() {
                walk(&path, depth + 1, out);
            } else if path.is_file() && readwise_core::books::supported_format(&path).is_some() {
                out.push(path);
            }
        }
    }

    let mut books = Vec::new();
    walk(dir, 0, &mut books);
    books.sort();
    books
}

/// Fast header-only image dimension parser supporting PNG, JPEG, GIF, WebP, and SVG.
pub fn probe_image_bytes_dimensions(buf: &[u8]) -> Option<(u32, u32)> {
    // 1. PNG (`\x89PNG\r\n\x1a\n` + IHDR at bytes 16..24)
    if buf.len() >= 24 && &buf[..8] == b"\x89PNG\r\n\x1a\n" {
        let w = u32::from_be_bytes([buf[16], buf[17], buf[18], buf[19]]);
        let h = u32::from_be_bytes([buf[20], buf[21], buf[22], buf[23]]);
        if w > 0 && h > 0 {
            return Some((w, h));
        }
    }

    // 2. GIF (`GIF87a` / `GIF89a`, little-endian u16 at bytes 6..10)
    if buf.len() >= 10 && (&buf[..6] == b"GIF87a" || &buf[..6] == b"GIF89a") {
        let w = u16::from_le_bytes([buf[6], buf[7]]) as u32;
        let h = u16::from_le_bytes([buf[8], buf[9]]) as u32;
        if w > 0 && h > 0 {
            return Some((w, h));
        }
    }

    // 3. WebP (`RIFF....WEBP` -> VP8X / VP8L / VP8 )
    if buf.len() >= 30 && &buf[..4] == b"RIFF" && &buf[8..12] == b"WEBP" {
        match &buf[12..16] {
            b"VP8X" => {
                let w = 1 + (buf[24] as u32 | ((buf[25] as u32) << 8) | ((buf[26] as u32) << 16));
                let h = 1 + (buf[27] as u32 | ((buf[28] as u32) << 8) | ((buf[29] as u32) << 16));
                if w > 0 && h > 0 {
                    return Some((w, h));
                }
            }
            b"VP8L" if buf[20] == 0x2F => {
                let bits = u32::from_le_bytes([buf[21], buf[22], buf[23], buf[24]]);
                let w = (bits & 0x3FFF) + 1;
                let h = ((bits >> 14) & 0x3FFF) + 1;
                if w > 0 && h > 0 {
                    return Some((w, h));
                }
            }
            b"VP8 " if buf[23] == 0x9D && buf[24] == 0x01 && buf[25] == 0x2A => {
                let w = (u16::from_le_bytes([buf[26], buf[27]]) & 0x3FFF) as u32;
                let h = (u16::from_le_bytes([buf[28], buf[29]]) & 0x3FFF) as u32;
                if w > 0 && h > 0 {
                    return Some((w, h));
                }
            }
            _ => {}
        }
    }

    // 4. JPEG (`FF D8` -> walk markers to SOF0..SOF15)
    if buf.len() >= 4 && buf[0] == 0xFF && buf[1] == 0xD8 {
        let mut i = 2usize;
        while i + 3 < buf.len() {
            if buf[i] != 0xFF {
                i += 1;
                continue;
            }
            while i < buf.len() && buf[i] == 0xFF {
                i += 1;
            }
            if i >= buf.len() {
                break;
            }
            let marker = buf[i];
            i += 1;
            // Standalone markers with no length field
            if matches!(marker, 0x00 | 0x01 | 0xD0..=0xD9) {
                if marker == 0xD9 {
                    break;
                }
                continue;
            }
            if marker == 0xDA || i + 1 >= buf.len() {
                break;
            }
            let seg_len = u16::from_be_bytes([buf[i], buf[i + 1]]) as usize;
            if seg_len < 2 || i + seg_len > buf.len() {
                break;
            }
            let is_sof = matches!(
                marker,
                0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
            );
            if is_sof && seg_len >= 7 {
                let h = u16::from_be_bytes([buf[i + 3], buf[i + 4]]) as u32;
                let w = u16::from_be_bytes([buf[i + 5], buf[i + 6]]) as u32;
                if w > 0 && h > 0 {
                    return Some((w, h));
                }
            }
            i += seg_len;
        }
    }

    // 5. SVG (`viewBox="minX minY w h"` or `width` / `height`)
    if let Ok(head) = std::str::from_utf8(&buf[..buf.len().min(4096)])
        && let Some(svg_pos) = head.find("<svg")
        && let Some(tag_end) = head[svg_pos..].find('>')
    {
        let tag = &head[svg_pos..=svg_pos + tag_end];
        if let Some(vb) = extract_svg_attr(tag, "viewBox") {
            let nums: Vec<f32> = vb
                .split(|c: char| c.is_whitespace() || c == ',')
                .filter_map(|t| t.parse::<f32>().ok())
                .collect();
            if nums.len() >= 4 && nums[2] > 0.0 && nums[3] > 0.0 {
                return Some((nums[2].round().max(1.0) as u32, nums[3].round().max(1.0) as u32));
            }
        }
        let parse_len = |s: &str| -> Option<u32> {
            let num: String = s
                .trim()
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            num.parse::<f32>()
                .ok()
                .filter(|v| *v > 0.0)
                .map(|v| v.round().max(1.0) as u32)
        };
        if let (Some(w_s), Some(h_s)) = (
            extract_svg_attr(tag, "width"),
            extract_svg_attr(tag, "height"),
        ) && let (Some(w), Some(h)) = (parse_len(&w_s), parse_len(&h_s))
        {
            return Some((w, h));
        }
    }

    None
}

fn extract_svg_attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let needle = format!("{}=", name.to_ascii_lowercase());
    let pos = lower.find(&needle)?;
    let rest = tag[pos + needle.len()..].trim_start();
    let quote = rest.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let inner = &rest[1..];
    let end = inner.find(quote)?;
    Some(inner[..end].to_string())
}

/// Normalize a local/remote image source for NSH `ImageSrc`:
/// keeps `http://`, `https://`, `data:` as-is, and passes raw filesystem paths directly
/// (avoiding `file://` URL encoding pitfalls on spaces, `#`, `%`, or Unicode filenames).
pub fn normalize_image_uri(src: &str) -> String {
    let trimmed = src.trim();
    if trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("data:")
    {
        return trimmed.to_string();
    }
    if let Some(rest) = trimmed.strip_prefix("file://") {
        return rest.to_string();
    }
    trimmed.to_string()
}

/// Cached header-only dimension lookup for a local image path (or `file://` URI).
pub fn probe_image_dimensions(src: &str) -> Option<(u32, u32)> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<(u32, u32)>>>> = OnceLock::new();
    let normalized = normalize_image_uri(src);
    if normalized.starts_with("http://")
        || normalized.starts_with("https://")
        || normalized.starts_with("data:")
    {
        return None;
    }

    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(hit) = guard.get(&normalized)
    {
        return *hit;
    }

    let dims = std::fs::File::open(&normalized).ok().and_then(|mut file| {
        let mut buf = vec![0u8; 64 * 1024];
        let n = file.read(&mut buf).ok()?;
        buf.truncate(n);
        probe_image_bytes_dimensions(&buf)
    });

    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 2048 {
            guard.clear();
        }
        guard.insert(normalized, dims);
    }
    dims
}

/// Compute the displayed `(width, height)` of an image with `natural` pixel dimensions inside
/// `(max_w, max_h)`, preserving aspect ratio and NEVER upscaling small icons beyond 1:1 size.
pub fn fit_image_size(natural: Option<(u32, u32)>, max_w: f32, max_h: f32) -> (f32, f32) {
    let max_w = max_w.max(80.0);
    let max_h = max_h.max(40.0);
    let Some((nw, nh)) = natural.filter(|(w, h)| *w > 0 && *h > 0) else {
        let w = 640.0_f32.min(max_w);
        let h = (w * (400.0 / 640.0)).min(max_h);
        return (w, h);
    };
    let (nw, nh) = (nw as f32, nh as f32);
    let scale = (max_w / nw).min(max_h / nh).min(1.0);
    ((nw * scale).max(1.0), (nh * scale).max(1.0))
}

/// Compute the displayed height of an image with `natural` size inside a `(max_w, max_h)` box.
pub fn fit_image_height(natural: Option<(u32, u32)>, max_w: f32, max_h: f32) -> f32 {
    fit_image_size(natural, max_w, max_h).1
}

// ---------------------------------------------------------------------------
// Torto-inspired Publishing Typography Engine:
// - 01.2 English auto-hyphenation + Knuth-Plass global line-breaking for justified paragraphs
// - 01.3 CJK punctuation compression (标点挤压), kinsoku (避头尾), and CJK-Latin auto-spacing
// ---------------------------------------------------------------------------

/// Synthetic Unicode hyphen used exclusively for auto-hyphenated line breaks so selection,
/// copy, search, and highlight matching can losslessly rejoin broken English words without
/// ever touching genuine source hyphens (`-`).
pub const SYNTHETIC_HYPHEN: char = '\u{2010}';
/// Unicode Line Separator (CoreText justifies lines ending in `U+2028` cleanly to full width).
pub const LINE_SEP: char = '\u{2028}';
/// Thin space (~1/5 em) inserted automatically between adjacent CJK ideographs and ASCII runs.
pub const CJK_LATIN_SPACE: char = '\u{2009}';
/// Zero-width Word Joiner enforcing Chinese kinsoku (避头尾) at tricky script boundaries.
pub const WORD_JOINER: char = '\u{2060}';

/// Losslessly strip all synthetic display-only typography markers from selected or copied text
/// so `plain_text` highlight UTF-8 offsets, word lookups, notes, and AI quotes stay exact.
pub fn strip_typography_artifacts(input: &str) -> String {
    if !input.chars().any(|c| {
        matches!(
            c,
            SYNTHETIC_HYPHEN | LINE_SEP | CJK_LATIN_SPACE | WORD_JOINER | '\u{00AD}' | '\u{FFFC}'
        )
    }) {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            SYNTHETIC_HYPHEN if chars.peek() == Some(&LINE_SEP) => {
                // Rejoin auto-hyphenated English word (`imple‐\u{2028}mentation` -> `implementation`)
                chars.next();
            }
            LINE_SEP | CJK_LATIN_SPACE | WORD_JOINER | '\u{00AD}' | '\u{FFFC}' => {}
            _ => out.push(ch),
        }
    }
    out
}

pub fn is_cjk_ideograph(ch: char) -> bool {
    matches!(
        ch as u32,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x2A6DF
    )
}

pub fn is_cjk_opening_punct(ch: char) -> bool {
    matches!(
        ch,
        '（' | '《' | '【' | '『' | '「' | '“' | '‘' | '〈' | '〔' | '〖'
    )
}

pub fn is_cjk_closing_punct(ch: char) -> bool {
    matches!(
        ch,
        '。' | '，' | '、' | '；' | '：' | '！' | '？' | '）' | '》' | '】' | '』' | '」' | '”' | '’' | '〉' | '〕' | '〗'
    )
}

fn is_latin_or_digit(ch: char) -> bool {
    ch.is_ascii_alphanumeric()
}

fn needs_cjk_latin_gap(left: char, right: char) -> bool {
    (is_cjk_ideograph(left) && is_latin_or_digit(right))
        || (is_latin_or_digit(left) && is_cjk_ideograph(right))
}

/// Optical kerning squeeze (in `em`, negative = tighten) when two full-width CJK punctuation
/// glyphs meet consecutively (CLREQ / GB/T 15834 standard).
fn cjk_punct_pair_squeeze_em(left: char, right: char) -> f32 {
    if is_cjk_closing_punct(left) && is_cjk_opening_punct(right) {
        // e.g. `，“`, `。”`, `：《`, `）（`, `、《` — two empty half-em boxes collide
        -0.44
    } else if is_cjk_closing_punct(left) && is_cjk_closing_punct(right) {
        // e.g. `。”`, `？）`, `》，`, `”。` — first mark has trailing half-em whitespace
        -0.36
    } else if is_cjk_opening_punct(left) && is_cjk_opening_punct(right) {
        // e.g. `“《`, `（“`, `『「` — second mark has leading half-em whitespace
        -0.34
    } else {
        0.0
    }
}

/// A formatted display run emitted by `format_cjk_typography_runs`.
/// `squeeze_em == 0.0` uses default font kerning; negative values apply CoreText optical
/// kerning (`kCTKernAttributeName`) on a single compressed full-width CJK punctuation mark.
#[derive(Clone, Debug, PartialEq)]
pub struct StyledTextRun {
    pub text: String,
    pub squeeze_em: f32,
}

/// Apply Chinese punctuation optical compression (标点挤压), kinsoku (避头尾), and CJK-Latin
/// auto-spacing (中西混排微距) cleanly without mutating the underlying `plain_text`.
pub fn format_cjk_typography_runs(
    input: &str,
    prev_char: Option<char>,
    next_char: Option<char>,
) -> Vec<StyledTextRun> {
    if input.is_empty() {
        return Vec::new();
    }
    let chars: Vec<char> = input.chars().collect();
    let mut runs: Vec<StyledTextRun> = Vec::new();
    let mut buf = String::with_capacity(input.len() + 8);

    // Inter-node leading CJK-Latin boundary spacing (e.g. `Ruby("Rust")` followed by `Text("语言")`)
    if let (Some(prev), Some(&first)) = (prev_char, chars.first())
        && needs_cjk_latin_gap(prev, first)
    {
        buf.push(CJK_LATIN_SPACE);
    }

    for i in 0..chars.len() {
        let ch = chars[i];
        let next = chars.get(i + 1).copied().or(next_char);
        let squeeze = next.map_or(0.0, |n| cjk_punct_pair_squeeze_em(ch, n));

        if squeeze != 0.0 {
            if !buf.is_empty() {
                runs.push(StyledTextRun {
                    text: std::mem::take(&mut buf),
                    squeeze_em: 0.0,
                });
            }
            runs.push(StyledTextRun {
                text: ch.to_string(),
                squeeze_em: squeeze,
            });
        } else {
            buf.push(ch);
        }

        if let Some(n) = chars.get(i + 1).copied() {
            if needs_cjk_latin_gap(ch, n) {
                buf.push(CJK_LATIN_SPACE);
            }
            // Keep Chinese double dashes (`——`) and double ellipses (`……`) indivisible across lines.
            // Standard CJK opening/closing kinsoku (`（《“`, `。，？”`) is handled natively by
            // CoreText UAX #14 without inserting invisible characters into copied Chinese prose.
            if matches!((ch, n), ('—', '—') | ('…', '…')) {
                buf.push(WORD_JOINER);
            }
        }
    }

    if !buf.is_empty() {
        runs.push(StyledTextRun {
            text: buf,
            squeeze_em: 0.0,
        });
    }
    runs
}

// ---------------------------------------------------------------------------
// 01.2 English Syllable Hyphenator + CoreText-Exact Knuth-Plass Justification
// ---------------------------------------------------------------------------

fn is_ascii_vowel(b: u8) -> bool {
    matches!(b, b'a' | b'e' | b'i' | b'o' | b'u' | b'y')
}

fn has_ascii_vowel(slice: &[u8]) -> bool {
    slice.iter().any(|&b| is_ascii_vowel(b))
}

fn is_inseparable_pair(a: u8, b: u8) -> bool {
    matches!(
        (a, b),
        (b'c', b'h')
            | (b's', b'h')
            | (b't', b'h')
            | (b'p', b'h')
            | (b'w', b'h')
            | (b'g', b'h')
            | (b'c', b'k')
            | (b'n', b'g')
            | (b'q', b'u')
            | (b't', b'r')
            | (b'd', b'r')
            | (b'c', b'r')
            | (b'b', b'r')
            | (b'p', b'r')
            | (b'g', b'r')
            | (b'f', b'r')
            | (b'p', b'l')
            | (b'b', b'l')
            | (b'c', b'l')
            | (b'f', b'l')
            | (b'g', b'l')
            | (b's', b'l')
            | (b's', b't')
            | (b's', b'p')
            | (b's', b'c')
            | (b's', b'k')
            | (b's', b'm')
            | (b's', b'n')
            | (b's', b'w')
    )
}

fn is_valid_onset_triple(a: u8, b: u8, c: u8) -> bool {
    matches!(
        (a, b, c),
        (b's', b't', b'r')
            | (b's', b'p', b'r')
            | (b's', b'c', b'r')
            | (b's', b'p', b'l')
            | (b't', b'h', b'r')
            | (b'c', b'h', b'r')
            | (b's', b'q', b'u')
    )
}

/// Compute clean typographic English hyphenation break positions (byte indices inside `word`).
/// Enforces `left_min >= 3`, `right_min >= 3`, skips short words (`< 7`), ALLCAPS acronyms,
/// camelCase identifiers, and non-alphabetic tokens.
pub fn hyphenate_english_word_points(word: &str) -> Vec<usize> {
    let bytes = word.as_bytes();
    let len = bytes.len();
    if len < 7 || !bytes.iter().all(u8::is_ascii_alphabetic) {
        return Vec::new();
    }
    // Skip ALLCAPS acronyms (`HTTP`, `OBSERVABILITY`) and internal camelCase (`HashMap`)
    let upper_count = bytes.iter().filter(|b| b.is_ascii_uppercase()).count();
    if upper_count > 1 || (upper_count == 1 && !bytes[0].is_ascii_uppercase()) {
        return Vec::new();
    }

    let lower: Vec<u8> = bytes.iter().map(u8::to_ascii_lowercase).collect();
    let mut raw_points: Vec<usize> = Vec::new();

    // 1. Clean morphological prefix boundaries
    const PREFIXES: &[&[u8]] = &[
        b"counter", b"pseudo", b"extra", b"infra", b"inter", b"intra", b"macro", b"micro",
        b"multi", b"proto", b"super", b"trans", b"ultra", b"under", b"cyber", b"hyper", b"anti",
        b"auto", b"fore", b"meta", b"mono", b"over", b"poly", b"post", b"semi", b"tele", b"dis",
        b"mis", b"non", b"out", b"pre", b"sub",
    ];
    for &pre in PREFIXES {
        if lower.starts_with(pre) && len - pre.len() >= 3 && has_ascii_vowel(&lower[pre.len()..]) {
            raw_points.push(pre.len());
            break;
        }
    }

    // 2. Clean morphological suffix boundaries
    const SUFFIXES: &[&[u8]] = &[
        b"graphy", b"metric", b"ology", b"scope", b"ation", b"ition", b"ative", b"itive",
        b"ments", b"ships", b"wards", b"hood", b"less", b"like", b"ment", b"ness", b"ship",
        b"sion", b"tion", b"ward", b"ware", b"wise", b"able", b"ible", b"ally", b"ance", b"ence",
        b"ical", b"ious", b"eous", b"ing", b"ish", b"ism", b"ist", b"ity", b"ive", b"ize", b"ise",
        b"ous", b"ful", b"ant", b"ent",
    ];
    for &suf in SUFFIXES {
        if lower.ends_with(suf) && len - suf.len() >= 3 && has_ascii_vowel(&lower[..len - suf.len()])
        {
            let cut = len - suf.len();
            // Avoid awkward breaks like `ac-tion` where stem ends with `t`/`s` before `tion`/`sion`
            if (suf == b"ation" || suf == b"ition") && cut >= 3 {
                raw_points.push(cut);
                if cut + 1 <= len - 3 {
                    raw_points.push(cut + 1); // `im-ple-men-ta-tion` -> also allow `ta-tion`
                }
            } else {
                raw_points.push(cut);
            }
            break;
        }
    }

    // 3. Syllabic VCCV / VCCCV / VCV rules across vowel clusters
    let mut vowel_spans: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < len {
        if is_ascii_vowel(lower[i]) {
            let start = i;
            while i < len && is_ascii_vowel(lower[i]) {
                i += 1;
            }
            vowel_spans.push((start, i));
        } else {
            i += 1;
        }
    }

    for pair in vowel_spans.windows(2) {
        let (_, v1_end) = pair[0];
        let (v2_start, _) = pair[1];
        let c_len = v2_start.saturating_sub(v1_end);
        let split = match c_len {
            0 => None,
            1 => {
                // VCV: keep `x` with left vowel (`ex-am-ple`); otherwise break before single consonant
                if lower[v1_end] == b'x' {
                    Some(v1_end + 1)
                } else {
                    Some(v1_end)
                }
            }
            2 => {
                let (c0, c1) = (lower[v1_end], lower[v1_end + 1]);
                if is_inseparable_pair(c0, c1) {
                    Some(v1_end)
                } else {
                    Some(v1_end + 1)
                }
            }
            _ => {
                // 3+ consonants: preserve valid 3- or 2-letter onset blend on the right syllable
                let last3 = v2_start - 3;
                let last2 = v2_start - 2;
                if is_valid_onset_triple(lower[last3], lower[last3 + 1], lower[last3 + 2]) {
                    Some(last3)
                } else if is_inseparable_pair(lower[last2], lower[last2 + 1]) {
                    Some(last2)
                } else {
                    Some(v1_end + 1)
                }
            }
        };
        if let Some(pos) = split {
            raw_points.push(pos);
        }
    }

    raw_points.sort_unstable();
    raw_points.dedup();

    // Filter to enforce `left_min >= 3`, `right_min >= 3`, minimum 2-char syllable pieces,
    // and at least one vowel in every resulting piece (no vowelless orphan chunks).
    let mut valid: Vec<usize> = Vec::new();
    for pos in raw_points {
        if pos < 3 || pos + 3 > len {
            continue;
        }
        if let Some(&prev) = valid.last()
            && pos - prev < 2
        {
            continue;
        }
        // Reject splitting inside an inseparable digraph (`th`, `ch`, `sh`, `ck`, `qu`, `ng`)
        if is_inseparable_pair(lower[pos - 1], lower[pos])
            && matches!(
                (lower[pos - 1], lower[pos]),
                (b'c', b'h')
                    | (b's', b'h')
                    | (b't', b'h')
                    | (b'p', b'h')
                    | (b'w', b'h')
                    | (b'g', b'h')
                    | (b'c', b'k')
                    | (b'n', b'g')
                    | (b'q', b'u')
            )
        {
            continue;
        }
        let seg_start = valid.last().copied().unwrap_or(0);
        if !has_ascii_vowel(&lower[seg_start..pos]) || !has_ascii_vowel(&lower[pos..]) {
            continue;
        }
        // Avoid trailing silent `e` pseudo-syllables like `manag-ed` / `figur-es`
        let tail = &lower[pos..];
        if tail.len() == 3 && tail[0] == b'e' && matches!(tail[1], b'd' | b's') {
            continue;
        }
        valid.push(pos);
    }
    valid
}

/// Exact cached per-font ASCII advance table (`0x20..=0x7E` plus `U+2010` hyphen at index 95).
#[derive(Clone, Copy)]
struct FontAdvanceTable {
    ascii: [f32; 95],
    hyphen: f32,
    em: f32,
}

impl FontAdvanceTable {
    fn char_width(&self, ch: char) -> f32 {
        let code = ch as u32;
        if (0x20..=0x7E).contains(&code) {
            self.ascii[(code - 0x20) as usize]
        } else if ch == SYNTHETIC_HYPHEN {
            self.hyphen
        } else if ch == '\u{3000}' {
            self.em
        } else if ch == CJK_LATIN_SPACE {
            self.em * 0.22
        } else if ch == WORD_JOINER || ch == '\u{00AD}' || ch == LINE_SEP {
            0.0
        } else if is_cjk_ideograph(ch) || is_cjk_opening_punct(ch) || is_cjk_closing_punct(ch) {
            self.em
        } else if ch.is_ascii() {
            self.em * 0.52
        } else {
            // Curly quotes, em-dash, accented Latin
            match ch {
                '—' | '…' => self.em,
                '–' => self.em * 0.60,
                '“' | '”' | '‘' | '’' => self.em * 0.42,
                _ => self.em * 0.56,
            }
        }
    }

    fn str_width(&self, s: &str) -> f32 {
        s.chars().map(|c| self.char_width(c)).sum()
    }
}

fn primary_font_name(font_stack: &str) -> &str {
    let first = font_stack.split(',').next().unwrap_or("Georgia").trim();
    match first {
        "-apple-system" | "SF Pro Text" => "Helvetica Neue",
        "serif" => "Georgia",
        "sans-serif" => "Helvetica Neue",
        other => other,
    }
}

fn fallback_advance_table(font_size: f32, bold: bool) -> FontAdvanceTable {
    let scale = font_size * if bold { 1.04 } else { 1.0 };
    let mut ascii = [scale * 0.52; 95];
    for c in 0x20u8..=0x7Eu8 {
        let w = match c {
            b' ' => 0.27,
            b'i' | b'l' | b'I' | b'!' | b'.' | b',' | b':' | b';' | b'\'' | b'|' => 0.28,
            b'f' | b'j' | b'r' | b't' | b'(' | b')' | b'[' | b']' | b'-' => 0.34,
            b'm' | b'w' | b'M' | b'W' | b'@' | b'%' => 0.80,
            b'A'..=b'Z' => 0.66,
            b'0'..=b'9' => 0.54,
            _ => 0.50,
        };
        ascii[(c - 0x20) as usize] = w * scale;
    }
    FontAdvanceTable {
        ascii,
        hyphen: 0.34 * scale,
        em: scale,
    }
}

#[cfg(target_os = "macos")]
fn measure_macos_coretext_advances(font_name: &str, font_size: f32, bold: bool) -> FontAdvanceTable {
    use std::ffi::c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGSize {
        width: f64,
        height: f64,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithBytes(
            alloc: *const c_void,
            bytes: *const u8,
            num_bytes: isize,
            encoding: u32,
            is_external_rep: u8,
        ) -> *const c_void;
        fn CFRelease(cf: *const c_void);
    }

    #[link(name = "CoreText", kind = "framework")]
    unsafe extern "C" {
        fn CTFontCreateWithName(
            name: *const c_void,
            size: f64,
            matrix: *const c_void,
        ) -> *const c_void;
        fn CTFontGetGlyphsForCharacters(
            font: *const c_void,
            characters: *const u16,
            glyphs: *mut u16,
            count: isize,
        ) -> u8;
        fn CTFontGetAdvancesForGlyphs(
            font: *const c_void,
            orientation: u32,
            glyphs: *const u16,
            advances: *mut CGSize,
            count: isize,
        ) -> f64;
    }

    const UTF8_ENCODING: u32 = 0x0800_0100;
    let fallback = fallback_advance_table(font_size, bold);
    let bold_mul = if bold { 1.045_f32 } else { 1.0_f32 };

    unsafe {
        let cf_name = CFStringCreateWithBytes(
            std::ptr::null(),
            font_name.as_ptr(),
            font_name.len() as isize,
            UTF8_ENCODING,
            0,
        );
        if cf_name.is_null() {
            return fallback;
        }
        let ct_font = CTFontCreateWithName(cf_name, font_size as f64, std::ptr::null());
        CFRelease(cf_name);
        if ct_font.is_null() {
            return fallback;
        }

        let mut chars = [0u16; 96];
        for i in 0..95 {
            chars[i] = (0x20 + i) as u16;
        }
        chars[95] = SYNTHETIC_HYPHEN as u16;

        let mut glyphs = [0u16; 96];
        let mut advances = [CGSize {
            width: 0.0,
            height: 0.0,
        }; 96];
        let _ = CTFontGetGlyphsForCharacters(ct_font, chars.as_ptr(), glyphs.as_mut_ptr(), 96);
        let _ = CTFontGetAdvancesForGlyphs(
            ct_font,
            0,
            glyphs.as_ptr(),
            advances.as_mut_ptr(),
            96,
        );
        CFRelease(ct_font);

        let mut ascii = fallback.ascii;
        for i in 0..95 {
            let w = advances[i].width as f32;
            if w > 0.5 && w.is_finite() {
                ascii[i] = w * bold_mul;
            }
        }
        let hyph = advances[95].width as f32;
        let hyphen = if hyph > 0.5 && hyph.is_finite() {
            hyph * bold_mul
        } else {
            ascii[(b'-' - 0x20) as usize]
        };

        FontAdvanceTable {
            ascii,
            hyphen,
            em: font_size * bold_mul,
        }
    }
}

fn font_advance_table(font_stack: &str, font_size: f32, bold: bool) -> FontAdvanceTable {
    static CACHE: OnceLock<Mutex<HashMap<(String, u32, bool), FontAdvanceTable>>> = OnceLock::new();
    let name = primary_font_name(font_stack);
    let key = (name.to_string(), (font_size * 10.0).round() as u32, bold);
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = cache.lock()
        && let Some(&tbl) = g.get(&key)
    {
        return tbl;
    }
    #[cfg(target_os = "macos")]
    let tbl = measure_macos_coretext_advances(name, font_size, bold);
    #[cfg(not(target_os = "macos"))]
    let tbl = fallback_advance_table(font_size, bold);
    if let Ok(mut g) = cache.lock() {
        g.insert(key, tbl);
    }
    tbl
}

#[derive(Clone, Debug)]
enum KpItem {
    /// Non-breakable glyph fragment.
    Box { width: f32 },
    /// Stretchable whitespace between words (eligible line break mapped to `(node_idx, end)`).
    Glue {
        width: f32,
        stretch: f32,
        shrink: f32,
        node_idx: usize,
        end: usize,
    },
    /// Optional break point (synthetic English syllable hyphen or existing real hyphen).
    Penalty {
        width: f32,
        cost: f32,
        flagged: bool,
        synthetic_hyphen: bool,
        node_idx: usize,
        split_at: usize,
    },
}

/// Apply Knuth-Plass global optimal line-breaking with English auto-hyphenation (`01.2`) to a
/// justified paragraph's `InlineNode`s.
///
/// Returns `Some(rewritten_inlines)` only when hyphenation or global balancing measurably
/// improves word-spacing uniformity; returns `None` when natural breaks already flow cleanly
/// or when the paragraph contains non-text inline widgets (`Ruby`, `MathFormula`, images).
pub fn knuth_plass_justify_inlines(
    inlines: &[InlineNode],
    col_width_px: f32,
    font_stack: &str,
    font_size: f32,
    bold_body: bool,
    indent_first_line: bool,
) -> Option<Vec<InlineNode>> {
    if col_width_px < 180.0 || inlines.is_empty() {
        return None;
    }
    // Only operate on pure-text paragraphs (no inline Ruby boxes, math SVGs, or inline images
    // whose dynamic box widths cannot be predicted by font glyph advances alone).
    let mut total_chars = 0usize;
    let mut ascii_alpha = 0usize;
    let mut has_long_english_word = false;
    for node in inlines {
        match node {
            InlineNode::Text { text, .. } => {
                total_chars += text.chars().count();
                let mut cur_ascii = 0usize;
                for ch in text.chars() {
                    if ch.is_ascii_alphabetic() {
                        ascii_alpha += 1;
                        cur_ascii += 1;
                        if cur_ascii >= 7 {
                            has_long_english_word = true;
                        }
                    } else {
                        cur_ascii = 0;
                    }
                }
            }
            _ => return None,
        }
    }
    if total_chars < 55 || !has_long_english_word || ascii_alpha * 100 / total_chars.max(1) < 50 {
        return None;
    }

    let tbl = font_advance_table(font_stack, font_size, bold_body);
    // Reserve a conservative 2.2% width margin so CoreText kerning/bold fallback never wraps
    // prematurely ahead of our chosen `\u{2028}` break points.
    let target_w = (col_width_px * 0.978).max(120.0);
    let first_line_indent = if indent_first_line { font_size * 2.0 } else { 0.0 };

    // 1. Build Knuth-Plass item stream preserving exact `(node_idx, byte_offset)` coordinates.
    let mut items: Vec<KpItem> = Vec::with_capacity(total_chars / 3);
    for (node_idx, node) in inlines.iter().enumerate() {
        let InlineNode::Text { text, style, .. } = node else {
            continue;
        };
        let node_tbl = if style.bold && !bold_body {
            font_advance_table(font_stack, font_size, true)
        } else if style.code {
            font_advance_table("SF Mono", font_size * 0.86, false)
        } else {
            tbl
        };
        let bytes = text.as_bytes();
        let mut pos = 0usize;
        while pos < text.len() {
            let ch = text[pos..].chars().next().unwrap();
            if ch.is_whitespace() {
                while pos < text.len() {
                    let c = text[pos..].chars().next().unwrap();
                    if c.is_whitespace() {
                        pos += c.len_utf8();
                    } else {
                        break;
                    }
                }
                let space_w = node_tbl.char_width(' ');
                items.push(KpItem::Glue {
                    width: space_w,
                    stretch: space_w * 0.55,
                    shrink: space_w * 0.22,
                    node_idx,
                    end: pos,
                });
            } else {
                let tok_start = pos;
                while pos < text.len() {
                    let c = text[pos..].chars().next().unwrap();
                    if c.is_whitespace() {
                        break;
                    }
                    pos += c.len_utf8();
                }
                let tok = &text[tok_start..pos];

                // Keep inline code tokens atomic (never hyphenate identifiers).
                if style.code {
                    items.push(KpItem::Box {
                        width: node_tbl.str_width(tok),
                    });
                    continue;
                }

                // Split token on existing real hyphens (`trade-offs`) first, then hyphenate
                // alphabetic word cores (`implementation`, `observability`, etc.).
                let mut sub_start = 0usize;
                for (rel_idx, &b) in bytes[tok_start..pos].iter().enumerate() {
                    if b == b'-' && rel_idx >= 2 && rel_idx + 2 < tok.len() {
                        let piece = &tok[sub_start..=rel_idx];
                        push_word_with_hyphenation(
                            &mut items,
                            piece,
                            node_idx,
                            tok_start + sub_start,
                            &node_tbl,
                        );
                        items.push(KpItem::Penalty {
                            width: 0.0,
                            cost: 22.0,
                            flagged: true,
                            synthetic_hyphen: false,
                            node_idx,
                            split_at: tok_start + rel_idx + 1,
                        });
                        sub_start = rel_idx + 1;
                    }
                }
                if sub_start < tok.len() {
                    push_word_with_hyphenation(
                        &mut items,
                        &tok[sub_start..],
                        node_idx,
                        tok_start + sub_start,
                        &node_tbl,
                    );
                }
            }
        }
    }

    if items.len() < 4 {
        return None;
    }

    // Add forced end-of-paragraph finishing glue + penalty (TeX canonical finishing triple).
    let n_content = items.len();

    // Precompute prefix sums of (width, stretch, shrink) for O(1) line measurements.
    let mut sum_w = vec![0.0_f32; n_content + 1];
    let mut sum_y = vec![0.0_f32; n_content + 1];
    let mut sum_z = vec![0.0_f32; n_content + 1];
    for (i, item) in items.iter().enumerate() {
        let (dw, dy, dz) = match *item {
            KpItem::Box { width, .. } => (width, 0.0, 0.0),
            KpItem::Glue {
                width,
                stretch,
                shrink,
                ..
            } => (width, stretch, shrink),
            KpItem::Penalty { .. } => (0.0, 0.0, 0.0),
        };
        sum_w[i + 1] = sum_w[i] + dw;
        sum_y[i + 1] = sum_y[i] + dy;
        sum_z[i + 1] = sum_z[i] + dz;
    }

    // If the entire paragraph already fits on 1 line, nothing to optimize.
    if sum_w[n_content] + first_line_indent <= target_w {
        return None;
    }

    // Candidate break indices: index `0` is start-of-paragraph; index `k` (1..=n_content) means
    // breaking AT `items[k - 1]` (if Glue or Penalty), or at `n_content` (end of paragraph).
    let mut breaks: Vec<usize> = Vec::with_capacity(n_content / 2 + 2);
    breaks.push(0);
    for (idx, item) in items.iter().enumerate() {
        match item {
            KpItem::Glue { .. } if idx > 0 && matches!(items[idx - 1], KpItem::Box { .. }) => {
                breaks.push(idx + 1);
            }
            KpItem::Penalty { .. } => {
                breaks.push(idx + 1);
            }
            _ => {}
        }
    }
    if *breaks.last().unwrap() != n_content {
        breaks.push(n_content);
    }

    let m = breaks.len();
    let mut dp_cost = vec![f64::INFINITY; m];
    let mut dp_prev = vec![0usize; m];
    let mut dp_flagged = vec![false; m];
    dp_cost[0] = 0.0;

    for bi in 1..m {
        let end_idx = breaks[bi];
        let is_last_line = bi == m - 1;
        let (pen_w, pen_cost, is_flagged) = if is_last_line {
            (0.0_f32, 0.0_f32, false)
        } else {
            match items[end_idx - 1] {
                KpItem::Glue { .. } => (0.0, 0.0, false),
                KpItem::Penalty {
                    width,
                    cost,
                    flagged,
                    ..
                } => (width, cost, flagged),
                KpItem::Box { .. } => (0.0, 0.0, false),
            }
        };

        let mut best_cost = f64::INFINITY;
        let mut best_prev = 0usize;

        for pi in (0..bi).rev() {
            if !dp_cost[pi].is_finite() {
                continue;
            }
            // Start of line skips leading glue right after previous break.
            let mut start_idx = breaks[pi];
            while start_idx < end_idx && matches!(items[start_idx], KpItem::Glue { .. }) {
                start_idx += 1;
            }
            // End of line excludes the trailing glue at the break point itself.
            let content_end = if !is_last_line && matches!(items[end_idx - 1], KpItem::Glue { .. })
            {
                end_idx - 1
            } else {
                end_idx
            };
            if start_idx >= content_end {
                continue;
            }

            let avail_w = if pi == 0 {
                (target_w - first_line_indent).max(80.0)
            } else {
                target_w
            };
            let line_w = (sum_w[content_end] - sum_w[start_idx]) + pen_w;
            let line_stretch = sum_y[content_end] - sum_y[start_idx];
            let line_shrink = sum_z[content_end] - sum_z[start_idx];

            // Early exit once line is already too wide to shrink into `avail_w` (unless this is
            // the very first candidate so ultra-long unbroken tokens never deadlock DP).
            if line_w - line_shrink > avail_w + 1.0 && best_cost.is_finite() {
                break;
            }

            let demerit = if is_last_line {
                if line_w <= avail_w {
                    // Last line is left-aligned (ragged right): zero stretch badness, tiny nudge
                    // against 1-word widow lines.
                    if line_w < avail_w * 0.14 { 80.0 } else { 0.0 }
                } else {
                    let over = (line_w - avail_w) as f64;
                    1.0e8 + over * over * 100.0
                }
            } else {
                let ratio = if line_w < avail_w {
                    if line_stretch > 0.5 {
                        (avail_w - line_w) / line_stretch
                    } else {
                        12.0
                    }
                } else if line_w > avail_w {
                    if line_shrink > 0.5 {
                        (avail_w - line_w) / line_shrink
                    } else {
                        -12.0
                    }
                } else {
                    0.0
                };

                if ratio < -1.0 {
                    // Overfull line — strongly rejected unless literally no feasible break exists.
                    let over = (line_w - avail_w) as f64;
                    1.0e8 + over * over * 100.0
                } else {
                    let badness = (100.0 * (ratio.abs() as f64).powi(3)).min(10_000.0);
                    let mut d = (1.0 + badness + pen_cost as f64).powi(2);
                    if is_flagged && dp_flagged[pi] {
                        d += 3_000.0; // Discourage consecutive hyphenated lines
                    }
                    d
                }
            };

            let total = dp_cost[pi] + demerit;
            if total < best_cost {
                best_cost = total;
                best_prev = pi;
            }
        }

        dp_cost[bi] = best_cost;
        dp_prev[bi] = best_prev;
        dp_flagged[bi] = is_flagged;
    }

    // Reconstruct chosen interior breaks.
    let mut chosen_breaks: Vec<usize> = Vec::new();
    let mut cur = m - 1;
    while cur > 0 {
        let prev = dp_prev[cur];
        if prev > 0 {
            chosen_breaks.push(breaks[prev]);
        }
        cur = prev;
    }
    chosen_breaks.reverse();

    if chosen_breaks.is_empty() {
        return None;
    }

    // Only rewrite the paragraph if Knuth-Plass actually used at least one synthetic hyphen OR
    // meaningfully improved line balance (avoids unnecessary `\u{2028}` on already-even paragraphs).
    let used_synthetic_hyphen = chosen_breaks.iter().any(|&b_idx| {
        matches!(
            items.get(b_idx.saturating_sub(1)),
            Some(KpItem::Penalty {
                synthetic_hyphen: true,
                ..
            })
        )
    });
    if !used_synthetic_hyphen {
        return None;
    }

    // Map chosen breaks to `(node_idx, byte_pos, synthetic_hyphen)` insertions.
    let mut insertions: HashMap<usize, Vec<(usize, bool)>> = HashMap::new();
    for b_idx in chosen_breaks {
        match items[b_idx - 1] {
            KpItem::Glue { node_idx, end, .. } => {
                // Place `\u{2028}` right AFTER the space so stripping `\u{2028}` preserves the space!
                insertions.entry(node_idx).or_default().push((end, false));
            }
            KpItem::Penalty {
                node_idx,
                split_at,
                synthetic_hyphen,
                ..
            } => {
                insertions
                    .entry(node_idx)
                    .or_default()
                    .push((split_at, synthetic_hyphen));
            }
            KpItem::Box { .. } => {}
        }
    }

    let mut out: Vec<InlineNode> = Vec::with_capacity(inlines.len());
    for (node_idx, node) in inlines.iter().enumerate() {
        let InlineNode::Text {
            text,
            style,
            byte_offset,
        } = node
        else {
            out.push(node.clone());
            continue;
        };
        let Some(mut ins) = insertions.remove(&node_idx) else {
            out.push(node.clone());
            continue;
        };
        ins.sort_unstable_by_key(|&(pos, _)| pos);
        let mut rebuilt = String::with_capacity(text.len() + ins.len() * 6);
        let mut last = 0usize;
        for (pos, is_synth) in ins {
            let pos = pos.min(text.len());
            if pos >= last && text.is_char_boundary(pos) {
                rebuilt.push_str(&text[last..pos]);
                if is_synth {
                    rebuilt.push(SYNTHETIC_HYPHEN);
                }
                rebuilt.push(LINE_SEP);
                last = pos;
            }
        }
        rebuilt.push_str(&text[last..]);
        out.push(InlineNode::Text {
            text: rebuilt,
            style: style.clone(),
            byte_offset: *byte_offset,
        });
    }

    Some(out)
}

fn push_word_with_hyphenation(
    items: &mut Vec<KpItem>,
    piece: &str,
    node_idx: usize,
    base_offset: usize,
    tbl: &FontAdvanceTable,
) {
    // Strip leading/trailing punctuation (`"implementation,"`) to find the alphabetic core.
    let bytes = piece.as_bytes();
    let mut core_start = 0usize;
    while core_start < bytes.len() && !bytes[core_start].is_ascii_alphabetic() {
        core_start += 1;
    }
    let mut core_end = bytes.len();
    while core_end > core_start && !bytes[core_end - 1].is_ascii_alphabetic() {
        core_end -= 1;
    }
    let core = &piece[core_start..core_end];
    let splits = hyphenate_english_word_points(core);
    if splits.is_empty() {
        items.push(KpItem::Box {
            width: tbl.str_width(piece),
        });
        return;
    }

    let mut seg_start = 0usize;
    for sp in splits {
        let abs_in_piece = core_start + sp;
        let frag = &piece[seg_start..abs_in_piece];
        items.push(KpItem::Box {
            width: tbl.str_width(frag),
        });
        items.push(KpItem::Penalty {
            width: tbl.hyphen,
            cost: 48.0,
            flagged: true,
            synthetic_hyphen: true,
            node_idx,
            split_at: base_offset + abs_in_piece,
        });
        seg_start = abs_in_piece;
    }
    if seg_start < piece.len() {
        let tail = &piece[seg_start..];
        items.push(KpItem::Box {
            width: tbl.str_width(tail),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::html_blocks::{InlineStyle, TableCellData};

    fn text_node(s: &str, offset: usize) -> InlineNode {
        InlineNode::Text {
            text: s.into(),
            style: InlineStyle::default(),
            byte_offset: offset,
        }
    }

    fn cell(text: &str, is_header: bool) -> TableCellData {
        TableCellData {
            is_header,
            inlines: vec![text_node(text, 0)],
        }
    }

    #[test]
    fn sentence_split_preserves_abbreviations_decimals_quotes_ruby_and_cjk() {
        let inlines = vec![
            text_node("Dr. Smith measured 3.14 seconds in Fig. 2. ", 0),
            InlineNode::Ruby {
                word: "Reliability".into(),
                lemma: "reliability".into(),
                gloss: "可靠性".into(),
                style: InlineStyle::default(),
                byte_offset: 42,
            },
            text_node(
                " improved by 20%! \"Did it hold?\" Yes. 中文第一句。中文第二句！",
                53,
            ),
        ];
        let split = split_inlines_into_sentences(&inlines);
        let texts: Vec<String> = split.iter().map(|s| inlines_plain_text(s)).collect();
        assert_eq!(
            texts,
            vec![
                "Dr. Smith measured 3.14 seconds in Fig. 2.",
                "Reliability improved by 20%!",
                "\"Did it hold?\"",
                "Yes.",
                "中文第一句。",
                "中文第二句！",
            ]
        );
        // Verify the Ruby node survived intact in sentence 2
        assert!(matches!(split[1][0], InlineNode::Ruby { ref word, .. } if word == "Reliability"));
    }

    #[test]
    fn table_markdown_and_chart_extraction_work_on_numeric_tables() {
        let rows = vec![
            TableRowData {
                cells: vec![
                    cell("Model", true),
                    cell("Accuracy", true),
                    cell("Latency", true),
                ],
            },
            TableRowData {
                cells: vec![
                    cell("ResNet-50", false),
                    cell("76.1%", false),
                    cell("12.4ms", false),
                ],
            },
            TableRowData {
                cells: vec![
                    cell("ResNet-152", false),
                    cell("78.3%", false),
                    cell("24.8ms", false),
                ],
            },
        ];

        let md = table_to_markdown(&rows);
        assert!(md.contains("| Model | Accuracy | Latency |"));
        assert!(md.contains("| --- | --- | --- |"));
        assert!(md.contains("| ResNet-152 | 78.3% | 24.8ms |"));

        let chart = extract_table_chart(&rows).expect("numeric table should produce chart data");
        assert_eq!(chart.series_names, vec!["Accuracy", "Latency"]);
        assert_eq!(chart.categories.len(), 2);
        assert_eq!(chart.categories[0].label, "ResNet-50");
        assert!((chart.categories[0].values[0].as_ref().unwrap().0 - 76.1).abs() < 1e-6);
        assert!((chart.max_abs - 78.3).abs() < 1e-6);
    }

    #[test]
    fn non_numeric_text_table_returns_no_chart() {
        let rows = vec![
            TableRowData {
                cells: vec![cell("Concept", true), cell("Description", true)],
            },
            TableRowData {
                cells: vec![cell("Borrow", false), cell("Checked at compile time", false)],
            },
            TableRowData {
                cells: vec![cell("Lifetime", false), cell("Prevents dangling pointers", false)],
            },
        ];
        assert!(extract_table_chart(&rows).is_none());
    }

    #[test]
    fn detects_english_and_chinese_figure_and_table_references() {
        let r1 = detect_media_reference("As illustrated in Fig. 4.2, loss drops rapidly.").unwrap();
        assert_eq!(r1.kind, MediaRefKind::Figure);
        assert_eq!(r1.number, "4.2");

        let r2 = detect_media_reference("详见表 3 中的消融实验结果。").unwrap();
        assert_eq!(r2.kind, MediaRefKind::Table);
        assert_eq!(r2.number, "3");

        let r3 = detect_media_reference("No references here at all.");
        assert!(r3.is_none());
    }

    #[test]
    fn extracts_section_citations_in_order_without_duplicates() {
        let reply = "Core argument starts at [§2], builds in [§5], revisits §2, and concludes in [§ 11].";
        assert_eq!(extract_citation_numbers(reply), vec![2, 5, 11]);
    }

    #[test]
    fn collects_epub_and_pdf_recursively_ignoring_hidden_and_other_files() {
        let root = std::env::temp_dir().join(format!(
            "readwise-folder-scan-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("sub/nested")).unwrap();
        std::fs::create_dir_all(root.join(".hidden")).unwrap();
        std::fs::write(root.join("a.epub"), b"x").unwrap();
        std::fs::write(root.join("sub/nested/b.PDF"), b"x").unwrap();
        std::fs::write(root.join("sub/notes.txt"), b"x").unwrap();
        std::fs::write(root.join(".hidden/secret.epub"), b"x").unwrap();

        let found = collect_books_in_folder(&root);
        let names: Vec<String> = found
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        let _ = std::fs::remove_dir_all(&root);

        assert_eq!(names, vec!["a.epub", "b.PDF"]);
    }

    #[test]
    fn probes_png_gif_and_svg_dimensions_from_headers() {
        // Minimal 24-byte PNG header with 1280 x 720
        let mut png = vec![0u8; 24];
        png[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
        png[16..20].copy_from_slice(&1280u32.to_be_bytes());
        png[20..24].copy_from_slice(&720u32.to_be_bytes());
        assert_eq!(probe_image_bytes_dimensions(&png), Some((1280, 720)));

        // Minimal GIF89a header with 640 x 480
        let mut gif = vec![0u8; 10];
        gif[..6].copy_from_slice(b"GIF89a");
        gif[6..8].copy_from_slice(&640u16.to_le_bytes());
        gif[8..10].copy_from_slice(&480u16.to_le_bytes());
        assert_eq!(probe_image_bytes_dimensions(&gif), Some((640, 480)));

        // SVG with viewBox
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 500"></svg>"#;
        assert_eq!(probe_image_bytes_dimensions(svg), Some((800, 500)));

        // Fit height respects column width and max height preserving aspect ratio
        let h = fit_image_height(Some((1280, 720)), 640.0, 460.0);
        assert!((h - 360.0).abs() < 0.5);

        // Small images are NEVER upscaled beyond their natural pixel dimensions
        assert_eq!(fit_image_size(Some((12, 12)), 800.0, 460.0), (12.0, 12.0));
        assert_eq!(fit_image_size(Some((600, 362)), 1000.0, 460.0), (600.0, 362.0));
        let (sw, sh) = fit_image_size(Some((1600, 1000)), 800.0, 460.0);
        assert!((sh - 460.0).abs() < 0.5 && (sw - 736.0).abs() < 0.5);
    }

    #[test]
    fn cjk_typography_inserts_thin_space_kinsoku_and_punctuation_squeeze() {
        let runs = format_cjk_typography_runs("使用Rust编写，他说：“很好。”", None, None);
        // Check adjacent full-width punctuation pairs received negative optical squeeze
        let squeezed: Vec<(&str, f32)> = runs
            .iter()
            .filter(|r| r.squeeze_em < 0.0)
            .map(|r| (r.text.as_str(), r.squeeze_em))
            .collect();
        assert!(
            squeezed.iter().any(|&(t, em)| t == "：" && em <= -0.40),
            "expected closing+opening pair `：“` to compress: {squeezed:?}"
        );
        assert!(
            squeezed.iter().any(|&(t, em)| t == "。" && em <= -0.30),
            "expected closing+closing pair `。”` to compress: {squeezed:?}"
        );

        let joined: String = runs.iter().map(|r| r.text.as_str()).collect();
        // CJK-Latin thin spaces between `使用`, `Rust`, and `编写`
        assert!(
            joined.contains(&format!("用{CJK_LATIN_SPACE}Rust{CJK_LATIN_SPACE}编")),
            "expected thin space around Latin inside CJK: {joined:?}"
        );
        // Lossless round-trip back to original plain text
        assert_eq!(
            strip_typography_artifacts(&joined),
            "使用Rust编写，他说：“很好。”"
        );
    }

    #[test]
    fn english_hyphenation_produces_clean_syllables_and_skips_acronyms() {
        let pts = hyphenate_english_word_points("implementation");
        assert!(!pts.is_empty(), "expected clean breaks for implementation");
        let pieces: Vec<&str> = {
            let mut v = Vec::new();
            let mut prev = 0;
            for p in &pts {
                v.push(&"implementation"[prev..*p]);
                prev = *p;
            }
            v.push(&"implementation"[prev..]);
            v
        };
        assert!(
            pieces.iter().all(|p| p.len() >= 2),
            "every syllable piece must be >= 2 chars: {pieces:?}"
        );
        assert!(pieces[0].len() >= 3 && pieces.last().unwrap().len() >= 3);

        // Must skip short words, ALLCAPS acronyms, camelCase, and hyphenated/numeric tokens
        assert!(hyphenate_english_word_points("short").is_empty());
        assert!(hyphenate_english_word_points("OBSERVABILITY").is_empty());
        assert!(hyphenate_english_word_points("TextAlign").is_empty());
        assert!(hyphenate_english_word_points("trade-offs").is_empty());
        assert!(hyphenate_english_word_points("v2beta1").is_empty());
    }

    #[test]
    fn knuth_plass_justifies_narrow_english_paragraphs_and_roundtrips_selection() {
        let original = "Observability and architectural reliability across distributed \
            infrastructure require deterministic instrumentation, comprehensive documentation, \
            and extraordinary synchronization guarantees for mission-critical configurations.";
        let inlines = vec![text_node(original, 0)];
        // Narrow 2-column width (~260px at 14pt) where unhyphenated justified lines suffer huge word gaps
        let rewritten = knuth_plass_justify_inlines(
            &inlines,
            260.0,
            "Georgia, serif",
            14.0,
            false,
            false,
        )
        .expect("narrow justified paragraph with long words should engage Knuth-Plass hyphenation");

        let rendered = inlines_plain_text(&rewritten);
        assert!(
            rendered.contains(&format!("{SYNTHETIC_HYPHEN}{LINE_SEP}")),
            "expected synthetic hyphen + U+2028 line break in justified output: {rendered:?}"
        );
        // Selecting the ENTIRE rendered paragraph must round-trip losslessly to `original`!
        assert_eq!(strip_typography_artifacts(&rendered), original);
    }
}
