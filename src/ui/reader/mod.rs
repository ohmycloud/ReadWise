//! Reader page: top editorial toolbar, scroll & 1/2-column paged spread modes,
//! native multi-paragraph text selection, docked Reader AI side panel, and all popovers.

pub mod blocks;
pub mod notes_margin;
pub mod popovers;

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use nsh_core::prelude::*;
use readwise_core::books::AnchoredNote;
use readwise_core::books::epub_meta::is_blank_pdf_page;
use readwise_core::settings::{ReaderColumns, ReaderTextWidth, ReaderTurnMode};

use crate::icons::{self, icon};
use crate::palette::{DEFAULT_READER_FONT_SIZE, is_m3_mobile};
use crate::services::html_blocks::{BlockKind, InlineNode, ReaderBlock};
use crate::services::reading_aids::{
    detect_media_reference, extract_table_chart, fit_image_height, probe_image_dimensions,
    strip_typography_artifacts,
};
use crate::services::word_card::context_sentence;
use crate::state::{
    AppPage, AppState, FocusStyle, OpenBookHandle, ReaderPopover, ReaderSelectionState,
};
use crate::ui::components::{icon_btn, secondary_btn};

/// Compute effective column count for paged mode (`1` or `2`).
pub fn effective_columns(columns: ReaderColumns, avail_reader_width: f32) -> usize {
    match columns {
        ReaderColumns::One => 1,
        ReaderColumns::Two => {
            if avail_reader_width >= 680.0 {
                2
            } else {
                1
            }
        }
        ReaderColumns::Auto => {
            if avail_reader_width >= 1080.0 {
                2
            } else {
                1
            }
        }
    }
}

/// Shared pixel dimensions for both pagination measurement and live layout rendering so
/// estimated wrap width and rendered column width stay 1:1 synchronized.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ReaderLayoutMetrics {
    /// Full viewport width of the horizontal pager stage between left & right 44px gutters.
    stage_width_px: f32,
    /// Max width of the spread container (`1-col` max column width or `2-col` spread width).
    container_max_w: f32,
    /// Actual inner text width of a single column in logical pixels.
    col_width_px: f32,
    /// Usable vertical budget of a single column in logical pixels.
    col_height_px: f32,
}

#[cfg(test)]
fn compute_layout_metrics(
    text_width: ReaderTextWidth,
    avail_reader_width: f32,
    viewport_height: f32,
    cols: usize,
) -> ReaderLayoutMetrics {
    compute_layout_metrics_for(text_width, avail_reader_width, viewport_height, cols, false)
}

fn compute_layout_metrics_for(
    text_width: ReaderTextWidth,
    avail_reader_width: f32,
    viewport_height: f32,
    cols: usize,
    compact_mobile: bool,
) -> ReaderLayoutMetrics {
    // Pager spans the full viewport width so right-edge colored note ribbons sit flush at
    // `right: 0` of the screen; desktop prose reserves comfortable side margins for the 64px rail.
    let stage_w = avail_reader_width.max(240.0);
    // Vertical budget: viewport minus top bar (49/54), quiet bottom bar (31),
    // spread vertical padding (32), and a small safety margin (18) so text never clips.
    let top_bar_h = if compact_mobile { 54.0 } else { 49.0 };
    let col_height_px = (viewport_height - top_bar_h - 31.0 - 32.0 - 18.0).max(200.0);

    if cols == 2 {
        let spread_max_w = match text_width {
            ReaderTextWidth::Narrow => 1080.0,
            ReaderTextWidth::Even => 1300.0,
            ReaderTextWidth::Wide => 1440.0,
        };
        let inner_w = (stage_w.min(spread_max_w) - 32.0).max(360.0);
        // Two equal columns flanking the 1px vertical center spine; each column reserves
        // `TWO_COL_SPINE_GUTTER` (56px) on its spine side for the symmetrical 46px note ribbons.
        let spine_total = notes_margin::TWO_COL_SPINE_GUTTER * 2.0 + 1.0;
        let col_width_px = ((inner_w - spine_total) * 0.5).max(160.0);
        ReaderLayoutMetrics {
            stage_width_px: stage_w,
            container_max_w: spread_max_w,
            col_width_px,
            col_height_px,
        }
    } else {
        // Generous single-column widths leaving crisp room on the right for the flush 64px note rail.
        let single_max_w = if compact_mobile {
            match text_width {
                ReaderTextWidth::Narrow => (stage_w * 0.90).max(240.0),
                ReaderTextWidth::Even | ReaderTextWidth::Wide => stage_w,
            }
        } else {
            match text_width {
                ReaderTextWidth::Narrow => (stage_w * 0.70).clamp(720.0, 960.0),
                ReaderTextWidth::Even => (stage_w * 0.86).clamp(960.0, 1280.0),
                ReaderTextWidth::Wide => (stage_w - 136.0).max(320.0),
            }
        };
        let pad_x = if compact_mobile { 14.0 } else { 16.0 };
        let col_width_px = (stage_w.min(single_max_w) - pad_x * 2.0).max(200.0);
        ReaderLayoutMetrics {
            stage_width_px: stage_w,
            container_max_w: single_max_w,
            col_width_px,
            col_height_px,
        }
    }
}

/// One rendered page spread in paged mode (explicit left + right columns so 2-column mode
/// NEVER degenerates into a single column, even when a chapter ends or a long paragraph splits).
#[derive(Clone, Debug, PartialEq)]
pub struct PageSpread {
    pub left: Vec<ReaderBlock>,
    pub right: Vec<ReaderBlock>,
    pub first_block_idx: usize,
    pub last_block_idx: usize,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct WrappedLine {
    /// Cut position `(inline_idx, byte_offset_in_inline)` at the end of this wrapped line.
    pub(crate) end_inline: usize,
    pub(crate) end_byte: usize,
    /// Cumulative vertical height in px from the top of the block through this line.
    pub(crate) cum_h: f32,
}

#[inline]
fn glyph_width_px(ch: char, font_size: f32) -> f32 {
    match ch {
        '\n' | '\r' => 0.0,
        ' ' => 0.29 * font_size,
        '\t' => 1.10 * font_size,
        '\u{3000}' => 1.02 * font_size,
        'i' | 'l' | 'j' | '!' | '|' | '.' | ',' | ':' | ';' | '\'' | '`' | '(' | ')' | '[' | ']' => {
            0.31 * font_size
        }
        'f' | 't' | 'r' | '-' | '"' | '/' | '\\' => 0.39 * font_size,
        'm' | 'w' => 0.78 * font_size,
        'M' | 'W' => 0.86 * font_size,
        'A'..='Z' => 0.66 * font_size,
        '0'..='9' => 0.55 * font_size,
        c if c.is_ascii() => 0.53 * font_size,
        '‘' | '’' | '“' | '”' => 0.46 * font_size,
        '—' | '…' => 0.95 * font_size,
        '–' => 0.55 * font_size,
        c if (c as u32) >= 0x2E80 => 1.02 * font_size,
        _ => 0.60 * font_size,
    }
}

fn text_width_px(s: &str, font_size: f32) -> f32 {
    s.chars().map(|c| glyph_width_px(c, font_size)).sum()
}

/// Calibrated greedy line wrapper over `&[InlineNode]` that accurately handles mixed Latin/CJK
/// proportions, inline ruby gloss pill widths & per-line ruby ascent expansion, and computes
/// clean split points at word/CJK boundaries.
pub(crate) fn measure_inline_lines(
    inlines: &[InlineNode],
    col_width_px: f32,
    font_size: f32,
    line_spacing: f32,
    gloss_enabled: bool,
    gloss_font_size: f32,
    indent: bool,
) -> Vec<WrappedLine> {
    measure_inline_lines_with_wrap_ratio(
        inlines,
        col_width_px,
        font_size,
        line_spacing,
        gloss_enabled,
        gloss_font_size,
        indent,
        0.93,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn measure_inline_lines_with_wrap_ratio(
    inlines: &[InlineNode],
    col_width_px: f32,
    font_size: f32,
    line_spacing: f32,
    gloss_enabled: bool,
    gloss_font_size: f32,
    indent: bool,
    wrap_ratio: f32,
) -> Vec<WrappedLine> {
    let wrap_w = (col_width_px * wrap_ratio).max(120.0);
    let plain_line_h = (font_size * line_spacing).max(font_size * 1.25);
    let ruby_line_h = plain_line_h
        .max(font_size * 1.26 + gloss_font_size * 1.18 + 4.0)
        + 2.5;

    let mut lines: Vec<WrappedLine> = Vec::new();
    let mut cur_x = if indent { 2.04 * font_size } else { 0.0 };
    let mut line_has_ruby = false;
    let mut cum_h = 0.0_f32;
    let mut last_end: (usize, usize) = (0, 0);

    let flush_line = |lines: &mut Vec<WrappedLine>,
                      cum_h: &mut f32,
                      cur_x: &mut f32,
                      line_has_ruby: &mut bool,
                      end_pos: (usize, usize)| {
        let lh = if *line_has_ruby {
            ruby_line_h
        } else {
            plain_line_h
        };
        *cum_h += lh;
        lines.push(WrappedLine {
            end_inline: end_pos.0,
            end_byte: end_pos.1,
            cum_h: *cum_h,
        });
        *cur_x = 0.0;
        *line_has_ruby = false;
    };

    for (idx, node) in inlines.iter().enumerate() {
        match node {
            InlineNode::LineBreak => {
                flush_line(&mut lines, &mut cum_h, &mut cur_x, &mut line_has_ruby, (idx + 1, 0));
                last_end = (idx + 1, 0);
            }
            InlineNode::InlineImage { .. } => {
                let w = font_size * 1.3;
                if cur_x > 0.0 && cur_x + w > wrap_w {
                    flush_line(&mut lines, &mut cum_h, &mut cur_x, &mut line_has_ruby, last_end);
                }
                cur_x += w;
                last_end = (idx + 1, 0);
            }
            InlineNode::MathFormula { width_em, .. } => {
                let w = (width_em * font_size).clamp(12.0, wrap_w);
                if cur_x > 0.0 && cur_x + w > wrap_w {
                    flush_line(&mut lines, &mut cum_h, &mut cur_x, &mut line_has_ruby, last_end);
                }
                cur_x += w + 4.0;
                last_end = (idx + 1, 0);
            }
            InlineNode::Ruby { word, gloss, .. } => {
                let word_w = text_width_px(word, font_size) + if gloss_enabled { 4.0 } else { 0.0 };
                let gloss_w = if gloss_enabled && !gloss.trim().is_empty() {
                    text_width_px(gloss, gloss_font_size) + 8.0
                } else {
                    0.0
                };
                let w = word_w.max(gloss_w) + if gloss_enabled { 3.0 } else { 0.0 };
                if cur_x > 0.0 && cur_x + w > wrap_w {
                    flush_line(&mut lines, &mut cum_h, &mut cur_x, &mut line_has_ruby, last_end);
                }
                cur_x += w;
                if gloss_enabled && !gloss.trim().is_empty() {
                    line_has_ruby = true;
                }
                last_end = (idx + 1, 0);
            }
            InlineNode::Text { text, style, .. } => {
                let fz = if style.code { font_size * 0.86 } else { font_size };
                let bytes = text.as_bytes();
                let mut pos = 0usize;
                while pos < text.len() {
                    let ch = text[pos..].chars().next().unwrap();
                    if ch == '\n' {
                        let next_pos = pos + ch.len_utf8();
                        flush_line(
                            &mut lines,
                            &mut cum_h,
                            &mut cur_x,
                            &mut line_has_ruby,
                            (idx, next_pos),
                        );
                        pos = next_pos;
                        last_end = (idx, pos);
                        continue;
                    }
                    // Group contiguous non-space ASCII word characters as one breakable word token;
                    // CJK chars and whitespace break individually.
                    let token_end = if ch.is_ascii_alphanumeric() || ch == '-' || ch == '\'' {
                        let mut end = pos + ch.len_utf8();
                        while end < bytes.len() {
                            let b = bytes[end];
                            if b.is_ascii_alphanumeric() || b == b'\'' || b == b'-' {
                                end += 1;
                            } else {
                                break;
                            }
                        }
                        end
                    } else {
                        pos + ch.len_utf8()
                    };
                    let tok = &text[pos..token_end];
                    let tok_w = text_width_px(tok, fz);
                    let is_ws = tok.chars().all(char::is_whitespace);

                    if !is_ws && cur_x > 0.0 && cur_x + tok_w > wrap_w {
                        flush_line(&mut lines, &mut cum_h, &mut cur_x, &mut line_has_ruby, last_end);
                    }
                    if !(is_ws && cur_x == 0.0) {
                        cur_x += tok_w;
                    }
                    pos = token_end;
                    last_end = (idx, pos);
                }
                last_end = (idx + 1, 0);
            }
        }
    }

    if cur_x > 0.0 || lines.is_empty() {
        flush_line(
            &mut lines,
            &mut cum_h,
            &mut cur_x,
            &mut line_has_ruby,
            (inlines.len(), 0),
        );
    }
    lines
}

/// Split a `Paragraph` or `Blockquote` block at `(split_inline, split_byte)` into a clean
/// top chunk and a `continuation = true` bottom chunk.
fn split_block_at(
    block: &ReaderBlock,
    split_inline: usize,
    split_byte: usize,
) -> Option<(ReaderBlock, ReaderBlock)> {
    let inlines = match &block.kind {
        BlockKind::Paragraph { inlines } | BlockKind::Blockquote { inlines } => inlines,
        _ => return None,
    };

    let mut top_inlines: Vec<InlineNode> = Vec::new();
    let mut bot_inlines: Vec<InlineNode> = Vec::new();

    for (idx, node) in inlines.iter().enumerate() {
        if idx < split_inline {
            top_inlines.push(node.clone());
        } else if idx > split_inline {
            bot_inlines.push(node.clone());
        } else if split_byte == 0 {
            bot_inlines.push(node.clone());
        } else if let InlineNode::Text {
            text,
            style,
            byte_offset,
        } = node
        {
            if split_byte >= text.len() {
                top_inlines.push(node.clone());
            } else if text.is_char_boundary(split_byte) {
                let left_raw = &text[..split_byte];
                let left_trimmed = left_raw.trim_end();
                if !left_trimmed.is_empty() {
                    top_inlines.push(InlineNode::Text {
                        text: left_trimmed.to_string(),
                        style: style.clone(),
                        byte_offset: *byte_offset,
                    });
                }
                let right_raw = &text[split_byte..];
                let right_trimmed = right_raw.trim_start();
                let lead_ws = right_raw.len() - right_trimmed.len();
                if !right_trimmed.is_empty() {
                    bot_inlines.push(InlineNode::Text {
                        text: right_trimmed.to_string(),
                        style: style.clone(),
                        byte_offset: byte_offset + split_byte + lead_ws,
                    });
                }
            } else {
                bot_inlines.push(node.clone());
            }
        } else {
            bot_inlines.push(node.clone());
        }
    }

    // Trim leading pure-whitespace text node on bottom chunk so the next column begins cleanly.
    while let Some(InlineNode::Text { text, .. }) = bot_inlines.first() {
        if text.trim().is_empty() {
            bot_inlines.remove(0);
        } else {
            break;
        }
    }
    while let Some(InlineNode::Text { text, .. }) = top_inlines.last() {
        if text.trim().is_empty() {
            top_inlines.pop();
        } else {
            break;
        }
    }

    if top_inlines.is_empty() || bot_inlines.is_empty() {
        return None;
    }

    let make_kind = |nodes: Vec<InlineNode>| match &block.kind {
        BlockKind::Blockquote { .. } => BlockKind::Blockquote { inlines: nodes },
        _ => BlockKind::Paragraph { inlines: nodes },
    };

    let top_block = ReaderBlock {
        index: block.index,
        kind: make_kind(top_inlines),
        plain_text: block.plain_text.clone(),
        anchors: block.anchors.clone(),
        centered: block.centered,
        continuation: block.continuation,
    };
    let bot_block = ReaderBlock {
        index: block.index,
        kind: make_kind(bot_inlines),
        plain_text: block.plain_text.clone(),
        anchors: Vec::new(),
        centered: block.centered,
        continuation: true,
    };
    Some((top_block, bot_block))
}

fn estimate_non_para_height(
    block: &ReaderBlock,
    col_width_px: f32,
    col_height_px: f32,
    font_size: f32,
    line_spacing: f32,
    gloss_enabled: bool,
    gloss_font_size: f32,
) -> f32 {
    match &block.kind {
        BlockKind::HorizontalRule => 25.0,
        BlockKind::Image { src, .. } => {
            let img_h = fit_image_height(
                probe_image_dimensions(src),
                (col_width_px - 8.0).max(120.0),
                460.0_f32.min(col_height_px * 0.72),
            );
            img_h + 28.0
        }
        BlockKind::MathFigure { width, height, .. } => {
            let max_w = (col_width_px - 16.0).max(120.0);
            let max_h = 460.0_f32.min(col_height_px * 0.72);
            let display_h = fit_image_height(
                (*width > 0 && *height > 0).then_some((*width, *height)),
                max_w,
                max_h,
            );
            display_h + 36.0
        }
        BlockKind::Table { rows } => {
            blocks::estimate_table_card_height(rows, col_width_px, font_size).min(col_height_px)
        }
        BlockKind::CodeBlock { code, .. } => {
            let code_size = (font_size * 0.86).clamp(11.5, 15.5);
            let line_h = code_size * 1.55 * 1.04;
            let h_scroll_pad = if blocks::code_block_needs_h_scroll(code, col_width_px, code_size) {
                8.0
            } else {
                0.0
            };
            let count = code.split('\n').count().max(1) as f32;
            count * line_h + 88.0 + h_scroll_pad
        }
        BlockKind::Heading { level, inlines } => {
            let scale = match level {
                1 => 1.65,
                2 => 1.38,
                3 => 1.2,
                _ => 1.08,
            };
            let h_size = font_size * scale;
            let lines = measure_inline_lines(
                inlines,
                col_width_px,
                h_size,
                1.35,
                gloss_enabled,
                gloss_font_size,
                false,
            );
            let mt = if *level <= 2 { 10.0 } else { 6.0 };
            lines.last().map(|l| l.cum_h).unwrap_or(h_size * 1.35) * 1.04 + mt + 6.0
        }
        BlockKind::Blockquote { inlines } => {
            let lines = measure_inline_lines(
                inlines,
                (col_width_px - 33.0).max(120.0),
                font_size * 0.96,
                line_spacing,
                gloss_enabled,
                gloss_font_size,
                false,
            );
            lines.last().map(|l| l.cum_h).unwrap_or(font_size * line_spacing) + 32.0
        }
        BlockKind::Paragraph { inlines } => {
            let lines = measure_inline_lines(
                inlines,
                col_width_px,
                font_size,
                line_spacing,
                gloss_enabled,
                gloss_font_size,
                false,
            );
            lines.last().map(|l| l.cum_h).unwrap_or(font_size * line_spacing)
        }
    }
}

/// Column-aware book paginator with calibrated Latin/CJK/Ruby line measurement,
/// orphan-heading protection, and clean paragraph splitting across column/page breaks.
#[allow(clippy::too_many_arguments)]
pub fn paginate_spreads(
    blocks: &[ReaderBlock],
    col_width_px: f32,
    col_height_px: f32,
    font_size: f32,
    line_spacing: f32,
    cols: usize,
    gloss_enabled: bool,
    gloss_font_size: f32,
    indent_paragraphs: bool,
) -> Vec<PageSpread> {
    if blocks.is_empty() {
        return vec![PageSpread {
            left: Vec::new(),
            right: Vec::new(),
            first_block_idx: 0,
            last_block_idx: 0,
        }];
    }

    const BLOCK_GAP: f32 = 10.0;
    let plain_line_h = (font_size * line_spacing).max(font_size * 1.25);

    let mut spreads: Vec<PageSpread> = Vec::new();
    let mut left_col: Vec<ReaderBlock> = Vec::new();
    let mut right_col: Vec<ReaderBlock> = Vec::new();
    let mut in_right = false;
    let mut used_h = 0.0_f32;

    let flush_spread =
        |spreads: &mut Vec<PageSpread>, left_col: &mut Vec<ReaderBlock>, right_col: &mut Vec<ReaderBlock>| {
            if left_col.is_empty() && right_col.is_empty() {
                return;
            }
            let first = left_col
                .first()
                .or_else(|| right_col.first())
                .map(|b| b.index)
                .unwrap_or(0);
            let last = right_col
                .last()
                .or_else(|| left_col.last())
                .map(|b| b.index)
                .unwrap_or(first);
            spreads.push(PageSpread {
                left: std::mem::take(left_col),
                right: std::mem::take(right_col),
                first_block_idx: first,
                last_block_idx: last,
            });
        };

    let advance_col = |spreads: &mut Vec<PageSpread>,
                       left_col: &mut Vec<ReaderBlock>,
                       right_col: &mut Vec<ReaderBlock>,
                       in_right: &mut bool,
                       used_h: &mut f32| {
        if cols == 2 && !*in_right {
            *in_right = true;
            *used_h = 0.0;
        } else {
            flush_spread(spreads, left_col, right_col);
            *in_right = false;
            *used_h = 0.0;
        }
    };

    let push_to_cur_col = |blk: ReaderBlock,
                           h: f32,
                           left_col: &mut Vec<ReaderBlock>,
                           right_col: &mut Vec<ReaderBlock>,
                           in_right: bool,
                           used_h: &mut f32| {
        let col = if in_right { right_col } else { left_col };
        if !col.is_empty() {
            *used_h += BLOCK_GAP;
        }
        *used_h += h;
        col.push(blk);
    };

    for orig_block in blocks {
        let mut pending = orig_block.clone();
        let mut split_guard = 0usize;

        loop {
            let cur_col_empty = if in_right {
                right_col.is_empty()
            } else {
                left_col.is_empty()
            };
            let gap_before = if cur_col_empty { 0.0 } else { BLOCK_GAP };

            match &pending.kind {
                BlockKind::Paragraph { inlines } | BlockKind::Blockquote { inlines } => {
                    let is_quote = matches!(pending.kind, BlockKind::Blockquote { .. });
                    let fz = if is_quote { font_size * 0.96 } else { font_size };
                    let eff_w = if is_quote {
                        (col_width_px - 33.0).max(120.0)
                    } else {
                        col_width_px
                    };
                    let extra_v = if is_quote { 32.0 } else { 0.0 };
                    let use_indent =
                        !is_quote && indent_paragraphs && !pending.centered && !pending.continuation;

                    let lines = measure_inline_lines(
                        inlines,
                        eff_w,
                        fz,
                        line_spacing,
                        gloss_enabled,
                        gloss_font_size,
                        use_indent,
                    );
                    let est_h = lines.last().map(|l| l.cum_h).unwrap_or(plain_line_h) + extra_v;

                    // Fits cleanly in the remaining space of the current column!
                    if used_h + gap_before + est_h <= col_height_px {
                        push_to_cur_col(
                            pending,
                            est_h,
                            &mut left_col,
                            &mut right_col,
                            in_right,
                            &mut used_h,
                        );
                        break;
                    }

                    // Try splitting cleanly across this column break so we fill the column down
                    // to the bottom margin without leaving half-empty pages!
                    let avail_h = col_height_px - used_h - gap_before - extra_v;
                    let (min_top, min_bot) = if cur_col_empty { (1usize, 1usize) } else { (2usize, 2usize) };

                    if split_guard < 32 && lines.len() >= min_top + min_bot {
                        let mut fit_count = 0usize;
                        for (i, line) in lines.iter().enumerate() {
                            if line.cum_h <= avail_h {
                                fit_count = i + 1;
                            } else {
                                break;
                            }
                        }
                        if cur_col_empty && fit_count == 0 {
                            fit_count = 1;
                        }
                        let max_top = lines.len().saturating_sub(min_bot);
                        let chosen = fit_count.min(max_top);

                        if chosen >= min_top {
                            let cut = lines[chosen - 1];
                            if let Some((top_blk, bot_blk)) =
                                split_block_at(&pending, cut.end_inline, cut.end_byte)
                            {
                                push_to_cur_col(
                                    top_blk,
                                    cut.cum_h + extra_v,
                                    &mut left_col,
                                    &mut right_col,
                                    in_right,
                                    &mut used_h,
                                );
                                advance_col(
                                    &mut spreads,
                                    &mut left_col,
                                    &mut right_col,
                                    &mut in_right,
                                    &mut used_h,
                                );
                                pending = bot_blk;
                                split_guard += 1;
                                continue;
                            }
                        }
                    }

                    if !cur_col_empty {
                        // Doesn't fit cleanly in remaining space -> start fresh in next column.
                        advance_col(
                            &mut spreads,
                            &mut left_col,
                            &mut right_col,
                            &mut in_right,
                            &mut used_h,
                        );
                        continue;
                    }

                    // Unsplittable fallback in empty column: place as-is so pagination always advances.
                    push_to_cur_col(
                        pending,
                        est_h.min(col_height_px),
                        &mut left_col,
                        &mut right_col,
                        in_right,
                        &mut used_h,
                    );
                    break;
                }

                BlockKind::CodeBlock {
                    code,
                    language,
                    full_code,
                    ..
                } => {
                    let code_size = (font_size * 0.86).clamp(11.5, 15.5);
                    let line_h = code_size * 1.55 * 1.04;
                    let h_scroll_pad =
                        if blocks::code_block_needs_h_scroll(code, col_width_px, code_size) {
                            8.0
                        } else {
                            0.0
                        };
                    let chrome_h = 88.0 + h_scroll_pad;
                    let lines: Vec<&str> = code.split('\n').collect();
                    let line_count = lines.len().max(1);
                    let total_h = line_count as f32 * line_h + chrome_h;

                    // Fits intact inside the remaining space of the current column.
                    if used_h + gap_before + total_h <= col_height_px {
                        push_to_cur_col(
                            pending,
                            total_h,
                            &mut left_col,
                            &mut right_col,
                            in_right,
                            &mut used_h,
                        );
                        break;
                    }

                    // Decide whether to start in the current column or advance to a fresh one.
                    if !cur_col_empty {
                        let avail_h = col_height_px - used_h - gap_before;
                        let fit_here = ((avail_h - chrome_h) / line_h).floor().max(0.0) as usize;
                        let whole_fits_fresh = total_h <= col_height_px;
                        let can_split_here = if whole_fits_fresh {
                            fit_here >= 6
                                && line_count.saturating_sub(fit_here) >= 4
                                && used_h <= col_height_px * 0.55
                        } else {
                            fit_here >= 5
                        };
                        if !can_split_here {
                            advance_col(
                                &mut spreads,
                                &mut left_col,
                                &mut right_col,
                                &mut in_right,
                                &mut used_h,
                            );
                            continue;
                        }
                    }

                    // Slice tall code block cleanly on `\n` line boundaries across columns/pages
                    // so every line stays readable without clipping beneath the status bar.
                    let full_arc: Arc<str> = full_code
                        .clone()
                        .unwrap_or_else(|| Arc::from(code.as_str()));
                    let max_per_fresh_col =
                        ((col_height_px - chrome_h) / line_h).floor().max(1.0) as usize;
                    let first_avail_h = if cur_col_empty {
                        col_height_px
                    } else {
                        col_height_px - used_h - gap_before
                    };
                    let first_cap = ((first_avail_h - chrome_h) / line_h)
                        .floor()
                        .max(1.0) as usize;

                    let mut chunks: Vec<String> = Vec::new();
                    let mut start = 0usize;
                    let mut cap = first_cap;
                    while start < lines.len() {
                        let end = (start + cap).min(lines.len());
                        chunks.push(lines[start..end].join("\n"));
                        start = end;
                        cap = max_per_fresh_col;
                    }
                    if chunks.is_empty() {
                        chunks.push(String::new());
                    }

                    let total_parts = chunks.len();
                    let orig_index = pending.index;
                    let orig_anchors = pending.anchors.clone();
                    let orig_lang = language.clone();

                    for (part_idx, chunk_code) in chunks.into_iter().enumerate() {
                        if part_idx > 0 {
                            advance_col(
                                &mut spreads,
                                &mut left_col,
                                &mut right_col,
                                &mut in_right,
                                &mut used_h,
                            );
                        }
                        let chunk_lines = chunk_code.split('\n').count().max(1);
                        let chunk_h = (chunk_lines as f32 * line_h + chrome_h).min(col_height_px);
                        let chunk_block = ReaderBlock {
                            index: orig_index,
                            kind: BlockKind::CodeBlock {
                                code: chunk_code.clone(),
                                language: orig_lang.clone(),
                                full_code: (total_parts > 1).then(|| full_arc.clone()),
                                part: (total_parts > 1).then_some((part_idx + 1, total_parts)),
                            },
                            plain_text: chunk_code,
                            anchors: if part_idx == 0 {
                                orig_anchors.clone()
                            } else {
                                Vec::new()
                            },
                            centered: false,
                            continuation: part_idx > 0,
                        };
                        push_to_cur_col(
                            chunk_block,
                            chunk_h,
                            &mut left_col,
                            &mut right_col,
                            in_right,
                            &mut used_h,
                        );
                    }
                    break;
                }

                BlockKind::Heading { .. } => {
                    let est_h = estimate_non_para_height(
                        &pending,
                        col_width_px,
                        col_height_px,
                        font_size,
                        line_spacing,
                        gloss_enabled,
                        gloss_font_size,
                    );
                    // Orphan-heading guard: keep headings with at least 2 body lines below them.
                    let min_after = plain_line_h * 2.0 + BLOCK_GAP;
                    if !cur_col_empty && used_h + gap_before + est_h + min_after > col_height_px {
                        advance_col(
                            &mut spreads,
                            &mut left_col,
                            &mut right_col,
                            &mut in_right,
                            &mut used_h,
                        );
                    }
                    push_to_cur_col(
                        pending,
                        est_h,
                        &mut left_col,
                        &mut right_col,
                        in_right,
                        &mut used_h,
                    );
                    break;
                }

                _ => {
                    let est_h = estimate_non_para_height(
                        &pending,
                        col_width_px,
                        col_height_px,
                        font_size,
                        line_spacing,
                        gloss_enabled,
                        gloss_font_size,
                    );
                    if !cur_col_empty && used_h + gap_before + est_h > col_height_px {
                        advance_col(
                            &mut spreads,
                            &mut left_col,
                            &mut right_col,
                            &mut in_right,
                            &mut used_h,
                        );
                    }
                    push_to_cur_col(
                        pending,
                        est_h,
                        &mut left_col,
                        &mut right_col,
                        in_right,
                        &mut used_h,
                    );
                    break;
                }
            }
        }
    }

    flush_spread(&mut spreads, &mut left_col, &mut right_col);
    if spreads.is_empty() {
        spreads.push(PageSpread {
            left: Vec::new(),
            right: Vec::new(),
            first_block_idx: 0,
            last_block_idx: 0,
        });
    }
    spreads
}

pub fn turn_page_next(state: AppState) {
    let settings = state.settings.get_untracked();
    if !settings.turn_mode.is_paged() {
        let _ = state.next_non_blank_chapter();
        return;
    }
    let next_seq = state.page_turn_event.get_untracked().0.wrapping_add(1);
    state.page_turn_event.set((next_seq, 1));
}

pub fn turn_page_prev(state: AppState) {
    let settings = state.settings.get_untracked();
    if !settings.turn_mode.is_paged() {
        let _ = state.prev_non_blank_chapter();
        return;
    }
    let next_seq = state.page_turn_event.get_untracked().0.wrapping_add(1);
    state.page_turn_event.set((next_seq, -1));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PageCoord {
    chapter: usize,
    page: usize,
}

#[derive(Clone, PartialEq)]
struct RenderedPageSlot {
    coord: PageCoord,
    spread: PageSpread,
    blocks: Arc<[ReaderBlock]>,
    anchored_notes: Arc<[AnchoredNote]>,
}

/// Commit a landed page coordinate (same chapter or cross-chapter) cleanly without destroying
/// the persistent horizontal scroll container.
fn commit_page_coord(state: AppState, coord: PageCoord) {
    let cur_ch = state.chapter_idx.get_untracked();
    if coord.chapter == cur_ch {
        batch(|| {
            state.page_idx.set(coord.page);
            state.active_toc_index.set(None);
            state.pending_target_block.set(None);
            state.word_card.set(None);
            state.selection.set(None);
            state.hovered_note_id.set(None);
            state.active_note_id.set(None);
            state.note_composer.set(None);
        });
        state.save_reader_progress_debounced();
    } else {
        batch(|| {
            state.hovered_note_id.set(None);
            state.active_note_id.set(None);
            state.note_composer.set(None);
        });
        state.goto_chapter_at(coord.chapter, coord.page);
    }
}

/// Find the nearest non-blank previous and next chapter indices for seamless cross-chapter swiping.
fn find_adjacent_non_blank_chapters(
    handle: &OpenBookHandle,
    cur_ch: usize,
) -> (Option<usize>, Option<usize>) {
    let book = handle.inner.read().unwrap();
    let prev = if cur_ch > 0 {
        let mut p = cur_ch - 1;
        while p > 0 && is_blank_pdf_page(&book.chapters[p]) {
            p -= 1;
        }
        (!is_blank_pdf_page(&book.chapters[p])).then_some(p)
    } else {
        None
    };
    let next = {
        let mut n = cur_ch + 1;
        while n < book.chapters.len() && is_blank_pdf_page(&book.chapters[n]) {
            n += 1;
        }
        (n < book.chapters.len()).then_some(n)
    };
    (prev, next)
}

/// Virtual horizontal runway constants for the persistent 5-slot pager.
/// Keeping a wide virtual runway means consecutive rapid swipes advance `runway_slot`
/// monotonically (`128 -> 129 -> 130 -> ...`) with ZERO mid-gesture recentering and ZERO
/// edge-wall deadlocks, while true book start/end still use genuine native rubber-banding.
const RUNWAY_CENTER: usize = 128;
const RUNWAY_LEN: usize = 257;

/// Decide whether a finished horizontal trackpad drag should turn to the next page (`+1`),
/// previous page (`-1`), or settle back (`0`).
///
/// Replaces NSH's built-in 50%-width / 300pt/s snap threshold (which felt sticky on casual
/// swipes) with a responsive Apple-Books-style curve, while strictly capping each gesture to
/// at most ±1 page so fast flicks never skip multiple pages.
pub(crate) fn decide_swipe_direction(drag_dx: f32, velocity_px_per_s: f32, page_w: f32) -> i8 {
    if !drag_dx.is_finite() || !velocity_px_per_s.is_finite() {
        return 0;
    }
    let dist_threshold = (page_w * 0.045).clamp(28.0, 46.0);
    let flick_speed = 110.0_f32;
    let cancel_speed = 200.0_f32;

    // If the user peeked forward then briskly flicked back in the opposite direction, cancel.
    if drag_dx.abs() >= 8.0
        && velocity_px_per_s.abs() >= cancel_speed
        && velocity_px_per_s.signum() != drag_dx.signum()
    {
        return 0;
    }

    // Crisp flick: short travel with clear directional velocity turns immediately.
    if drag_dx.abs() >= 8.0
        && velocity_px_per_s.abs() >= flick_speed
        && velocity_px_per_s.signum() == drag_dx.signum()
    {
        return if drag_dx > 0.0 { 1 } else { -1 };
    }

    // Casual drag past light distance threshold (even if fingers paused before lifting).
    if drag_dx.abs() >= dist_threshold {
        return if drag_dx > 0.0 { 1 } else { -1 };
    }

    0
}

/// Compute trailing drag velocity (px/s) over the most recent ~80ms of 120Hz trackpad samples.
fn compute_trailing_velocity(samples: &[(Instant, f32)], end_time: Instant, end_x: f32) -> f32 {
    if let Some(&(t0, x0)) = samples
        .iter()
        .find(|&&(t, _)| end_time.saturating_duration_since(t).as_secs_f32() <= 0.085)
    {
        let dt = end_time.saturating_duration_since(t0).as_secs_f32();
        if dt >= 0.004 {
            return (end_x - x0) / dt;
        }
    }
    if let Some(&(t0, x0)) = samples.first() {
        let dt = end_time.saturating_duration_since(t0).as_secs_f32();
        if dt >= 0.004 {
            return (end_x - x0) / dt;
        }
    }
    0.0
}

#[derive(Clone, PartialEq)]
struct PaginationSnapshot {
    chapter_idx: usize,
    blocks: Arc<[ReaderBlock]>,
    anchored_notes: Arc<[AnchoredNote]>,
    pages: Arc<Vec<PageSpread>>,
    cols: usize,
    metrics: ReaderLayoutMetrics,
    turn_mode: ReaderTurnMode,
    /// Pre-paginated last 2 spreads of the previous non-blank chapter for rapid back-swiping.
    prev_chapter_last: Option<RenderedPageSlot>,
    prev_chapter_second_last: Option<RenderedPageSlot>,
    /// Pre-paginated first 2 spreads of the next non-blank chapter for rapid forward-swiping.
    next_chapter_first: Option<RenderedPageSlot>,
    next_chapter_second: Option<RenderedPageSlot>,
}

#[derive(Clone, PartialEq)]
struct PagerWindow {
    prev2: Option<RenderedPageSlot>,
    prev1: Option<RenderedPageSlot>,
    curr: RenderedPageSlot,
    next1: Option<RenderedPageSlot>,
    next2: Option<RenderedPageSlot>,
    cols: usize,
    container_max_w: f32,
    col_width_px: f32,
    col_height_px: f32,
    is_curl: bool,
    typography_polish: bool,
}

impl PagerWindow {
    fn prev_count(&self) -> usize {
        usize::from(self.prev1.is_some())
            + usize::from(self.prev1.is_some() && self.prev2.is_some())
    }

    fn next_count(&self) -> usize {
        usize::from(self.next1.is_some())
            + usize::from(self.next1.is_some() && self.next2.is_some())
    }

    /// Ideal resting runway slot when opening a book, jumping via TOC/search, or recentering
    /// while completely idle: anchors true book start at `0`/`1` for native macOS rubber-band.
    fn ideal_rest_slot(&self) -> usize {
        if self.prev1.is_none() {
            0
        } else if self.prev2.is_none() {
            1
        } else {
            RUNWAY_CENTER
        }
    }

    /// Compute `(left_spacer_slots, right_spacer_slots, total_slots)` so `curr` is ALWAYS
    /// placed at exact offset `slot * W` and true book end keeps an invariant right edge.
    fn runway_layout(&self, slot: usize) -> (usize, usize, usize) {
        let left_rendered = self.prev_count().min(slot);
        let left_spacer = slot - left_rendered;
        let last_rendered = slot + self.next_count();
        let right_spacer = if self.next1.is_none() || self.next2.is_none() {
            0
        } else {
            RUNWAY_LEN.saturating_sub(last_rendered + 1).max(8)
        };
        let total = last_rendered + 1 + right_spacer;
        (left_spacer, right_spacer, total)
    }
}

/// Render a single `PageSpread` inside a paged cell (always 2 columns when `cols == 2`).
#[allow(clippy::too_many_arguments)]
fn render_spread_page(
    state: AppState,
    spread: &PageSpread,
    sel_blocks: Arc<[ReaderBlock]>,
    anchored_notes: Arc<[AnchoredNote]>,
    cols: usize,
    container_max_w: f32,
    col_width_px: f32,
    col_height_px: f32,
    is_curl: bool,
    enable_selection: bool,
) -> AnyElement {
    let sel_start = spread.first_block_idx.min(sel_blocks.len());
    let sel_end = (spread.last_block_idx + 1).min(sel_blocks.len());
    let max_ribbon_w = notes_margin::max_ribbon_width(cols, is_m3_mobile());

    let inner = if cols == 2 {
        let left_blocks = spread.left.clone();
        let right_blocks = spread.right.clone();
        let notes_l = anchored_notes.clone();
        let notes_r = anchored_notes;
        let mut block_anchors: Vec<RenderedBlockAnchor> = Vec::new();
        let left_with_refs: Vec<(ReaderBlock, Option<ElementRef>)> = left_blocks
            .into_iter()
            .map(|b| {
                if enable_selection {
                    let r = element_ref();
                    block_anchors.push(RenderedBlockAnchor {
                        block_index: b.index,
                        plain_text: b.plain_text.clone(),
                        el_ref: r.clone(),
                        inset_left: 0.0,
                        inset_right: notes_margin::TWO_COL_SPINE_GUTTER,
                    });
                    (b, Some(r))
                } else {
                    (b, None)
                }
            })
            .collect();
        let right_with_refs: Vec<(ReaderBlock, Option<ElementRef>)> = right_blocks
            .into_iter()
            .map(|b| {
                if enable_selection {
                    let r = element_ref();
                    block_anchors.push(RenderedBlockAnchor {
                        block_index: b.index,
                        plain_text: b.plain_text.clone(),
                        el_ref: r.clone(),
                        inset_left: notes_margin::TWO_COL_SPINE_GUTTER,
                        inset_right: 0.0,
                    });
                    (b, Some(r))
                } else {
                    (b, None)
                }
            })
            .collect();
        let anchors_rc = Rc::new(block_anchors);
        // Zero outer gap around the 1px vertical center divider: each column directly touches
        // the spine hairline and reserves `TWO_COL_SPINE_GUTTER` (62px) of clean prose padding,
        // so left-column notes grow leftward from the spine and right-column notes grow rightward
        // from the spine with breathing space for hover expansion & sightline cues!
        let mut row = view()
            .flex_1()
            .w_full()
            .h_full()
            .max_w(px(container_max_w))
            .mx(auto())
            .flex_row()
            .gap(px(0.0))
            .px(px(8.0))
            .py(px(16.0))
            .overflow_hidden();
        if enable_selection {
            let anchors_sel = anchors_rc.clone();
            row = row
                .selectable(true)
                .selection_color(move || state.palette().selection_bg)
                .on_text_selection_change(move |ev: &TextSelectionEvent| {
                    handle_text_selection_change(
                        state,
                        &sel_blocks[sel_start..sel_end],
                        &anchors_sel,
                        ev,
                    );
                });
        }
        row.child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .pl(px(8.0))
                .overflow_hidden()
                .gap(px(10.0))
                .children(left_with_refs.into_iter().map(move |(b, r)| {
                    notes_margin::render_block_row_with_edge_notes_anchored(
                        state,
                        b,
                        &notes_l,
                        None,
                        0.0,
                        col_width_px,
                        Some(col_height_px),
                        max_ribbon_w,
                        notes_margin::RibbonDock::SpineLeft,
                        r.as_ref(),
                    )
                })),
        )
        .child(
            // Crisp editorial center spine hairline distinguishing left vs right margin notes
            view()
                .w(px(1.0))
                .my(px(10.0))
                .bg(move || state.palette().border.opacity(0.88)),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .pr(px(8.0))
                .overflow_hidden()
                .gap(px(10.0))
                .children(right_with_refs.into_iter().map(move |(b, r)| {
                    notes_margin::render_block_row_with_edge_notes_anchored(
                        state,
                        b,
                        &notes_r,
                        None,
                        0.0,
                        col_width_px,
                        Some(col_height_px),
                        max_ribbon_w,
                        notes_margin::RibbonDock::SpineRight,
                        r.as_ref(),
                    )
                })),
        )
    } else {
        // Full-width column so every block's right-edge colored note ribbon sits flush at
        // `right: 0` of the screen while the prose itself remains cleanly centered.
        let page_blocks = spread.left.clone();
        let pad_x = if is_m3_mobile() { 14.0 } else { 16.0 };
        let mut block_anchors: Vec<RenderedBlockAnchor> = Vec::new();
        let page_with_refs: Vec<(ReaderBlock, Option<ElementRef>)> = page_blocks
            .into_iter()
            .map(|b| {
                if enable_selection {
                    let r = element_ref();
                    block_anchors.push(RenderedBlockAnchor {
                        block_index: b.index,
                        plain_text: b.plain_text.clone(),
                        el_ref: r.clone(),
                        inset_left: pad_x,
                        inset_right: pad_x,
                    });
                    (b, Some(r))
                } else {
                    (b, None)
                }
            })
            .collect();
        let anchors_rc = Rc::new(block_anchors);
        let mut col = view()
            .flex_1()
            .w_full()
            .h_full()
            .py(px(16.0))
            .overflow_hidden()
            .gap(px(10.0));
        if enable_selection {
            let anchors_sel = anchors_rc.clone();
            col = col
                .selectable(true)
                .selection_color(move || state.palette().selection_bg)
                .on_text_selection_change(move |ev: &TextSelectionEvent| {
                    handle_text_selection_change(
                        state,
                        &sel_blocks[sel_start..sel_end],
                        &anchors_sel,
                        ev,
                    );
                });
        }
        col.children(page_with_refs.into_iter().map(move |(b, r)| {
            notes_margin::render_block_row_with_edge_notes_anchored(
                state,
                b,
                &anchored_notes,
                Some(container_max_w),
                pad_x,
                col_width_px,
                Some(col_height_px),
                max_ribbon_w,
                notes_margin::RibbonDock::ScreenRight,
                r.as_ref(),
            )
        }))
    };

    if is_curl {
        view()
            .flex_1()
            .w_full()
            .h_full()
            .border_l_1()
            .border_color(move || state.palette().border_subtle.opacity(0.45))
            .child(inner)
            .into_element()
    } else {
        inner.into_element()
    }
}

/// Monotonic sequence guarding async `ElementRef::measure()` lookups when the native
/// platform (such as Android `SelectableView`) omits `TextSelectionEvent::page_bounds`.
static SELECTION_MEASURE_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Clone)]
struct RenderedBlockAnchor {
    block_index: usize,
    plain_text: String,
    el_ref: ElementRef,
    inset_left: f32,
    inset_right: f32,
}

fn sanitize_selection_bounds(bounds: Option<Bounds<Points>>) -> Option<Bounds<Points>> {
    bounds.filter(|b| {
        b.origin.x.0.is_finite()
            && b.origin.y.0.is_finite()
            && b.size.width.0.is_finite()
            && b.size.height.0.is_finite()
            && (b.size.width.0 > 0.5 || b.size.height.0 > 0.5)
    })
}

fn approx_char_units(ch: char) -> f32 {
    if ch.is_ascii_whitespace() {
        0.28
    } else if matches!(ch, 'i' | 'l' | 'I' | 'j' | 't' | 'f' | 'r' | '.' | ',' | ':' | ';' | '!' | '\'' | '|' | '(' | ')') {
        0.32
    } else if matches!(ch, 'm' | 'w' | 'M' | 'W') {
        0.82
    } else if ch.is_ascii() {
        0.54
    } else {
        1.0
    }
}

fn approx_text_units(s: &str) -> f32 {
    s.chars().map(approx_char_units).sum()
}

/// Word-wrap `text` into byte-range lines matching the measured rendered line count as closely
/// as possible so a short trailing line (e.g. `"into."`) never distorts earlier lines' Y offset.
fn wrap_plain_text_into_lines(
    text: &str,
    box_width_px: f32,
    font_size: f32,
    target_lines: usize,
) -> Vec<(usize, usize)> {
    let greedy_wrap = |capacity_units: f32| -> Vec<(usize, usize)> {
        let cap = capacity_units.max(4.0);
        let mut lines: Vec<(usize, usize)> = Vec::new();
        let mut line_start = 0usize;
        let mut line_units = 0.0_f32;
        let mut last_break: Option<(usize, usize)> = None; // (line_end_before_ws, next_start_after_ws)
        let mut idx = 0usize;
        let bytes = text.as_bytes();

        while idx < bytes.len() {
            let ch = text[idx..].chars().next().unwrap();
            let next = idx + ch.len_utf8();
            if ch == '\n' {
                lines.push((line_start, idx));
                line_start = next;
                line_units = 0.0;
                last_break = None;
                idx = next;
                continue;
            }
            let u = approx_char_units(ch);
            if line_units + u > cap && idx > line_start {
                if let Some((brk_end, next_start)) = last_break {
                    lines.push((line_start, brk_end));
                    line_start = next_start.min(text.len());
                    line_units = approx_text_units(&text[line_start..next]);
                    last_break = None;
                } else {
                    lines.push((line_start, idx));
                    line_start = idx;
                    line_units = u;
                }
            } else {
                line_units += u;
            }
            if ch.is_ascii_whitespace() {
                let mut after_ws = next;
                while after_ws < bytes.len() {
                    let c2 = text[after_ws..].chars().next().unwrap();
                    if c2 == ' ' || c2 == '\t' {
                        after_ws += c2.len_utf8();
                    } else {
                        break;
                    }
                }
                if idx > line_start {
                    last_break = Some((idx, after_ws));
                }
            }
            idx = next;
        }
        if line_start < text.len() || lines.is_empty() {
            lines.push((line_start.min(text.len()), text.len()));
        }
        lines
    };

    let base_cap = (box_width_px / font_size.max(10.0)).max(6.0);
    let mut best = greedy_wrap(base_cap);
    if target_lines <= 1 || best.len() == target_lines {
        return best;
    }
    let mut best_diff = best.len().abs_diff(target_lines);
    let mut lo = base_cap * 0.65;
    let mut hi = base_cap * 1.45;
    for _ in 0..6 {
        let mid = (lo + hi) * 0.5;
        let cand = greedy_wrap(mid);
        let diff = cand.len().abs_diff(target_lines);
        if diff < best_diff {
            best_diff = diff;
            best = cand.clone();
            if diff == 0 {
                break;
            }
        }
        if cand.len() > target_lines {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    best
}

/// Estimate the on-screen `Bounds<Points>` of `needle` inside a rendered block whose
/// root-surface content box is `block_bounds`. Used on Android (where `SelectableView`
/// omits `TextSelectionEvent::page_bounds`) so the floating toolbar anchors right next to
/// the selected word instead of falling back to the bottom of the screen.
pub(crate) fn estimate_selection_bounds_in_block(
    block_bounds: Bounds<Points>,
    block_plain_text: &str,
    needle: &str,
    font_size: f32,
    line_spacing: f32,
) -> Bounds<Points> {
    let bx = block_bounds.origin.x.0;
    let by = block_bounds.origin.y.0;
    let bw = block_bounds.size.width.0.max(24.0);
    let bh = block_bounds.size.height.0.max(16.0);

    let est_line_h = (font_size * line_spacing).clamp(18.0, 64.0);
    let est_lines = (bh / est_line_h).round().max(1.0) as usize;

    let clean_needle = needle
        .trim()
        .strip_prefix("• ")
        .or_else(|| needle.trim().strip_prefix("•"))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(needle.trim());

    let span = if !clean_needle.is_empty() {
        block_plain_text
            .find(clean_needle)
            .map(|s| (s, s + clean_needle.len()))
            .or_else(|| find_whitespace_normalized(block_plain_text, clean_needle))
            .or_else(|| {
                let first_line = clean_needle
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())?;
                block_plain_text
                    .find(first_line)
                    .map(|s| (s, s + first_line.len()))
            })
    } else {
        None
    };

    let Some((sel_start, sel_end)) = span else {
        let h = bh.min(est_line_h);
        return Bounds {
            origin: point(px(bx), px(by)),
            size: size(px(bw), px(h)),
        };
    };

    if est_lines <= 1 || block_plain_text.is_empty() {
        let total_w = approx_text_units(block_plain_text).max(1.0);
        let pre_w = approx_text_units(&block_plain_text[..sel_start]);
        let sel_w = approx_text_units(&block_plain_text[sel_start..sel_end]).max(0.8);
        let x1 = bx + bw * (pre_w / total_w).clamp(0.0, 0.90);
        let w = (bw * (sel_w / total_w)).clamp(20.0, (bx + bw - x1).max(20.0));
        return Bounds {
            origin: point(px(x1), px(by)),
            size: size(px(w), px(bh)),
        };
    }

    let wrapped = wrap_plain_text_into_lines(block_plain_text, bw, font_size, est_lines);
    let line_count = wrapped.len().max(1);
    let line_h = bh / line_count as f32;

    let find_line_idx = |byte_pos: usize| -> usize {
        wrapped
            .iter()
            .position(|&(ls, le)| byte_pos >= ls && byte_pos < le)
            .or_else(|| wrapped.iter().rposition(|&(ls, _)| byte_pos >= ls))
            .unwrap_or(0)
    };

    let start_line = find_line_idx(sel_start);
    let end_line = find_line_idx(sel_end.saturating_sub(1).max(sel_start));

    let y1 = by + start_line as f32 * line_h;
    let y2 = by + (end_line + 1) as f32 * line_h;

    let (x1, w) = if start_line == end_line {
        let (ls, le) = wrapped[start_line];
        let max_line_units = wrapped
            .iter()
            .map(|&(a, b)| approx_text_units(&block_plain_text[a..b]))
            .fold(1.0_f32, f32::max);
        let clamped_s = sel_start.clamp(ls, le);
        let clamped_e = sel_end.clamp(clamped_s, le);
        let pre_units = approx_text_units(&block_plain_text[ls..clamped_s]);
        let sel_units = approx_text_units(&block_plain_text[clamped_s..clamped_e]).max(0.8);
        let lx = bx + bw * (pre_units / max_line_units).clamp(0.0, 0.90);
        let lw = (bw * (sel_units / max_line_units)).clamp(24.0, (bx + bw - lx).max(24.0));
        (lx, lw)
    } else {
        (bx, bw)
    };

    Bounds {
        origin: point(px(x1), px(y1)),
        size: size(px(w), px((y2 - y1).max(line_h))),
    }
}

fn pick_matching_anchor<'a>(
    anchors: &'a [RenderedBlockAnchor],
    block_index: usize,
    needle: &str,
) -> Option<&'a RenderedBlockAnchor> {
    let clean = needle
        .trim()
        .strip_prefix("• ")
        .or_else(|| needle.trim().strip_prefix("•"))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(needle.trim());

    let contains_needle = |plain: &str| {
        !clean.is_empty()
            && (plain.contains(clean) || find_whitespace_normalized(plain, clean).is_some())
    };

    // 1. Exact block index AND this rendered chunk contains the selected text (handles split blocks).
    anchors
        .iter()
        .find(|a| a.block_index == block_index && contains_needle(&a.plain_text))
        // 2. Any rendered chunk matching the block index.
        .or_else(|| anchors.iter().find(|a| a.block_index == block_index))
        // 3. Any rendered chunk containing the selected text.
        .or_else(|| anchors.iter().find(|a| contains_needle(&a.plain_text)))
}

fn handle_text_selection_change(
    state: AppState,
    blocks: &[ReaderBlock],
    anchors: &[RenderedBlockAnchor],
    ev: &TextSelectionEvent,
) {
    if ev.dragging {
        SELECTION_MEASURE_SEQ.fetch_add(1, Ordering::SeqCst);
        if state.selection.get_untracked().is_some() {
            state.selection.set(None);
        }
        return;
    }
    let trimmed = ev.text.trim();
    if trimmed.is_empty() {
        // IMPORTANT: On native platforms (macOS/iOS/Android/Windows/Linux), pressing mouse-down
        // on a button inside `selection_toolbar_overlay` sits outside the `selectable(true)` text
        // view, so NSH clears the native text selection on MouseDown and fires `SelectionChange`
        // with `text == ""` BEFORE MouseUp can deliver `on_press` to the toolbar button!
        // Clicking *outside* the floating toolbar is already handled reliably by the overlay's
        // `.on_press_outside(...)` listener, Escape via `.on_cancel(...)`, and new drags above.
        return;
    }
    let page_bounds = sanitize_selection_bounds(ev.page_bounds);
    let same_text = state
        .selection
        .get_untracked()
        .is_some_and(|prev| prev.text == trimmed);
    if same_text {
        if let Some(pb) = page_bounds {
            state.selection.update(|cur| {
                if let Some(sel) = cur {
                    sel.page_bounds = Some(pb);
                }
            });
        }
        return;
    }
    let Some(mut resolved) =
        resolve_selection_in_blocks_with_hint(blocks, trimmed, page_bounds, ev.start)
    else {
        return;
    };

    if resolved.page_bounds.is_some() {
        SELECTION_MEASURE_SEQ.fetch_add(1, Ordering::SeqCst);
        state.selection.set(Some(resolved));
        return;
    }

    // Native Android (`SelectableView`) omits `page_bounds` from `SELECTION_CHANGE`.
    // Measure the rendered prose block's exact root-surface box via `ElementRef::measure()`
    // and estimate the selected line/word box so the floating toolbar anchors right beside
    // the selected text instead of falling back to the bottom of the screen.
    let Some(anchor) = pick_matching_anchor(anchors, resolved.block_index, &resolved.text) else {
        SELECTION_MEASURE_SEQ.fetch_add(1, Ordering::SeqCst);
        state.selection.set(Some(resolved));
        return;
    };

    let req_seq = SELECTION_MEASURE_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    let el_ref = anchor.el_ref.clone();
    let chunk_plain = anchor.plain_text.clone();
    let inset_left = anchor.inset_left;
    let inset_right = anchor.inset_right;
    let settings = state.settings.get_untracked();
    let font_size = settings.font_size.unwrap_or(DEFAULT_READER_FONT_SIZE);
    let line_spacing = settings.spacing.plain_line_spacing();

    spawn(async move {
        let measured = el_ref.measure().await;
        if SELECTION_MEASURE_SEQ.load(Ordering::SeqCst) != req_seq {
            return;
        }
        let computed_bounds = measured.and_then(|m| {
            let content_w = (m.frame.size.width.0 - inset_left - inset_right).max(24.0);
            let b = Bounds {
                origin: point(px(m.page.x.0 + inset_left), m.page.y),
                size: size(px(content_w), m.frame.size.height),
            };
            sanitize_selection_bounds(Some(b)).map(|clean_b| {
                estimate_selection_bounds_in_block(
                    clean_b,
                    &chunk_plain,
                    &resolved.text,
                    font_size,
                    line_spacing,
                )
            })
        });
        resolved.page_bounds = computed_bounds;
        state.selection.set(Some(resolved));
    });
}

/// Find `needle` in `haystack` after collapsing ASCII whitespace runs (`\r`, `\n`, `\t`, `' '`)
/// to single spaces, returning the exact `(start_byte, end_byte)` span inside raw `haystack`.
fn find_whitespace_normalized(haystack: &str, needle: &str) -> Option<(usize, usize)> {
    let norm_needle: String = needle.split_whitespace().collect::<Vec<_>>().join(" ");
    if norm_needle.is_empty() {
        return None;
    }
    let mut norm = String::with_capacity(haystack.len());
    // Maps each byte index in `norm` to `(raw_start_byte, raw_end_byte)` in `haystack`.
    let mut spans: Vec<(usize, usize)> = Vec::with_capacity(haystack.len());
    let mut in_ws = false;
    let mut ws_start = 0usize;
    let mut ws_end = 0usize;

    for (idx, ch) in haystack.char_indices() {
        let end = idx + ch.len_utf8();
        if ch.is_ascii_whitespace() {
            if !in_ws {
                ws_start = idx;
                in_ws = true;
            }
            ws_end = end;
        } else {
            if in_ws {
                if !norm.is_empty() {
                    norm.push(' ');
                    spans.push((ws_start, ws_end));
                }
                in_ws = false;
            }
            norm.push(ch);
            for _ in 0..ch.len_utf8() {
                spans.push((idx, end));
            }
        }
    }

    let pos = norm.find(&norm_needle)?;
    let end_idx = pos + norm_needle.len();
    let raw_start = spans.get(pos)?.0;
    let raw_end = spans.get(end_idx.checked_sub(1)?)?.1;
    Some((raw_start, raw_end))
}

#[cfg(test)]
fn resolve_selection_in_blocks(
    blocks: &[ReaderBlock],
    selected_text: &str,
    page_bounds: Option<Bounds<Points>>,
) -> Option<ReaderSelectionState> {
    resolve_selection_in_blocks_with_hint(blocks, selected_text, page_bounds, None)
}

fn resolve_selection_in_blocks_with_hint(
    blocks: &[ReaderBlock],
    selected_text: &str,
    page_bounds: Option<Bounds<Points>>,
    start_utf16_hint: Option<u32>,
) -> Option<ReaderSelectionState> {
    let cleaned = strip_typography_artifacts(selected_text);
    let raw_needle = cleaned.trim();
    if raw_needle.is_empty() {
        return None;
    }
    let needle = raw_needle
        .strip_prefix("• ")
        .or_else(|| raw_needle.strip_prefix("•"))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(raw_needle);

    // Collect every exact occurrence across visible blocks; when the same short word
    // (e.g. "week" or "the") appears multiple times, use NSH's UTF-16 `start` offset to
    // pinpoint the exact occurrence the reader actually selected!
    let mut exact_hits: Vec<(usize, usize, usize, u32)> = Vec::new();
    let mut running_utf16 = 0u32;
    for (b_pos, block) in blocks.iter().enumerate() {
        let mut search_from = 0usize;
        while let Some(rel) = block.plain_text[search_from..].find(needle) {
            let pos = search_from + rel;
            let prefix_u16 = block.plain_text[..pos].encode_utf16().count() as u32;
            exact_hits.push((b_pos, pos, pos + needle.len(), running_utf16 + prefix_u16));
            search_from = pos + needle.len().max(1);
        }
        running_utf16 = running_utf16.saturating_add(block.plain_text.encode_utf16().count() as u32 + 1);
    }

    if let Some(&(b_pos, start, end, _)) = match start_utf16_hint {
        Some(hint) if exact_hits.len() > 1 => exact_hits
            .iter()
            .min_by_key(|&&(_, _, _, approx_u16)| approx_u16.abs_diff(hint)),
        _ => exact_hits.first(),
    } {
        let block = &blocks[b_pos];
        let ctx = context_sentence(&block.plain_text, start);
        return Some(ReaderSelectionState {
            text: raw_needle.to_string(),
            block_index: block.index,
            start_char: start,
            end_char: end.min(block.plain_text.len()),
            context: ctx,
            page_bounds,
            ai_mode: false,
            more_open: false,
            ai_input: String::new(),
        });
    }

    // Whitespace-normalized fallback (handles pretty-printed EPUB `<li>\n  <p>...` blocks cleanly).
    for block in blocks {
        if let Some((start, end)) = find_whitespace_normalized(&block.plain_text, needle) {
            let ctx = context_sentence(&block.plain_text, start);
            return Some(ReaderSelectionState {
                text: raw_needle.to_string(),
                block_index: block.index,
                start_char: start,
                end_char: end.min(block.plain_text.len()),
                context: ctx,
                page_bounds,
                ai_mode: false,
                more_open: false,
                ai_input: String::new(),
            });
        }
    }

    // First-line fallback for multi-paragraph selections.
    let first_line = needle
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or(needle);
    for block in blocks {
        if !first_line.is_empty()
            && let Some(pos) = block.plain_text.find(first_line)
        {
            let ctx = context_sentence(&block.plain_text, pos);
            return Some(ReaderSelectionState {
                text: raw_needle.to_string(),
                block_index: block.index,
                start_char: pos,
                end_char: (pos + first_line.len()).min(block.plain_text.len()),
                context: ctx,
                page_bounds,
                ai_mode: false,
                more_open: false,
                ai_input: String::new(),
            });
        }
    }
    Some(ReaderSelectionState {
        text: raw_needle.to_string(),
        block_index: 0,
        start_char: 0,
        end_char: 0,
        context: raw_needle.to_string(),
        page_bounds,
        ai_mode: false,
        more_open: false,
        ai_input: String::new(),
    })
}

pub fn reader_page(state: AppState) -> AnyElement {
    let is_compact = computed(move || window().width < px(760.0));
    let m3 = computed(is_m3_mobile);

    let word_card_key = computed(move || state.word_card.get().map(|c| c.word));
    let selection_key = computed(move || {
        state
            .selection
            .get()
            .map(|s| (s.block_index, s.start_char, s.end_char, s.page_bounds.is_some()))
    });

    view()
        .flex_1()
        .w_full()
        .h_full()
        .bg(move || state.palette().surface_bg(m3.get()))
        // Top toolbar: Option A clean M3 Top App Bar on Android/mobile, full editorial bar on desktop
        .child(dynamic(move || {
            if m3.get() {
                m3_reader_top_toolbar(state).into_element()
            } else {
                reader_top_toolbar(state).into_element()
            }
        }))
        // Main reading body + optional docked Reader AI side panel
        .child(
            view()
                .flex_1()
                .flex_row()
                .w_full()
                .overflow_hidden()
                .child(
                    when(
                        move || !(is_compact.get() && state.reader_ai_open.get()),
                        move || reader_reading_surface(state),
                    ),
                )
                .child(when(
                    move || state.reader_ai_open.get(),
                    move || crate::ui::chat::reader_ai_side_panel(state, is_compact),
                )),
        )
        // Popovers & Overlays (keyed `dynamic` so switching popovers/words in 1 click updates live)
        .child(dynamic(move || {
            let kind = state.reader_popover.get();
            (kind != ReaderPopover::None).then(|| popovers::active_reader_popover(state))
        }))
        .child(dynamic(move || {
            word_card_key
                .get()
                .map(|_| popovers::word_card_overlay(state))
        }))
        .child(dynamic(move || {
            selection_key
                .get()
                .map(|_| popovers::selection_toolbar_overlay(state))
        }))
        .child(dynamic(move || {
            state
                .note_composer
                .get()
                .map(|comp| notes_margin::note_composer_overlay(state, comp))
        }))
        .child(dynamic(move || {
            state
                .lightbox_image
                .get()
                .map(|_| popovers::lightbox_overlay(state))
        }))
        .child(dynamic(move || {
            state
                .footnote_preview
                .get()
                .map(|_| popovers::footnote_preview_overlay(state))
        }))
        .child(dynamic(move || {
            state
                .table_preview
                .get()
                .map(|_| popovers::table_preview_overlay(state))
        }))
        .into_element()
}

/// Option A Warm Editorial M3 Top App Bar for Android/mobile (`54dp`, warm xuan surface):
/// `←` back arrow, centered truncated title, `aA` sheet trigger, Bookmark toggle, and `⋮` Tools sheet.
fn m3_reader_top_toolbar(state: AppState) -> View {
    let toggle_popover = move |target: ReaderPopover| {
        state.word_card.set(None);
        state.selection.set(None);
        if state.reader_popover.get_untracked() == target {
            state.reader_popover.set(ReaderPopover::None);
        } else {
            state.reader_popover.set(target);
        }
    };

    view()
        .test_id("m3-reader-top-bar")
        .flex_row()
        .items_center()
        .justify_between()
        .h(px(54.0))
        .px(px(8.0))
        .gap(px(4.0))
        .bg(move || state.palette().m3.surface)
        // Left: Back arrow
        .child(
            view()
                .test_id("m3-reader-back-btn")
                .w(px(42.0))
                .h(px(42.0))
                .rounded(px(999.0))
                .items_center()
                .justify_center()
                .hover(|s| s.opacity(0.8))
                .active(|s| s.opacity(0.65))
                .cursor(Cursor::Pointer)
                .on_press(move || state.navigate(AppPage::Library))
                .child(icon(icons::ARROW_LEFT, 20.0, move || {
                    AdaptiveColor::from(state.palette().m3.on_surface)
                })),
        )
        // Center: Book / Chapter title
        .child(
            text(move || {
                state
                    .reader_book
                    .get()
                    .map(|b| b.title())
                    .unwrap_or_else(|| state.t("reader").to_string())
            })
            .flex_1()
            .min_w(px(0.0))
            .text_center()
            .text_size(px(15.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(move || state.palette().m3.on_surface)
            .truncate(),
        )
        // Right: aA + Bookmark + ⋮ Tools Sheet
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(2.0))
                .child(
                    view()
                        .test_id("m3-reader-aa-btn")
                        .px(px(10.0))
                        .h(px(38.0))
                        .rounded(px(999.0))
                        .items_center()
                        .justify_center()
                        .bg(move || {
                            if state.reader_popover.get() == ReaderPopover::Customise {
                                state.palette().m3.primary_container
                            } else {
                                transparent_black()
                            }
                        })
                        .hover(|s| s.opacity(0.84))
                        .active(|s| s.opacity(0.7))
                        .cursor(Cursor::Pointer)
                        .on_press(move || toggle_popover(ReaderPopover::Customise))
                        .child(
                            text("aA")
                                .text_size(px(15.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || {
                                    let m3 = state.palette().m3;
                                    if state.reader_popover.get() == ReaderPopover::Customise {
                                        m3.on_primary_container
                                    } else {
                                        m3.on_surface
                                    }
                                }),
                        ),
                )
                .child(dynamic(move || {
                    let marked = state.is_current_bookmarked();
                    view()
                        .w(px(40.0))
                        .h(px(40.0))
                        .rounded(px(999.0))
                        .items_center()
                        .justify_center()
                        .hover(|s| s.opacity(0.84))
                        .active(|s| s.opacity(0.68))
                        .cursor(Cursor::Pointer)
                        .on_press(move || state.toggle_bookmark())
                        .child(icon(
                            if marked {
                                icons::BOOKMARK_FILLED
                            } else {
                                icons::BOOKMARK
                            },
                            18.5,
                            move || {
                                let m3 = state.palette().m3;
                                AdaptiveColor::from(if marked {
                                    m3.primary
                                } else {
                                    m3.on_surface
                                })
                            },
                        ))
                }))
                .child(
                    view()
                        .test_id("m3-reader-tools-btn")
                        .w(px(40.0))
                        .h(px(40.0))
                        .rounded(px(999.0))
                        .items_center()
                        .justify_center()
                        .bg(move || {
                            if state.reader_popover.get() == ReaderPopover::Tools {
                                state.palette().m3.primary_container
                            } else {
                                transparent_black()
                            }
                        })
                        .hover(|s| s.opacity(0.84))
                        .active(|s| s.opacity(0.68))
                        .cursor(Cursor::Pointer)
                        .on_press(move || toggle_popover(ReaderPopover::Tools))
                        .child(icon(icons::MORE_VERTICAL, 19.0, move || {
                            let m3 = state.palette().m3;
                            AdaptiveColor::from(
                                if state.reader_popover.get() == ReaderPopover::Tools {
                                    m3.on_primary_container
                                } else {
                                    m3.on_surface
                                },
                            )
                        })),
                ),
        )
}

fn reader_top_toolbar(state: AppState) -> View {
    let toggle_popover = move |target: ReaderPopover| {
        state.word_card.set(None);
        state.selection.set(None);
        if state.reader_popover.get_untracked() == target {
            state.reader_popover.set(ReaderPopover::None);
        } else {
            state.reader_popover.set(target);
        }
    };

    view()
        .flex_row()
        .items_center()
        .justify_between()
        .px(px(16.0))
        .py(px(9.0))
        .bg(move || state.palette().sidebar)
        .border_b_1()
        .border_color(move || state.palette().border_subtle)
        .gap(px(10.0))
        // Left cluster: Back, TOC, Bookmarks, Notes
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .px(px(8.0))
                        .py(px(5.0))
                        .rounded(px(8.0))
                        .hover(|s| s.opacity(0.8))
                        .cursor(Cursor::Pointer)
                        .on_press(move || state.navigate(AppPage::Library))
                        .child(icon(icons::CHEVRON_LEFT, 16.0, move || {
                            AdaptiveColor::from(state.palette().text_muted)
                        }))
                        .child(
                            text(move || state.t("library"))
                                .text_size(px(13.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || state.palette().text_muted),
                        ),
                )
                .child(
                    view()
                        .w(px(1.0))
                        .h(px(16.0))
                        .mx(px(4.0))
                        .bg(move || state.palette().border_subtle),
                )
                .child(icon_btn(
                    state,
                    icons::LIST,
                    16.0,
                    move || state.reader_popover.get() == ReaderPopover::Toc,
                    move || toggle_popover(ReaderPopover::Toc),
                ))
                .child(icon_btn(
                    state,
                    icons::BOOKMARK,
                    15.5,
                    move || state.reader_popover.get() == ReaderPopover::Bookmarks,
                    move || toggle_popover(ReaderPopover::Bookmarks),
                ))
                .child(icon_btn(
                    state,
                    icons::NOTES,
                    15.5,
                    move || state.reader_popover.get() == ReaderPopover::Notes,
                    move || toggle_popover(ReaderPopover::Notes),
                )),
        )
        // Center: Book Title + Current Chapter
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .items_center()
                .justify_center()
                .px(px(8.0))
                .child(
                    text(move || {
                        state
                            .reader_book
                            .get()
                            .map(|b| b.title())
                            .unwrap_or_else(|| state.t("reader").to_string())
                    })
                    .w_full()
                    .min_w(px(0.0))
                    .text_center()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || state.palette().text)
                    .truncate(),
                ),
        )
        // Right cluster: Focus Mode, aA Customise, Search, Reader AI, Bookmark toggle
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(5.0))
                        .px(px(9.0))
                        .h(px(30.0))
                        .rounded(px(8.0))
                        .bg(move || {
                            if state.focus_mode.get() {
                                state.palette().accent_soft
                            } else {
                                transparent_black()
                            }
                        })
                        .border_1()
                        .border_color(move || {
                            if state.focus_mode.get() {
                                state.palette().accent.opacity(0.32)
                            } else {
                                transparent_black()
                            }
                        })
                        .hover(|s| s.opacity(0.84))
                        .cursor(Cursor::Pointer)
                        .on_press(move || state.toggle_focus_mode())
                        .child(icon(icons::FOCUS_TARGET, 14.5, move || {
                            let p = state.palette();
                            AdaptiveColor::from(if state.focus_mode.get() {
                                p.accent
                            } else {
                                p.text_muted
                            })
                        }))
                        .child(
                            text(move || state.t("focus_mode_short"))
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || {
                                    let p = state.palette();
                                    if state.focus_mode.get() {
                                        p.accent
                                    } else {
                                        p.text_muted
                                    }
                                }),
                        ),
                )
                .child(
                    view()
                        .px(px(9.0))
                        .h(px(32.0))
                        .rounded(px(8.0))
                        .items_center()
                        .justify_center()
                        .bg(move || {
                            if state.reader_popover.get() == ReaderPopover::Customise {
                                state.palette().accent_soft
                            } else {
                                transparent_black()
                            }
                        })
                        .hover(|s| s.opacity(0.8))
                        .cursor(Cursor::Pointer)
                        .on_press(move || toggle_popover(ReaderPopover::Customise))
                        .child(
                            text("aA")
                                .text_size(px(14.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || {
                                    let p = state.palette();
                                    if state.reader_popover.get() == ReaderPopover::Customise {
                                        p.accent
                                    } else {
                                        p.text_muted
                                    }
                                }),
                        ),
                )
                .child(icon_btn(
                    state,
                    icons::SEARCH,
                    15.5,
                    move || state.reader_popover.get() == ReaderPopover::Search,
                    move || toggle_popover(ReaderPopover::Search),
                ))
                .child(icon_btn(
                    state,
                    icons::SPARKLES,
                    15.5,
                    move || state.reader_ai_open.get(),
                    move || {
                        let next = !state.reader_ai_open.get_untracked();
                        state.reader_ai_open.set(next);
                        if next {
                            state.reader_popover.set(ReaderPopover::None);
                        }
                    },
                ))
                .child(dynamic(move || {
                    let marked = state.is_current_bookmarked();
                    icon_btn(
                        state,
                        if marked {
                            icons::BOOKMARK_FILLED
                        } else {
                            icons::BOOKMARK
                        },
                        15.5,
                        marked,
                        move || state.toggle_bookmark(),
                    )
                })),
        )
}

fn reader_reading_surface(state: AppState) -> View {
    // Memoize column-aware pagination across `page_idx` changes so swiping through all pages
    // of a chapter NEVER re-paginates or tears down the native 120Hz horizontal pager!
    let pagination = computed(move || {
        let settings = state.settings.get();
        let _notes_rev = state.reader_anchored_notes_rev.get();
        let blocks = state.chapter_blocks.get();
        let ch_idx = state.chapter_idx.get();
        let book_handle = state.reader_book.get();
        let cur_anchored_notes: Arc<[AnchoredNote]> = book_handle
            .as_ref()
            .map(|h| Arc::from(h.chapter_anchored_notes(ch_idx)))
            .unwrap_or_else(|| Arc::from([]));
        let win = window();
        let ai_w = if state.reader_ai_open.get() && win.width.0 >= 760.0 {
            360.0
        } else {
            0.0
        };
        let avail_reader_w = (win.width.0 - ai_w).max(320.0);
        let cols = effective_columns(settings.columns, avail_reader_w);
        let font_size = settings
            .font_size
            .unwrap_or(crate::palette::DEFAULT_READER_FONT_SIZE);
        let line_spacing = settings.spacing.plain_line_spacing();
        let metrics = compute_layout_metrics_for(
            settings.text_width,
            avail_reader_w,
            win.height.0,
            cols,
            is_m3_mobile(),
        );
        let pages = Arc::new(paginate_spreads(
            &blocks,
            metrics.col_width_px,
            metrics.col_height_px,
            font_size,
            line_spacing,
            cols,
            settings.gloss_enabled,
            settings.gloss_font_size,
            settings.indent_paragraphs,
        ));
        let (prev_chapter, next_chapter) = book_handle
            .as_ref()
            .map(|h| find_adjacent_non_blank_chapters(h, ch_idx))
            .unwrap_or((None, None));
        let (prev_chapter_last, prev_chapter_second_last) = prev_chapter
            .and_then(|prev_ch| {
                let handle = book_handle.as_ref()?;
                let adj_blocks = handle.chapter_blocks_cached(prev_ch, settings.gloss_enabled);
                let adj_notes: Arc<[AnchoredNote]> = Arc::from(handle.chapter_anchored_notes(prev_ch));
                let adj_pages = paginate_spreads(
                    &adj_blocks,
                    metrics.col_width_px,
                    metrics.col_height_px,
                    font_size,
                    line_spacing,
                    cols,
                    settings.gloss_enabled,
                    settings.gloss_font_size,
                    settings.indent_paragraphs,
                );
                let len = adj_pages.len();
                let last_idx = len.checked_sub(1)?;
                let last = Some(RenderedPageSlot {
                    coord: PageCoord {
                        chapter: prev_ch,
                        page: last_idx,
                    },
                    spread: adj_pages[last_idx].clone(),
                    blocks: adj_blocks.clone(),
                    anchored_notes: adj_notes.clone(),
                });
                let second_last = len.checked_sub(2).map(|idx| RenderedPageSlot {
                    coord: PageCoord {
                        chapter: prev_ch,
                        page: idx,
                    },
                    spread: adj_pages[idx].clone(),
                    blocks: adj_blocks,
                    anchored_notes: adj_notes,
                });
                Some((last, second_last))
            })
            .unwrap_or((None, None));
        let (next_chapter_first, next_chapter_second) = next_chapter
            .and_then(|next_ch| {
                let handle = book_handle.as_ref()?;
                let adj_blocks = handle.chapter_blocks_cached(next_ch, settings.gloss_enabled);
                let adj_notes: Arc<[AnchoredNote]> = Arc::from(handle.chapter_anchored_notes(next_ch));
                let adj_pages = paginate_spreads(
                    &adj_blocks,
                    metrics.col_width_px,
                    metrics.col_height_px,
                    font_size,
                    line_spacing,
                    cols,
                    settings.gloss_enabled,
                    settings.gloss_font_size,
                    settings.indent_paragraphs,
                );
                let first = adj_pages.first().cloned().map(|sp| RenderedPageSlot {
                    coord: PageCoord {
                        chapter: next_ch,
                        page: 0,
                    },
                    spread: sp,
                    blocks: adj_blocks.clone(),
                    anchored_notes: adj_notes.clone(),
                });
                let second = adj_pages.get(1).cloned().map(|sp| RenderedPageSlot {
                    coord: PageCoord {
                        chapter: next_ch,
                        page: 1,
                    },
                    spread: sp,
                    blocks: adj_blocks,
                    anchored_notes: adj_notes,
                });
                Some((first, second))
            })
            .unwrap_or((None, None));
        PaginationSnapshot {
            chapter_idx: ch_idx,
            blocks,
            anchored_notes: cur_anchored_notes,
            pages,
            cols,
            metrics,
            turn_mode: settings.turn_mode,
            prev_chapter_last,
            prev_chapter_second_last,
            next_chapter_first,
            next_chapter_second,
        }
    });

    // O(1) sliding 5-page window `[Prev2 | Prev1 | Current | Next1 | Next2]` (seamlessly
    // spans chapter boundaries so even rapid back-to-back swipes always find live pages ready).
    let pager_window = computed(move || {
        let snap = pagination.get();
        let page_count = snap.pages.len().max(1);
        let cur_page = state.page_idx.get().min(page_count - 1);
        let mk = |page: usize| RenderedPageSlot {
            coord: PageCoord {
                chapter: snap.chapter_idx,
                page,
            },
            spread: snap.pages[page].clone(),
            blocks: snap.blocks.clone(),
            anchored_notes: snap.anchored_notes.clone(),
        };
        let curr = mk(cur_page);
        let prev1 = if cur_page > 0 {
            Some(mk(cur_page - 1))
        } else {
            snap.prev_chapter_last.clone()
        };
        let prev2 = if cur_page > 1 {
            Some(mk(cur_page - 2))
        } else if cur_page == 1 {
            snap.prev_chapter_last.clone()
        } else {
            snap.prev_chapter_second_last.clone()
        };
        let next1 = if cur_page + 1 < page_count {
            Some(mk(cur_page + 1))
        } else {
            snap.next_chapter_first.clone()
        };
        let next2 = if cur_page + 2 < page_count {
            Some(mk(cur_page + 2))
        } else if cur_page + 1 < page_count {
            snap.next_chapter_first.clone()
        } else {
            snap.next_chapter_second.clone()
        };
        PagerWindow {
            prev2,
            prev1,
            curr,
            next1,
            next2,
            cols: snap.cols,
            container_max_w: snap.metrics.container_max_w,
            col_width_px: snap.metrics.col_width_px,
            col_height_px: snap.metrics.col_height_px,
            is_curl: snap.turn_mode == ReaderTurnMode::Curl,
            typography_polish: state.typography_polish.get(),
        }
    });

    // Resolve pending block jumps (TOC sub-sections, bookmarks, search hits, resume progress)
    // cleanly into the exact `page_idx` before rendering.
    effect(move || {
        let Some(target_blk) = state.pending_target_block.get() else {
            return;
        };
        let snap = pagination.get();
        let page_count = snap.pages.len().max(1);
        let target_page = snap
            .pages
            .iter()
            .position(|sp| target_blk >= sp.first_block_idx && target_blk <= sp.last_block_idx)
            .or_else(|| snap.pages.iter().position(|sp| sp.last_block_idx >= target_blk))
            .unwrap_or(0)
            .min(page_count - 1);
        batch(|| {
            state.total_chapter_pages.set(page_count);
            state.page_idx.set(target_page);
            state.pending_target_block.set(None);
        });
    });

    // Keep `total_chapter_pages`, clamped `page_idx`, and `visible_block_range` synced purely
    // outside view-builder `dynamic` closures.
    effect(move || {
        let snap = pagination.get();
        let page_count = snap.pages.len().max(1);
        let raw_page = state.page_idx.get();
        let cur_page = raw_page.min(page_count - 1);
        let spread = &snap.pages[cur_page];
        let vis_range = (spread.first_block_idx, spread.last_block_idx);
        if state.total_chapter_pages.get_untracked() != page_count {
            state.total_chapter_pages.set(page_count);
        }
        if raw_page != cur_page {
            state.page_idx.set(cur_page);
        }
        if state.visible_block_range.get_untracked() != vis_range {
            state.visible_block_range.set(vis_range);
        }
    });

    let is_paged_mode = computed(move || state.settings.get().turn_mode.is_paged());

    view()
        .flex_1()
        .h_full()
        .overflow_hidden()
        .child(dynamic(move || {
            if state.reader_loading.get() {
                return view()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap(px(10.0))
                    .child(
                        text(move || state.t("loading_book"))
                            .text_size(px(15.0))
                            .text_color(move || state.palette().text_muted),
                    )
                    .into_element();
            }
            if let Some(err) = state.reader_error.get() {
                return view()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .p(px(32.0))
                    .gap(px(12.0))
                    .child(
                        text(err)
                            .text_size(px(14.5))
                            .text_color(move || state.palette().danger),
                    )
                    .child(secondary_btn(
                        state,
                        move || state.t("library"),
                        move || state.navigate(AppPage::Library),
                    ))
                    .into_element();
            }

            if state.focus_mode.get() {
                return reader_focus_stage(state).into_element();
            }

            if is_paged_mode.get() {
                // Persistent 5-slot Virtual-Runway 120Hz Horizontal Pager:
                // - Eliminates NSH's sticky 50%-width / 300pt/s `snap_target` and 600ms snap tail
                //   by handling release physics directly in `on_scroll_drag_end` with a crisp
                //   4.5%-width / 110pt/s threshold and `Command::ScrollTo` cubic ease-out.
                // - Advances monotonically across a wide virtual runway (`RUNWAY_LEN = 257`) with
                //   5 live pages (`[Prev2 | Prev1 | Current | Next1 | Next2]`) so consecutive
                //   rapid swipes or keypresses NEVER hit an edge wall, NEVER require mid-flight
                //   recentering, and NEVER stall in place.
                let pager_ref = element_ref();
                let init_win = pager_window.get_untracked();
                let pager_w = signal(pagination.get_untracked().metrics.stage_width_px.max(240.0));
                let layout_ready = signal(false);
                let runway_slot = signal(init_win.ideal_rest_slot());
                let synced_coord: Stored<Option<PageCoord>> = stored(None);
                let synced_w: Stored<f32> = stored(0.0);
                let synced_ready: Stored<bool> = stored(false);
                let is_dragging: Stored<bool> = stored(false);
                let is_animating: Stored<bool> = stored(false);
                let drag_start_x: Stored<f32> = stored(0.0);
                let drag_samples: Stored<std::cell::RefCell<Vec<(Instant, f32)>>> =
                    stored(std::cell::RefCell::new(Vec::new()));
                let last_turn_seq: Stored<u64> =
                    stored(state.page_turn_event.get_untracked().0);

                // Helper to commit a ±1 page turn immediately, advancing `runway_slot` in lockstep
                // so the previously visible page stays at its exact pixel coordinate while we
                // glide smoothly to the adjacent slot.
                let perform_step = move |dir: i8| {
                    let win = pager_window.get_untracked();
                    let w = pager_w.get_untracked().max(1.0);
                    let cur_slot = runway_slot.get_untracked();
                    let target = if dir > 0 {
                        win.next1.as_ref().map(|s| s.coord)
                    } else if dir < 0 {
                        win.prev1.as_ref().map(|s| s.coord)
                    } else {
                        None
                    };

                    if let Some(coord) = target {
                        let new_slot = if dir > 0 {
                            if cur_slot + 3 < RUNWAY_LEN {
                                cur_slot + 1
                            } else {
                                // Extremely long 120+ page non-stop burst: recenter safely.
                                let reset = RUNWAY_CENTER;
                                pager_ref.scroll_to(
                                    point(px((reset - 1) as f32 * w), px(0.0)),
                                    false,
                                );
                                reset
                            }
                        } else if cur_slot > 0 {
                            cur_slot - 1
                        } else {
                            let reset = RUNWAY_CENTER;
                            pager_ref.scroll_to(
                                point(px((reset + 1) as f32 * w), px(0.0)),
                                false,
                            );
                            reset
                        };

                        synced_coord.replace(Some(coord));
                        is_animating.replace(true);
                        batch(|| {
                            runway_slot.set(new_slot);
                            commit_page_coord(state, coord);
                        });
                        pager_ref.scroll_to(point(px(new_slot as f32 * w), px(0.0)), true);
                    } else {
                        // Cancelled swipe or reached true book boundary: glide gently back.
                        is_animating.replace(true);
                        pager_ref.scroll_to(point(px(cur_slot as f32 * w), px(0.0)), true);
                    }
                };

                // Align the virtual runway on initial layout, viewport resize, or external jumps
                // (TOC, Bookmark, Search, Focus Mode exit) without interrupting active swipes
                // or in-flight slide animations.
                effect(move || {
                    let ready = layout_ready.get();
                    let w = pager_w.get().max(1.0);
                    let win = pager_window.get();
                    let prev_coord = synced_coord.with(|c| *c);
                    let prev_w = synced_w.with(|pw| *pw);
                    let became_ready = ready && !synced_ready.replace(true);
                    let coord_changed = prev_coord != Some(win.curr.coord);
                    let width_changed = (prev_w - w).abs() > 0.5;

                    if !coord_changed && !width_changed && !became_ready {
                        return;
                    }
                    synced_coord.replace(Some(win.curr.coord));
                    synced_w.replace(w);

                    if coord_changed {
                        // External jump (not initiated by `perform_step`): land cleanly on
                        // the ideal resting runway slot.
                        let rest = win.ideal_rest_slot();
                        is_animating.replace(false);
                        runway_slot.set(rest);
                        pager_ref.scroll_to(point(px(rest as f32 * w), px(0.0)), false);
                    } else if (width_changed || became_ready) && !is_dragging.with(|b| *b) {
                        let slot = runway_slot.get_untracked();
                        is_animating.replace(false);
                        pager_ref.scroll_to(point(px(slot as f32 * w), px(0.0)), false);
                    }
                });

                // Drive crisp animated turns for keyboard arrows, Space, and edge gutter clicks.
                // Rapid-fire presses advance immediately through the 5-slot runway without stalls.
                effect(move || {
                    let (seq, dir) = state.page_turn_event.get();
                    if seq == last_turn_seq.with(|s| *s) || dir == 0 {
                        return;
                    }
                    last_turn_seq.replace(seq);
                    perform_step(dir);
                });

                let show_desktop_gutters = computed(move || !is_m3_mobile());
                // Full-width stage so every page's right-edge colored note ribbons sit flush at
                // pixel 0 of the screen's rightmost edge; desktop prev/next mouse buttons float
                // unobtrusively near the bottom corners without obstructing the note ribbon rail.
                let content_stage = view()
                    .flex_1()
                    .w_full()
                    .overflow_hidden()
                    .child(
                        view()
                            .flex_1()
                            .w_full()
                            .h_full()
                            .overflow_hidden()
                            .on_layout(move |frame: &Bounds<Points>| {
                                let w = frame.size.width.0;
                                if w > 100.0 {
                                    if (pager_w.get_untracked() - w).abs() > 0.5 {
                                        pager_w.set(w);
                                    }
                                    if !layout_ready.get_untracked() {
                                        layout_ready.set(true);
                                    }
                                }
                            })
                            .child(
                                scroll()
                                    .element_ref(&pager_ref)
                                    .flex_1()
                                    .w_full()
                                    .h_full()
                                    .horizontal()
                                    .scrollbar(false)
                                    .on_scroll_drag_start(move |pt: &Point<Points>| {
                                        is_dragging.replace(true);
                                        is_animating.replace(false);
                                        drag_start_x.replace(pt.x.0);
                                        let now = Instant::now();
                                        drag_samples.with(|s| {
                                            let mut list = s.borrow_mut();
                                            list.clear();
                                            list.push((now, pt.x.0));
                                        });
                                        if state.word_card.get_untracked().is_some() {
                                            state.word_card.set(None);
                                        }
                                        if state.selection.get_untracked().is_some() {
                                            state.selection.set(None);
                                        }
                                    })
                                    .on_scroll(move |ev: &ScrollEvent| {
                                        if is_dragging.with(|b| *b) {
                                            let now = Instant::now();
                                            let x = ev.offset.x.0;
                                            drag_samples.with(|s| {
                                                let mut list = s.borrow_mut();
                                                list.push((now, x));
                                                if list.len() > 24 {
                                                    let drop_n = list.len() - 24;
                                                    list.drain(0..drop_n);
                                                }
                                            });
                                        } else if is_animating.with(|b| *b) {
                                            let w = pager_w.get_untracked().max(1.0);
                                            let expected =
                                                runway_slot.get_untracked() as f32 * w;
                                            if (ev.offset.x.0 - expected).abs() <= 0.5 {
                                                is_animating.replace(false);
                                            }
                                        }
                                    })
                                    .on_scroll_drag_end(move |pt: &Point<Points>| {
                                        is_dragging.replace(false);
                                        let w = pager_w.get_untracked().max(1.0);
                                        let start_x = drag_start_x.with(|x| *x);
                                        let drag_dx = pt.x.0 - start_x;
                                        let now = Instant::now();
                                        let velocity = drag_samples.with(|s| {
                                            compute_trailing_velocity(&s.borrow(), now, pt.x.0)
                                        });
                                        let dir = decide_swipe_direction(drag_dx, velocity, w);
                                        perform_step(dir);
                                    })
                                    .on_scroll_end(move |pt: &Point<Points>| {
                                        if is_dragging.with(|b| *b) {
                                            return;
                                        }
                                        let w = pager_w.get_untracked().max(1.0);
                                        let slot = runway_slot.get_untracked();
                                        let expected_x = slot as f32 * w;
                                        if is_animating.with(|b| *b) {
                                            if (pt.x.0 - expected_x).abs() > 4.0 {
                                                // Stale `ScrollEnd` from an interrupted earlier
                                                // animation — ignore so current slide completes.
                                                return;
                                            }
                                            is_animating.replace(false);
                                            // Quietly recenter only when completely idle and
                                            // either at book start (for genuine rubber-band) or
                                            // far from `RUNWAY_CENTER`.
                                            let win = pager_window.get_untracked();
                                            let recenter_to = if win.prev1.is_none() && slot != 0 {
                                                Some(0)
                                            } else if win.prev1.is_some()
                                                && win.prev2.is_none()
                                                && slot != 1
                                            {
                                                Some(1)
                                            } else if win.prev2.is_some()
                                                && (slot < 16 || slot > RUNWAY_LEN - 16)
                                            {
                                                Some(RUNWAY_CENTER)
                                            } else {
                                                None
                                            };
                                            if let Some(target_slot) = recenter_to {
                                                runway_slot.set(target_slot);
                                                pager_ref.scroll_to(
                                                    point(px(target_slot as f32 * w), px(0.0)),
                                                    false,
                                                );
                                            }
                                            return;
                                        }

                                        // Discrete notched mouse-wheel fallback (where drag_start /
                                        // drag_end do not fire): turn ±1 page cleanly when scrolled.
                                        let wheel_dx = pt.x.0 - expected_x;
                                        if wheel_dx.abs() >= 16.0 {
                                            perform_step(if wheel_dx > 0.0 { 1 } else { -1 });
                                        } else if wheel_dx.abs() > 1.0 {
                                            is_animating.replace(true);
                                            pager_ref.scroll_to(
                                                point(px(expected_x), px(0.0)),
                                                true,
                                            );
                                        }
                                    })
                                    .child(dynamic(move || {
                                        let win = pager_window.get();
                                        let slot = runway_slot.get();
                                        let (left_spacer, right_spacer, total_slots) =
                                            win.runway_layout(slot);
                                        let render_prev2 =
                                            slot >= 2 && win.prev1.is_some() && win.prev2.is_some();
                                        let render_prev1 = slot >= 1 && win.prev1.is_some();

                                        let mut row = view()
                                            .flex_row()
                                            .w(move || px(pager_w.get() * total_slots as f32))
                                            .h_full();
                                        if left_spacer > 0 {
                                            row = row.child(
                                                view()
                                                    .w(move || {
                                                        px(pager_w.get() * left_spacer as f32)
                                                    })
                                                    .flex_shrink(0.0)
                                                    .h_full(),
                                            );
                                        }
                                        if render_prev2
                                            && let Some(prev2_slot) = win.prev2
                                        {
                                            row = row.child(
                                                view()
                                                    .w(move || px(pager_w.get()))
                                                    .flex_shrink(0.0)
                                                    .h_full()
                                                    .overflow_hidden()
                                                    .child(render_spread_page(
                                                        state,
                                                        &prev2_slot.spread,
                                                        prev2_slot.blocks,
                                                        prev2_slot.anchored_notes,
                                                        win.cols,
                                                        win.container_max_w,
                                                        win.col_width_px,
                                                        win.col_height_px,
                                                        win.is_curl,
                                                        false,
                                                    )),
                                            );
                                        }
                                        if render_prev1
                                            && let Some(prev1_slot) = win.prev1
                                        {
                                            row = row.child(
                                                view()
                                                    .w(move || px(pager_w.get()))
                                                    .flex_shrink(0.0)
                                                    .h_full()
                                                    .overflow_hidden()
                                                    .child(render_spread_page(
                                                        state,
                                                        &prev1_slot.spread,
                                                        prev1_slot.blocks,
                                                        prev1_slot.anchored_notes,
                                                        win.cols,
                                                        win.container_max_w,
                                                        win.col_width_px,
                                                        win.col_height_px,
                                                        win.is_curl,
                                                        false,
                                                    )),
                                            );
                                        }
                                        row = row.child(
                                            view()
                                                .w(move || px(pager_w.get()))
                                                .flex_shrink(0.0)
                                                .h_full()
                                                .overflow_hidden()
                                                .child(render_spread_page(
                                                    state,
                                                    &win.curr.spread,
                                                    win.curr.blocks,
                                                    win.curr.anchored_notes,
                                                    win.cols,
                                                    win.container_max_w,
                                                    win.col_width_px,
                                                    win.col_height_px,
                                                    win.is_curl,
                                                    true,
                                                )),
                                        );
                                        if let Some(next1_slot) = win.next1 {
                                            row = row.child(
                                                view()
                                                    .w(move || px(pager_w.get()))
                                                    .flex_shrink(0.0)
                                                    .h_full()
                                                    .overflow_hidden()
                                                    .child(render_spread_page(
                                                        state,
                                                        &next1_slot.spread,
                                                        next1_slot.blocks,
                                                        next1_slot.anchored_notes,
                                                        win.cols,
                                                        win.container_max_w,
                                                        win.col_width_px,
                                                        win.col_height_px,
                                                        win.is_curl,
                                                        false,
                                                    )),
                                            );
                                        }
                                        if let Some(next2_slot) = win.next2 {
                                            row = row.child(
                                                view()
                                                    .w(move || px(pager_w.get()))
                                                    .flex_shrink(0.0)
                                                    .h_full()
                                                    .overflow_hidden()
                                                    .child(render_spread_page(
                                                        state,
                                                        &next2_slot.spread,
                                                        next2_slot.blocks,
                                                        next2_slot.anchored_notes,
                                                        win.cols,
                                                        win.container_max_w,
                                                        win.col_width_px,
                                                        win.col_height_px,
                                                        win.is_curl,
                                                        false,
                                                    )),
                                            );
                                        }
                                        if right_spacer > 0 {
                                            row = row.child(
                                                view()
                                                    .w(move || {
                                                        px(pager_w.get() * right_spacer as f32)
                                                    })
                                                    .flex_shrink(0.0)
                                                    .h_full(),
                                            );
                                        }
                                        row
                                    })),
                            ),
                    )
                    .child(when(show_desktop_gutters, move || {
                        // Edge-reveal prev-page chevron vertically centered in the left margin:
                        // invisible at rest (never overlaps bottom-left lines like headings),
                        // fades in crisply when moving the pointer to the left window edge.
                        let edge_hover = signal(false);
                        view()
                            .test_id("reader-prev-edge-btn")
                            .absolute()
                            .left(px(0.0))
                            .top(px(0.0))
                            .bottom(px(0.0))
                            .w(px(34.0))
                            .items_center()
                            .justify_center()
                            .pointer_events(PointerEvents::BoxNone)
                            .child(
                                view()
                                    .w(px(28.0))
                                    .h(px(52.0))
                                    .rounded_r(px(12.0))
                                    .items_center()
                                    .justify_center()
                                    .bg(move || state.palette().popover.opacity(0.92))
                                    .border_y(px(1.0))
                                    .border_r(px(1.0))
                                    .border_color(move || state.palette().border_subtle)
                                    .opacity(move || if edge_hover.get() { 0.92_f32 } else { 0.0_f32 })
                                    .cursor(Cursor::Pointer)
                                    .on_mouse_enter(move |_: &MouseEvent| edge_hover.set(true))
                                    .on_mouse_leave(move |_: &MouseEvent| edge_hover.set(false))
                                    .on_press(move || turn_page_prev(state))
                                    .child(icon(icons::CHEVRON_LEFT, 15.0, move || {
                                        AdaptiveColor::from(state.palette().text_muted)
                                    })),
                            )
                    }))
                    .child(when(show_desktop_gutters, move || {
                        // Edge-reveal next-page chevron: vertically centered on the right edge in
                        // 2-column mode (note ribbons live on the center spine), and tucked cleanly
                        // into the bottom-right corner in 1-column mode so it never competes with
                        // right-edge note ribbons. Invisible at rest, fades in on pointer hover.
                        let edge_hover = signal(false);
                        let is_two_col = computed(move || pagination.get().cols == 2);
                        view()
                            .test_id("reader-next-edge-btn")
                            .absolute()
                            .right(px(0.0))
                            .top(px(0.0))
                            .bottom(px(0.0))
                            .w(px(34.0))
                            .items_center()
                            .justify_center()
                            .pointer_events(PointerEvents::BoxNone)
                            .child(dynamic(move || {
                                if is_two_col.get() {
                                    view()
                                        .w(px(28.0))
                                        .h(px(52.0))
                                        .rounded_l(px(12.0))
                                        .items_center()
                                        .justify_center()
                                        .bg(move || state.palette().popover.opacity(0.92))
                                        .border_y(px(1.0))
                                        .border_l(px(1.0))
                                        .border_color(move || state.palette().border_subtle)
                                        .opacity(move || if edge_hover.get() { 0.92_f32 } else { 0.0_f32 })
                                        .cursor(Cursor::Pointer)
                                        .on_mouse_enter(move |_: &MouseEvent| edge_hover.set(true))
                                        .on_mouse_leave(move |_: &MouseEvent| {
                                            edge_hover.set(false)
                                        })
                                        .on_press(move || turn_page_next(state))
                                        .child(icon(icons::CHEVRON_RIGHT, 15.0, move || {
                                            AdaptiveColor::from(state.palette().text_muted)
                                        }))
                                        .into_element()
                                } else {
                                    view()
                                        .absolute()
                                        .right(px(4.0))
                                        .bottom(px(10.0))
                                        .w(px(28.0))
                                        .h(px(36.0))
                                        .rounded(px(10.0))
                                        .items_center()
                                        .justify_center()
                                        .bg(move || state.palette().popover.opacity(0.92))
                                        .border_1()
                                        .border_color(move || state.palette().border_subtle)
                                        .opacity(move || if edge_hover.get() { 0.92_f32 } else { 0.0_f32 })
                                        .cursor(Cursor::Pointer)
                                        .on_mouse_enter(move |_: &MouseEvent| edge_hover.set(true))
                                        .on_mouse_leave(move |_: &MouseEvent| {
                                            edge_hover.set(false)
                                        })
                                        .on_press(move || turn_page_next(state))
                                        .child(icon(icons::CHEVRON_RIGHT, 15.0, move || {
                                            AdaptiveColor::from(state.palette().text_muted)
                                        }))
                                        .into_element()
                                }
                            }))
                    }));

                view()
                    .flex_1()
                    .h_full()
                    .child(content_stage)
                    .child(reader_paged_footer(state, pagination))
                    .into_element()
            } else {
                // Vertical Scroll Mode (full-width rows so right-edge colored note ribbons sit
                // flush at `right: 0` of the screen and scroll 1:1 with every paragraph!)
                scroll()
                    .flex_1()
                    .w_full()
                    .child(dynamic(move || {
                        let _polish = state.typography_polish.get();
                        let snap = pagination.get();
                        let sel_blocks = snap.blocks.clone();
                        let owned_blocks = snap.blocks.to_vec();
                        let anchored_notes = snap.anchored_notes.clone();
                        let pad_x = if is_m3_mobile() { 14.0 } else { 20.0 };
                        let scroll_col_w =
                            (snap.metrics.container_max_w - pad_x * 2.0).max(240.0);
                        let max_ribbon_w = notes_margin::max_ribbon_width(1, is_m3_mobile());
                        let mut scroll_anchors: Vec<RenderedBlockAnchor> =
                            Vec::with_capacity(owned_blocks.len());
                        let blocks_with_refs: Vec<(ReaderBlock, ElementRef)> = owned_blocks
                            .into_iter()
                            .map(|b| {
                                let r = element_ref();
                                scroll_anchors.push(RenderedBlockAnchor {
                                    block_index: b.index,
                                    plain_text: b.plain_text.clone(),
                                    el_ref: r.clone(),
                                    inset_left: pad_x,
                                    inset_right: pad_x,
                                });
                                (b, r)
                            })
                            .collect();
                        let anchors_rc = Rc::new(scroll_anchors);
                        view()
                            .w_full()
                            .pt(px(24.0))
                            .pb(px(56.0))
                            .gap(px(14.0))
                            .selectable(true)
                            .selection_color(move || state.palette().selection_bg)
                            .on_text_selection_change(move |ev: &TextSelectionEvent| {
                                handle_text_selection_change(state, &sel_blocks, &anchors_rc, ev);
                            })
                            .children(blocks_with_refs.into_iter().map(move |(b, r)| {
                                notes_margin::render_block_row_with_edge_notes_anchored(
                                    state,
                                    b,
                                    &anchored_notes,
                                    Some(snap.metrics.container_max_w),
                                    pad_x,
                                    scroll_col_w,
                                    None,
                                    max_ribbon_w,
                                    notes_margin::RibbonDock::ScreenRight,
                                    Some(&r),
                                )
                            }))
                            .child(
                                view()
                                    .w_full()
                                    .max_w(px(snap.metrics.container_max_w))
                                    .mx(auto())
                                    .px(px(pad_x))
                                    .child(reader_chapter_nav_bar(state)),
                            )
                    }))
                    .into_element()
            }
        }))
}

/// Torto-inspired Focus Mode reading stage:
/// - Smoothly centers the active paragraph in the viewport via `ElementRef::reveal(Center)`.
/// - Supports `FocusStyle::Dim` (peripheral dimming) and `FocusStyle::Highlight` (warm band).
/// - Exposes an unobtrusive inline action ribbon (`1 高亮 · 2 笔记 · 3 拆句 · 4 图表 · 0 预览 · Tab 问AI`)
///   so both keyboard-first and mouse readers stay in deep flow.
fn reader_focus_stage(state: AppState) -> View {
    view()
        .flex_1()
        .w_full()
        .h_full()
        .overflow_hidden()
        .child(
            scroll().flex_1().w_full().child(dynamic(move || {
                let _polish = state.typography_polish.get();
                let blocks = state.chapter_blocks.get();
                let ch_idx = state.chapter_idx.get();
                let settings = state.settings.get();
                let win_w = window().width.0;
                let mobile = is_m3_mobile();
                let pad_x = if mobile { 14.0 } else { 20.0 };
                let max_col_w: f32 = if mobile {
                    win_w.max(280.0)
                } else {
                    match settings.text_width {
                        ReaderTextWidth::Narrow => (win_w * 0.72).clamp(720.0, 960.0),
                        ReaderTextWidth::Even => (win_w * 0.90).clamp(960.0, 1400.0),
                        ReaderTextWidth::Wide => (win_w - 40.0).max(960.0),
                    }
                };
                let focus_col_w = (max_col_w - pad_x * 2.0 - 34.0).max(240.0);
                let sel_blocks = blocks.clone();
                let block_refs: Arc<Vec<ElementRef>> =
                    Arc::new((0..blocks.len()).map(|_| element_ref()).collect());
                let refs_for_effect = block_refs.clone();

                // Auto-center the active focused paragraph smoothly inside the scroll viewport.
                effect(move || {
                    let active = state.focus_block_idx.get();
                    if let Some(el_ref) = refs_for_effect.get(active) {
                        el_ref.reveal(
                            RevealOptions::default().vertical(ScrollAlignment::Center),
                        );
                    }
                });

                let owned_blocks = blocks.to_vec();
                let focus_anchors: Rc<Vec<RenderedBlockAnchor>> = Rc::new(
                    owned_blocks
                        .iter()
                        .enumerate()
                        .map(|(i, b)| RenderedBlockAnchor {
                            block_index: b.index,
                            plain_text: b.plain_text.clone(),
                            el_ref: block_refs[i].clone(),
                            inset_left: 18.0,
                            inset_right: 16.0,
                        })
                        .collect(),
                );
                view()
                    .w_full()
                    .max_w(px(max_col_w))
                    .mx(auto())
                    .px(px(pad_x))
                    .pt(px(96.0))
                    .pb(px(180.0))
                    .gap(px(10.0))
                    .selectable(true)
                    .selection_color(move || state.palette().selection_bg)
                    .on_text_selection_change(move |ev: &TextSelectionEvent| {
                        handle_text_selection_change(state, &sel_blocks, &focus_anchors, ev);
                    })
                    .children(owned_blocks.into_iter().enumerate().map(|(i, b)| {
                        let el_ref = block_refs[i].clone();
                        let blk_index = b.index;
                        let is_hr = matches!(b.kind, BlockKind::HorizontalRule);
                        let is_splittable = matches!(
                            b.kind,
                            BlockKind::Paragraph { .. } | BlockKind::Blockquote { .. }
                        );
                        let is_chart_table = match &b.kind {
                            BlockKind::Table { rows } => extract_table_chart(rows).is_some(),
                            _ => false,
                        };
                        let has_ref_preview = matches!(
                            b.kind,
                            BlockKind::Image { .. }
                                | BlockKind::MathFigure { .. }
                                | BlockKind::Table { .. }
                        ) || detect_media_reference(&b.plain_text).is_some();

                        let is_active = computed(move || state.focus_block_idx.get() == i);
                        let split_key = (ch_idx, blk_index);
                        let is_split = computed(move || {
                            state.sentence_split_blocks.get().contains(&split_key)
                        });
                        let is_chart = computed(move || {
                            state.chart_table_blocks.get().contains(&split_key)
                        });

                        let block_view =
                            blocks::render_block_with_width(state, b, Some(focus_col_w));
                        if is_hr {
                            return view()
                                .element_ref(&el_ref)
                                .opacity(0.32)
                                .child(block_view)
                                .into_element();
                        }

                        view()
                            .element_ref(&el_ref)
                            .w_full()
                            .rounded(px(12.0))
                            .pl(px(18.0))
                            .pr(px(16.0))
                            .py(px(11.0))
                            .border_1()
                            .border_l(px(3.5))
                            .border_color(move || {
                                let p = state.palette();
                                if is_active.get() {
                                    match state.focus_style.get() {
                                        FocusStyle::Dim => p.accent.opacity(0.65),
                                        FocusStyle::Highlight => p.accent.opacity(0.45),
                                    }
                                } else {
                                    transparent_black()
                                }
                            })
                            .bg(move || {
                                let p = state.palette();
                                if is_active.get() {
                                    match state.focus_style.get() {
                                        FocusStyle::Dim => p.card.opacity(0.42),
                                        FocusStyle::Highlight => p.card,
                                    }
                                } else {
                                    transparent_black()
                                }
                            })
                            .opacity(move || {
                                if is_active.get() {
                                    1.0_f32
                                } else {
                                    match state.focus_style.get() {
                                        FocusStyle::Dim => 0.28_f32,
                                        FocusStyle::Highlight => 0.62_f32,
                                    }
                                }
                            })
                            .cursor(Cursor::Pointer)
                            .on_press(move || {
                                if state.focus_block_idx.get_untracked() != i {
                                    state.focus_block_idx.set(i);
                                    state.visible_block_range.set((i, i));
                                    state.save_reader_progress_debounced();
                                }
                            })
                            .gap(px(8.0))
                            .child(block_view)
                            // Compact inline action ribbon on the currently focused block
                            .child(when(is_active, move || {
                                view()
                                    .flex_row()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(px(6.0))
                                    .pt(px(4.0))
                                    .child(
                                        text(format!("§{}", blk_index + 1))
                                            .text_size(px(10.5))
                                            .font_family(crate::palette::MONO_FONT_FAMILY)
                                            .text_color(move || state.palette().text_subtle)
                                            .mr(px(2.0)),
                                    )
                                    .child(focus_action_chip(
                                        state,
                                        "1",
                                        move || state.t("highlight"),
                                        false,
                                        move || state.focus_toggle_highlight(),
                                    ))
                                    .child(focus_action_chip(
                                        state,
                                        "2",
                                        move || state.t("add_note"),
                                        false,
                                        move || state.focus_open_note(),
                                    ))
                                    .when(is_splittable, |v| {
                                        v.child(focus_action_chip(
                                            state,
                                            "3",
                                            move || {
                                                if is_split.get() {
                                                    state.t("sentence_join")
                                                } else {
                                                    state.t("sentence_split")
                                                }
                                            },
                                            move || is_split.get(),
                                            move || state.focus_toggle_sentence_split(),
                                        ))
                                    })
                                    .when(is_chart_table, |v| {
                                        v.child(focus_action_chip(
                                            state,
                                            "4",
                                            move || {
                                                if is_chart.get() {
                                                    state.t("table_view")
                                                } else {
                                                    state.t("chart_view")
                                                }
                                            },
                                            move || is_chart.get(),
                                            move || state.focus_toggle_table_chart(),
                                        ))
                                    })
                                    .when(has_ref_preview, |v| {
                                        v.child(focus_action_chip(
                                            state,
                                            "0",
                                            move || state.t("preview_reference"),
                                            false,
                                            move || state.focus_preview_reference(),
                                        ))
                                    })
                                    .child(focus_action_chip(
                                        state,
                                        "Tab",
                                        move || state.t("ask_ai"),
                                        false,
                                        move || state.focus_ask_ai(),
                                    ))
                            }))
                            .into_element()
                    }))
                    .child(reader_chapter_nav_bar(state))
            })),
        )
        .child(reader_focus_footer(state))
}

fn focus_action_chip(
    state: AppState,
    keycap: &'static str,
    label: impl IntoReactive<SharedString> + 'static,
    active: impl IntoReactive<bool> + 'static,
    on_click: impl Fn() + 'static,
) -> View {
    let active_sig = active.into_reactive();
    let active_for_bg = active_sig.clone();
    let active_for_border = active_sig.clone();
    let active_for_text = active_sig;

    view()
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .px(px(8.0))
        .py(px(3.5))
        .rounded(px(7.0))
        .bg(move || {
            let p = state.palette();
            if active_for_bg.get() {
                p.accent_soft
            } else {
                p.field.opacity(0.85)
            }
        })
        .border_1()
        .border_color(move || {
            let p = state.palette();
            if active_for_border.get() {
                p.accent.opacity(0.4)
            } else {
                p.border_subtle
            }
        })
        .hover(|s| s.opacity(0.84))
        .cursor(Cursor::Pointer)
        .on_press(on_click)
        .child(
            view()
                .px(px(4.5))
                .py(px(1.0))
                .rounded(px(4.0))
                .bg(move || state.palette().canvas)
                .child(
                    text(keycap)
                        .text_size(px(10.0))
                        .font_family(crate::palette::MONO_FONT_FAMILY)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || state.palette().accent),
                ),
        )
        .child(
            text(label)
                .text_size(px(11.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    let p = state.palette();
                    if active_for_text.get() {
                        p.accent
                    } else {
                        p.text_muted
                    }
                }),
        )
}

fn reader_focus_footer(state: AppState) -> View {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .px(px(22.0))
        .py(px(7.0))
        .border_t_1()
        .border_color(move || state.palette().border_subtle)
        .bg(move || state.palette().sidebar)
        .gap(px(12.0))
        .child(
            text(move || {
                let total = state.chapter_blocks.get().len().max(1);
                let cur = (state.focus_block_idx.get() + 1).min(total);
                if state.is_english() {
                    format!("Focus · §{cur} / {total}")
                } else {
                    format!("专注模式 · 第 {cur} / {total} 段")
                }
            })
            .text_size(px(11.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(move || state.palette().accent),
        )
        .child(
            text(move || {
                if state.is_english() {
                    "↑↓ Move · 1 Highlight · 2 Note · 3 Split · 4 Chart · 0 Ref · Tab AI · F Exit"
                } else {
                    "↑↓ 切段 · 1 高亮 · 2 笔记 · 3 拆句 · 4 图表 · 0 预览 · Tab 问AI · F 退出"
                }
            })
            .flex_1()
            .min_w(px(0.0))
            .text_center()
            .text_size(px(11.0))
            .text_color(move || state.palette().text_subtle)
            .truncate(),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    view()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(6.0))
                        .bg(move || state.palette().field)
                        .border_1()
                        .border_color(move || state.palette().border_subtle)
                        .hover(|s| s.opacity(0.84))
                        .cursor(Cursor::Pointer)
                        .on_press(move || {
                            let next = match state.focus_style.get_untracked() {
                                FocusStyle::Dim => FocusStyle::Highlight,
                                FocusStyle::Highlight => FocusStyle::Dim,
                            };
                            state.focus_style.set(next);
                        })
                        .child(
                            text(move || match state.focus_style.get() {
                                FocusStyle::Dim => state.t("focus_style_dim"),
                                FocusStyle::Highlight => state.t("focus_style_highlight"),
                            })
                            .text_size(px(11.0))
                            .text_color(move || state.palette().text_muted),
                        ),
                )
                .child(
                    view()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(6.0))
                        .bg(move || state.palette().accent_soft)
                        .hover(|s| s.opacity(0.84))
                        .cursor(Cursor::Pointer)
                        .on_press(move || state.toggle_focus_mode())
                        .child(
                            text(move || state.t("focus_exit"))
                                .text_size(px(11.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || state.palette().accent),
                        ),
                ),
        )
}

/// Quiet, non-interactive bottom reading status strip (no clickable Prev/Next page buttons).
fn reader_paged_footer(state: AppState, pagination: Memo<PaginationSnapshot>) -> View {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .px(move || px(if is_m3_mobile() { 18.0 } else { 28.0 }))
        .py(px(7.0))
        .border_t_1()
        .border_color(move || {
            let p = state.palette();
            if is_m3_mobile() {
                p.m3.outline_variant.opacity(0.35)
            } else {
                p.border_subtle
            }
        })
        .bg(move || state.palette().surface_bg(is_m3_mobile()))
        .child(
            text(move || {
                let ch_idx = state.chapter_idx.get();
                let total_ch = state
                    .reader_book
                    .get()
                    .map(|b| b.chapter_count())
                    .unwrap_or(1)
                    .max(1);
                let pct = (((ch_idx + 1) * 100) / total_ch).min(100);
                format!("Ch {}/{total_ch} · {pct}%", ch_idx + 1)
            })
            .text_size(px(11.5))
            .text_color(move || state.palette().text_subtle),
        )
        .child(
            text(move || {
                let snap = pagination.get();
                let page_count = snap.pages.len().max(1);
                let cur_page = state.page_idx.get().min(page_count - 1);
                format!("{} / {page_count}", cur_page + 1)
            })
            .text_size(px(12.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(move || state.palette().text_muted),
        )
        .child(
            text(move || {
                let snap = pagination.get();
                let page_count = snap.pages.len().max(1);
                let cur_page = state.page_idx.get().min(page_count - 1);
                let left_in_ch = page_count.saturating_sub(cur_page + 1);
                if state.is_english() {
                    format!("{left_in_ch} pages left in chapter")
                } else {
                    format!("本章还剩 {left_in_ch} 页")
                }
            })
            .text_size(px(11.5))
            .text_color(move || state.palette().text_subtle),
        )
}

fn reader_chapter_nav_bar(state: AppState) -> View {
    let ch = state.chapter_idx.get_untracked();
    let total = state
        .reader_book
        .get_untracked()
        .map(|b| b.chapter_count())
        .unwrap_or(1)
        .max(1);
    view()
        .mt(px(28.0))
        .pt(px(18.0))
        .border_t_1()
        .border_color(move || state.palette().border_subtle)
        .flex_row()
        .items_center()
        .justify_between()
        .child(secondary_btn(
            state,
            move || format!("← {}", state.t("prev_chapter")),
            move || {
                state.prev_non_blank_chapter();
            },
        ))
        .child(
            text(format!("{} / {total}", ch + 1))
                .text_size(px(12.5))
                .text_color(move || state.palette().text_subtle),
        )
        .child(secondary_btn(
            state,
            move || format!("{} →", state.t("next_chapter")),
            move || {
                state.next_non_blank_chapter();
            },
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_para(index: usize, text: &str) -> ReaderBlock {
        use crate::services::html_blocks::InlineStyle;
        ReaderBlock {
            index,
            kind: BlockKind::Paragraph {
                inlines: vec![InlineNode::Text {
                    text: text.into(),
                    style: InlineStyle::default(),
                    byte_offset: 0,
                }],
            },
            plain_text: text.into(),
            anchors: Vec::new(),
            centered: false,
            continuation: false,
        }
    }

    #[test]
    fn page_fills_full_height_instead_of_chopping_to_single_short_paragraph() {
        // 6 realistic Sutskever's List paragraphs (~650 chars each, ~6 lines each on 744px width).
        let para = "ResNet transformed deep from an aspiration into a practical, efficient reality. \
            ResNet-152 is eight times deeper than the 19-layer VGGNet, yet it requires fewer \
            computational operations and model parameters. Suddenly, depth was no longer symbolic. \
            The experimental strategies presented in the original ResNet paper reflect the belief \
            that progress in AI emerges from refining ideas and uncovering what genuinely works. \
            The subsequent ResNet v2 paper also embodies this ethos by delivering meaningful gains \
            through refinement rather than an entirely new architecture.";
        let blocks: Vec<ReaderBlock> = (0..6).map(|i| sample_para(i, para)).collect();
        let metrics = compute_layout_metrics(ReaderTextWidth::Even, 1440.0, 900.0, 1);
        let spreads = paginate_spreads(
            &blocks,
            metrics.col_width_px,
            metrics.col_height_px,
            13.5,
            1.65,
            1,
            true,
            10.0,
            false,
        );
        // On a 900px screen, Page 1 should comfortably fit >= 4 paragraphs (~75%+ of the page),
        // NOT stop after 1 paragraph leaving the bottom half blank!
        assert!(
            spreads[0].left.len() >= 4,
            "expected >= 4 paragraphs on Page 1 to fill full column height, got {} (total spreads={})",
            spreads[0].left.len(),
            spreads.len()
        );
        assert!(
            spreads.len() <= 2,
            "6 medium paragraphs should fit in <= 2 pages, got {}",
            spreads.len()
        );
    }

    #[test]
    fn two_column_mode_flows_single_long_paragraph_across_both_columns() {
        // One very long paragraph (~4,500 chars) should split cleanly into BOTH left and right columns!
        let sentence = "In his influential 2019 essay, Richard Sutton argues that general methods leveraging computation are ultimately the most effective by a large margin. ";
        let long_text = sentence.repeat(32);
        let blocks = vec![sample_para(0, &long_text)];
        let metrics = compute_layout_metrics(ReaderTextWidth::Even, 1440.0, 820.0, 2);
        let spreads = paginate_spreads(
            &blocks,
            metrics.col_width_px,
            metrics.col_height_px,
            14.0,
            1.65,
            2,
            false,
            10.0,
            true,
        );
        assert!(
            !spreads[0].left.is_empty() && !spreads[0].right.is_empty(),
            "2-column spread must populate BOTH left and right columns when a long paragraph overflows left: left={}, right={}",
            spreads[0].left.len(),
            spreads[0].right.len()
        );
        assert!(
            spreads[0].right[0].continuation,
            "continued half in right column must suppress duplicate first-line indent"
        );
    }

    #[test]
    fn swipe_decision_eliminates_stickiness_and_respects_cancel_flick() {
        // Gentle 45px drag (even pausing to v = 0 at release) must turn cleanly (no 50% stickiness!)
        assert_eq!(decide_swipe_direction(48.0, 0.0, 1000.0), 1);
        assert_eq!(decide_swipe_direction(-48.0, 0.0, 1000.0), -1);

        // Quick tiny flick (16px at 260 px/s) turns immediately
        assert_eq!(decide_swipe_direction(16.0, 260.0, 1000.0), 1);
        assert_eq!(decide_swipe_direction(-16.0, -260.0, 1000.0), -1);

        // Tiny accidental twitch settles back cleanly
        assert_eq!(decide_swipe_direction(6.0, 10.0, 1000.0), 0);

        // Peeking forward (+80px) then briskly pulling back (-320 px/s) cancels the turn
        assert_eq!(decide_swipe_direction(80.0, -320.0, 1000.0), 0);
    }

    #[test]
    fn runway_layout_keeps_book_boundaries_invariant_and_unblocked() {
        let mk = |p: usize| RenderedPageSlot {
            coord: PageCoord { chapter: 0, page: p },
            spread: PageSpread {
                left: Vec::new(),
                right: Vec::new(),
                first_block_idx: 0,
                last_block_idx: 0,
            },
            blocks: Arc::from([]),
            anchored_notes: Arc::from([]),
        };

        // Middle of book: generous right runway so rapid consecutive swipes never hit an edge wall
        let mid = PagerWindow {
            prev2: Some(mk(3)),
            prev1: Some(mk(4)),
            curr: mk(5),
            next1: Some(mk(6)),
            next2: Some(mk(7)),
            cols: 1,
            container_max_w: 760.0,
            col_width_px: 720.0,
            col_height_px: 640.0,
            is_curl: false,
            typography_polish: true,
        };
        let (l_sp, r_sp, total) = mid.runway_layout(RUNWAY_CENTER);
        assert_eq!(l_sp, RUNWAY_CENTER - 2);
        assert!(r_sp >= 8);
        assert_eq!(total, RUNWAY_CENTER + 2 + 1 + r_sp);

        // Last 3 pages of book keep an invariant right edge (`total == slot + next_count + 1`)
        let end_minus_1 = PagerWindow {
            prev2: Some(mk(7)),
            prev1: Some(mk(8)),
            curr: mk(9),
            next1: Some(mk(10)),
            next2: None,
            cols: 1,
            container_max_w: 760.0,
            col_width_px: 720.0,
            col_height_px: 640.0,
            is_curl: false,
            typography_polish: true,
        };
        let end_last = PagerWindow {
            prev2: Some(mk(8)),
            prev1: Some(mk(9)),
            curr: mk(10),
            next1: None,
            next2: None,
            cols: 1,
            container_max_w: 760.0,
            col_width_px: 720.0,
            col_height_px: 640.0,
            is_curl: false,
            typography_polish: true,
        };
        assert_eq!(end_minus_1.runway_layout(128).2, 130);
        assert_eq!(end_last.runway_layout(129).2, 130);
    }

    #[test]
    fn single_column_uses_generous_width_without_excessive_side_margins() {
        let desktop = compute_layout_metrics_for(ReaderTextWidth::Even, 1440.0, 900.0, 1, false);
        assert!(
            desktop.col_width_px >= 1180.0,
            "desktop single-column Even width should fill >=80% of 1440px viewport, got {:.1}",
            desktop.col_width_px
        );
        let mobile = compute_layout_metrics_for(ReaderTextWidth::Even, 412.0, 915.0, 1, true);
        assert!(
            mobile.col_width_px >= 380.0,
            "mobile single-column Even width should use full 412px phone width minus crisp 14px padding, got {:.1}",
            mobile.col_width_px
        );
    }

    #[test]
    fn resolve_selection_matches_plain_text_through_typography_artifacts() {
        let blocks = vec![
            sample_para(0, "使用Rust实现reliable implementation，他说：“非常好。”"),
        ];
        let displayed = "使用\u{2009}Rust\u{2009}实现reliable imple\u{2010}\u{2028}mentation，他说：“非常好。”";
        let sel = resolve_selection_in_blocks(&blocks, displayed, None)
            .expect("selection with synthetic typography chars must still resolve exact byte range");
        assert_eq!(sel.start_char, 0);
        assert_eq!(sel.end_char, blocks[0].plain_text.len());
        assert_eq!(sel.text, blocks[0].plain_text);
    }

    #[test]
    fn resolve_selection_disambiguates_repeated_word_using_utf16_start_hint() {
        let blocks = vec![
            sample_para(0, "First week summary in paragraph one."),
            sample_para(1, "The rate of high-risk changes (a handful per week)."),
        ];
        // The second "week" starts after block 0 (36 + 1) + 45 = 82 UTF-16 code units.
        let sel = resolve_selection_in_blocks_with_hint(&blocks, "week", None, Some(82))
            .expect("second occurrence resolved");
        assert_eq!(sel.block_index, 1);
        assert_eq!(&blocks[1].plain_text[sel.start_char..sel.end_char], "week");
    }

    #[test]
    fn tall_code_block_splits_cleanly_across_pages_without_losing_lines() {
        let yaml_lines: Vec<String> = (1..=48)
            .map(|i| {
                format!(
                    "    - signal_{i:02}: calibration_curve.capacity_agent.predict_pre_empt_{i:02} updated"
                )
            })
            .collect();
        let full_yaml = yaml_lines.join("\n");
        let blocks = vec![
            sample_para(0, "Intro paragraph before the tall YAML listing."),
            ReaderBlock {
                index: 1,
                kind: BlockKind::CodeBlock {
                    code: full_yaml.clone(),
                    language: Some("yaml".into()),
                    full_code: None,
                    part: None,
                },
                plain_text: full_yaml.clone(),
                anchors: vec!["listing-1".into()],
                centered: false,
                continuation: false,
            },
            sample_para(2, "Closing paragraph after the YAML listing."),
        ];

        let col_h = 620.0;
        let spreads = paginate_spreads(&blocks, 780.0, col_h, 18.0, 1.65, 1, false, 11.0, false);
        assert!(
            spreads.len() >= 2,
            "48-line code block must paginate across multiple pages, got {} spreads",
            spreads.len()
        );

        let mut chunks: Vec<(String, Option<Arc<str>>, Option<(usize, usize)>)> = Vec::new();
        for sp in &spreads {
            for b in sp.left.iter().chain(sp.right.iter()) {
                if let BlockKind::CodeBlock {
                    code,
                    full_code,
                    part,
                    ..
                } = &b.kind
                {
                    let est = estimate_non_para_height(b, 780.0, col_h, 18.0, 1.65, false, 11.0);
                    assert!(
                        est <= col_h + 0.5,
                        "each paginated code chunk must fit inside col_height_px ({col_h}), got {est:.1}"
                    );
                    chunks.push((code.clone(), full_code.clone(), *part));
                }
            }
        }
        assert!(chunks.len() >= 2, "expected >= 2 code chunks");
        let total = chunks.len();
        let rejoined = chunks
            .iter()
            .map(|(c, _, _)| c.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(rejoined, full_yaml, "zero lines may be lost or duplicated");
        for (i, (_, full, part)) in chunks.iter().enumerate() {
            assert_eq!(*part, Some((i + 1, total)));
            assert_eq!(full.as_deref(), Some(full_yaml.as_str()));
        }

        // Also verify 2-column spread pagination preserves every single line without clipping.
        let spreads_2col =
            paginate_spreads(&blocks, 520.0, col_h, 18.0, 1.65, 2, false, 11.0, false);
        let rejoined_2col: Vec<String> = spreads_2col
            .iter()
            .flat_map(|sp| sp.left.iter().chain(sp.right.iter()))
            .filter_map(|b| match &b.kind {
                BlockKind::CodeBlock { code, .. } => Some(code.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(rejoined_2col.join("\n"), full_yaml);
    }

    #[test]
    fn estimate_selection_bounds_pinpoints_word_line_inside_tall_paragraph() {
        let para = "The promise of agentic systems often sounds universal: faster recovery, \
            smarter decisions, reduced toil, and autonomous execution. What is less often said \
            is that these outcomes are not evenly distributed. The same agentic capability can \
            produce radically different results depending on the maturity of the system it is \
            introduced into.";
        // Matches an 8-line phone paragraph starting at y = 100dp, height = 224dp (~28dp/line).
        let block_box = Bounds {
            origin: point(px(14.0), px(100.0)),
            size: size(px(362.0), px(224.0)),
        };
        let b = estimate_selection_bounds_in_block(block_box, para, "autonomous", 18.0, 1.55);
        // "autonomous" sits on line 3 (0-indexed line 2 -> y ≈ 156..184), NOT bottom of block or screen!
        assert!(
            b.origin.y.0 >= 145.0 && b.origin.y.0 <= 190.0,
            "expected 'autonomous' near line 3 (y≈156), got {b:?}"
        );
        assert!(
            b.size.height.0 >= 20.0 && b.size.height.0 <= 38.0,
            "single-line selection should have ~1 line height, got {b:?}"
        );
        assert!(
            b.origin.x.0 >= 14.0 && b.right().0 <= 376.0,
            "estimated horizontal bounds must stay inside block width: {b:?}"
        );

        // Word on the very last short line ("into.") must anchor near the bottom of the paragraph.
        let last = estimate_selection_bounds_in_block(block_box, para, "into.", 18.0, 1.55);
        assert!(
            last.origin.y.0 >= 270.0 && last.bottom().0 <= 325.0,
            "expected 'into.' on the last line near y≈296, got {last:?}"
        );
    }

    #[test]
    fn tall_table_does_not_underestimate_height_or_clip_following_heading_and_paragraph() {
        use crate::services::html_blocks::{TableCellData, TableRowData};

        let make_row = |is_header: bool, label: &str| TableRowData {
            cells: (0..11)
                .map(|ci| TableCellData {
                    is_header,
                    inlines: vec![InlineNode::Text {
                        text: if ci == 0 {
                            label.to_string()
                        } else {
                            format!("{}.{:02}", ci, ci * 7 % 100)
                        },
                        style: Default::default(),
                        byte_offset: 0,
                    }],
                })
                .collect(),
        };

        let mut rows = vec![make_row(true, "Target")];
        for name in [
            "mu", "alpha", "HOMO", "LUMO", "gap", "R2", "ZPVE", "U0", "U", "H", "G", "Cv",
            "Omega", "Average",
        ] {
            rows.push(make_row(false, name));
        }

        let table_block = ReaderBlock {
            index: 0,
            kind: BlockKind::Table { rows },
            plain_text: "Target BAML BOB".into(),
            anchors: Vec::new(),
            centered: false,
            continuation: false,
        };
        let heading_block = ReaderBlock {
            index: 1,
            kind: BlockKind::Heading {
                level: 3,
                inlines: vec![InlineNode::Text {
                    text: "7.3.4 Towers architecture".into(),
                    style: Default::default(),
                    byte_offset: 0,
                }],
            },
            plain_text: "7.3.4 Towers architecture".into(),
            anchors: Vec::new(),
            centered: false,
            continuation: false,
        };
        let para_block = sample_para(
            2,
            "Scaling graph networks encounters a fundamental bottleneck. When layers grow \
             deeper and wider, memory bandwidth becomes the dominant constraint across nodes.",
        );

        let col_w = 540.0;
        let col_h = 760.0;
        let est_table = estimate_non_para_height(&table_block, col_w, col_h, 18.0, 1.65, false, 11.0);
        // Must accurately reflect 15 rows (~690px) rather than falsely clamping to 0.78 * col_h (592px)!
        assert!(
            est_table >= 650.0 && est_table <= col_h,
            "15x11 table height must not be falsely clamped down: got {est_table:.1}"
        );

        let spreads = paginate_spreads(
            &[table_block, heading_block, para_block],
            col_w,
            col_h,
            18.0,
            1.65,
            2,
            false,
            11.0,
            false,
        );
        // Heading `7.3.4 Towers architecture` + its paragraph must move cleanly into the RIGHT
        // column (never squeezed below the 15-row table where the first line gets clipped in half!).
        assert_eq!(spreads.len(), 1);
        assert_eq!(
            spreads[0].left.len(),
            1,
            "15-row table must occupy left column alone without squeezing clipped heading/text underneath: {:?}",
            spreads[0].left.iter().map(|b| &b.plain_text).collect::<Vec<_>>()
        );
        assert_eq!(spreads[0].right.len(), 2);
        assert_eq!(spreads[0].right[0].plain_text, "7.3.4 Towers architecture");
    }
}
