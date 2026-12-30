//! Editorial right-edge colored short-dash note system (Proposal A · Normalized Sum = 1.0):
//! - Zero-gap (`0px`) multi-color horizontal segments anchored flush to the rightmost screen edge.
//! - On any line with 2+ notes, segment widths normalize proportionally by note character length
//!   so all segments on that line sum to exactly `1.0 × max_ribbon_w` (never encroaching on prose).
//! - Hovering any segment illuminates its exact anchored passage in the book and floats a
//!   feather-light 2-line summary whisper preview to the left of the ribbon; moving off clears both.
//! - Clicking any segment opens a contextual note card with creation/edit timestamps, 5 editorial
//!   ink color swatches, sibling switcher, inline multi-line editor with live length meter, and
//!   2-step delete confirmation.

use std::collections::{BTreeMap, HashMap};

use chrono::{Local, TimeZone};
use nsh_core::LineHeight;
use nsh_core::element::input;
use nsh_core::prelude::*;
use readwise_core::books::AnchoredNote;

use crate::icons::{self, icon};
use crate::palette::{
    DEFAULT_READER_FONT_SIZE, NOTE_INK_COLORS, canonical_note_ink_key, is_m3_mobile,
    note_ink_color, note_ink_label, note_ink_tint,
};
use crate::services::html_blocks::{BlockKind, InlineNode, ReaderBlock};
use crate::state::{AppState, NoteComposerState};
use crate::ui::components::{ghost_btn, primary_btn};
use crate::ui::reader::{WrappedLine, measure_inline_lines_with_wrap_ratio};

/// Horizontal gutter reserved on each side of the center vertical spine in 2-column mode
/// (`46px` max rest ribbon -> `54px` hover-expanded ribbon + `8px` clean breathing room for the
/// sightline bookmark cue so prose is never touched even when a multi-note ribbon blooms on hover).
pub const TWO_COL_SPINE_GUTTER: f32 = 62.0;

/// Where a block's colored short-dash note ribbons dock and which side popovers open toward.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RibbonDock {
    /// 1-column paged & scroll modes: flush against the screen's rightmost edge (`right: 0`).
    ScreenRight,
    /// 2-column left column: flush against the left face of the center vertical spine (`right: 0`).
    SpineLeft,
    /// 2-column right column: flush against the right face of the center vertical spine (`left: 0`).
    SpineRight,
}

impl RibbonDock {
    fn is_left_anchored(self) -> bool {
        matches!(self, Self::SpineRight)
    }

    fn popover_placement(self) -> Placement {
        match self {
            Self::SpineLeft => Placement::Right,
            Self::ScreenRight | Self::SpineRight => Placement::Left,
        }
    }
}

/// Maximum total width of a single line's right-edge note ribbon (`= 1.0` normalized length).
pub fn max_ribbon_width(cols: usize, compact_mobile: bool) -> f32 {
    if compact_mobile {
        38.0
    } else if cols == 2 {
        46.0
    } else {
        64.0
    }
}

/// Compute segment widths for notes sharing a single visual line at rest.
///
/// - **Single note (`len == 1`)**: smoothly maps note character length into `[min_single, max_w]`
///   using a logarithmic curve so brief jottings look short and deep reflections reach `1.0`.
/// - **Multiple notes on the same line (`len >= 2`)**: scales total ribbon length smoothly within
///   `[0.65, 1.0] × max_w` by combined note depth (so two tiny 4-char notes stay slightly shorter
///   than one 140-char deep reflection, while rich multi-note lines reach full `1.0 × max_w`),
///   proportionally distributing that budget across segments with zero gap and strict `<= 1.0` cap.
pub fn compute_normalized_dash_widths(char_counts: &[usize], max_ribbon_w: f32) -> Vec<f32> {
    let n = char_counts.len();
    if n == 0 {
        return Vec::new();
    }
    let max_w = max_ribbon_w.max(24.0);
    if n == 1 {
        let len = char_counts[0].max(1) as f32;
        let t = ((1.0 + len).ln() / (1.0 + 140.0_f32).ln()).clamp(0.0, 1.0);
        let min_single = (max_w * 0.26).clamp(12.0, 18.0);
        return vec![min_single + t * (max_w - min_single)];
    }

    let total_chars: usize = char_counts.iter().sum();
    let depth_t = ((1.0 + total_chars as f32).ln() / (1.0 + 90.0_f32).ln()).clamp(0.0, 1.0);
    let budget_ratio = 0.65 + 0.35 * depth_t;
    let floor_total = (n as f32 * 10.5).min(max_w);
    let target_total = (max_w * budget_ratio).clamp(floor_total, max_w);

    let min_seg = (target_total / n as f32).min(9.5);
    let budget = (target_total - min_seg * n as f32).max(0.0);
    let weights: Vec<f32> = char_counts
        .iter()
        .map(|&c| (1.0 + c.max(1) as f32).ln())
        .collect();
    let total_w: f32 = weights.iter().sum::<f32>().max(1e-4);

    weights
        .into_iter()
        .map(|w| min_seg + budget * (w / total_w))
        .collect()
}

/// Compute accordion-magnified segment widths when the user hovers or focuses `focused_idx` inside
/// a multi-note ribbon (`len >= 2`). Expands the ribbon modestly outward (staying strictly clear
/// of prose inside `TWO_COL_SPINE_GUTTER`) and magnifies the focused segment so 3–4 note ribbons
/// remain effortless to aim and click without mis-tapping neighbors.
pub fn compute_hover_expanded_dash_widths(
    char_counts: &[usize],
    max_ribbon_w: f32,
    focused_idx: usize,
) -> Vec<f32> {
    let n = char_counts.len();
    if n <= 1 {
        return compute_normalized_dash_widths(char_counts, max_ribbon_w);
    }
    let max_w = max_ribbon_w.max(24.0);
    // Keep 2-col expanded width <= 54px (safely clear of 62px spine gutter & sightline cue).
    let expanded_total = if max_w <= 48.0 {
        (max_w + 8.0).min(54.0)
    } else {
        (max_w * 1.24).min(max_w + 18.0)
    };
    let min_seg = (expanded_total / n as f32).min(10.0);
    let budget = (expanded_total - min_seg * n as f32).max(0.0);
    let weights: Vec<f32> = char_counts
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            let base = (1.0 + c.max(1) as f32).ln().max(0.8);
            if i == focused_idx { base * 2.25 } else { base * 0.85 }
        })
        .collect();
    let total_w: f32 = weights.iter().sum::<f32>().max(1e-4);
    weights
        .into_iter()
        .map(|w| min_seg + budget * (w / total_w))
        .collect()
}

/// Export a book's anchored margin notes as clean, Obsidian/Notion-ready Markdown grouped by
/// chapter, including ink color label, timestamp, original passage blockquote, and note body.
pub fn format_notes_as_markdown(
    book_title: &str,
    chapter_titles: &HashMap<usize, String>,
    notes: &[AnchoredNote],
    color_filter: Option<&str>,
    english: bool,
) -> String {
    let filtered: Vec<&AnchoredNote> = notes
        .iter()
        .filter(|n| {
            color_filter
                .is_none_or(|f| canonical_note_ink_key(&n.color) == canonical_note_ink_key(f))
        })
        .collect();

    let mut out = String::new();
    let title = if book_title.trim().is_empty() {
        if english { "Reading Notes" } else { "读书笔记" }
    } else {
        book_title.trim()
    };
    let export_ts = Local::now().format("%Y-%m-%d %H:%M").to_string();
    if english {
        out.push_str(&format!("# {title} — Reading Notes\n\n"));
        if let Some(cf) = color_filter {
            out.push_str(&format!(
                "> {} note(s) · Filter: {} · Exported {export_ts}\n\n",
                filtered.len(),
                note_ink_label(cf, true)
            ));
        } else {
            out.push_str(&format!(
                "> {} note(s) · Exported {export_ts}\n\n",
                filtered.len()
            ));
        }
    } else {
        out.push_str(&format!("# {title} — 读书笔记\n\n"));
        if let Some(cf) = color_filter {
            out.push_str(&format!(
                "> 共 {} 条笔记 · 筛选：{} · 导出于 {export_ts}\n\n",
                filtered.len(),
                note_ink_label(cf, false)
            ));
        } else {
            out.push_str(&format!(
                "> 共 {} 条笔记 · 导出于 {export_ts}\n\n",
                filtered.len()
            ));
        }
    }

    let mut by_chapter: BTreeMap<usize, Vec<&AnchoredNote>> = BTreeMap::new();
    for note in filtered {
        by_chapter.entry(note.chapter).or_default().push(note);
    }

    for (ch, mut ch_notes) in by_chapter {
        ch_notes.sort_by_key(|n| (n.start_block, n.start_char, n.created_at));
        let heading = match chapter_titles.get(&ch) {
            Some(ct) if !ct.trim().is_empty() => {
                if english {
                    format!("## Chapter {} · {}", ch + 1, ct.trim())
                } else {
                    format!("## 第 {} 章 · {}", ch + 1, ct.trim())
                }
            }
            _ => {
                if english {
                    format!("## Chapter {}", ch + 1)
                } else {
                    format!("## 第 {} 章", ch + 1)
                }
            }
        };
        out.push_str(&heading);
        out.push_str("\n\n");

        for note in ch_notes {
            let color_lbl = note_ink_label(&note.color, english);
            let ts = format_note_timestamp(note.created_at);
            out.push_str(&format!("### [{color_lbl}] {ts}\n"));
            let quote = note.quote.trim();
            if !quote.is_empty() {
                for qline in quote.lines() {
                    out.push_str(&format!("> {qline}\n"));
                }
                out.push('\n');
            }
            out.push_str(note.note.trim());
            out.push_str("\n\n");
        }
    }
    out
}

/// Format an epoch-millisecond timestamp cleanly in local time (`YYYY-MM-DD HH:MM`).
pub fn format_note_timestamp(epoch_ms: i64) -> String {
    Local
        .timestamp_millis_opt(epoch_ms)
        .single()
        .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "—".to_string())
}

/// Compact timestamp for the 2-line hover whisper (`MM-DD HH:MM`).
pub fn format_note_timestamp_short(epoch_ms: i64) -> String {
    Local
        .timestamp_millis_opt(epoch_ms)
        .single()
        .map(|dt| dt.format("%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

#[derive(Clone, Debug)]
pub struct LineNoteGroup {
    pub line_idx: usize,
    pub y_ratio: f32,
    pub est_block_h: f32,
    pub notes: Vec<AnchoredNote>,
}

/// Group all `AnchoredNote`s visible inside a rendered `ReaderBlock` (including blocks split
/// across page breaks) onto their exact wrapped visual lines, ordered left-to-right per line.
#[allow(clippy::too_many_arguments)]
pub fn group_block_notes_by_line(
    block: &ReaderBlock,
    chapter_notes: &[AnchoredNote],
    col_width_px: f32,
    font_size: f32,
    line_spacing: f32,
    gloss_enabled: bool,
    gloss_font_size: f32,
    indent_paragraphs: bool,
) -> Vec<LineNoteGroup> {
    if chapter_notes.is_empty() {
        return Vec::new();
    }

    let (inlines, eff_w, fz, use_indent) = match &block.kind {
        BlockKind::Paragraph { inlines } => (
            inlines.as_slice(),
            col_width_px,
            font_size,
            indent_paragraphs && !block.centered && !block.continuation,
        ),
        BlockKind::Blockquote { inlines } => (
            inlines.as_slice(),
            (col_width_px - 33.0).max(120.0),
            font_size * 0.96,
            false,
        ),
        BlockKind::Heading { level, inlines } => {
            let scale = match level {
                1 => 1.65,
                2 => 1.38,
                3 => 1.2,
                _ => 1.08,
            };
            (inlines.as_slice(), col_width_px, font_size * scale, false)
        }
        _ => {
            // Non-prose blocks fallback: place overlapping notes on line 0 center.
            let mut matching: Vec<AnchoredNote> = chapter_notes
                .iter()
                .filter(|n| n.start_block <= block.index && n.end_block >= block.index)
                .cloned()
                .collect();
            if matching.is_empty() {
                return Vec::new();
            }
            matching.sort_by_key(|n| (n.start_char, n.created_at));
            return vec![LineNoteGroup {
                line_idx: 0,
                y_ratio: 0.5,
                est_block_h: (font_size * line_spacing).max(24.0),
                notes: matching,
            }];
        }
    };

    // Locate the FIRST inline occurrence of every note anchored inside this rendered block chunk.
    // Because `split_block_at` preserves `note_anchors` per chunk, split paragraphs automatically
    // display each note ONLY on the page containing its anchored text.
    let mut first_pos: HashMap<&str, (usize, usize)> = HashMap::new();
    for (idx, node) in inlines.iter().enumerate() {
        let anchors = match node {
            InlineNode::Text { style, .. } | InlineNode::Ruby { style, .. } => {
                style.note_anchors.as_slice()
            }
            _ => &[],
        };
        for (nid, _) in anchors {
            first_pos.entry(nid.as_str()).or_insert((idx, 0));
        }
    }

    if first_pos.is_empty() {
        return Vec::new();
    }

    let wrapped: Vec<WrappedLine> = measure_inline_lines_with_wrap_ratio(
        inlines,
        eff_w,
        fz,
        line_spacing,
        gloss_enabled,
        gloss_font_size,
        use_indent,
        0.99,
    );
    let total_h = wrapped.last().map(|l| l.cum_h).unwrap_or(1.0).max(1.0);

    let find_line = |target_inline: usize, target_byte: usize| -> (usize, f32) {
        if wrapped.is_empty() {
            return (0, 0.5);
        }
        let line_idx = wrapped
            .iter()
            .position(|l| {
                l.end_inline > target_inline
                    || (l.end_inline == target_inline && l.end_byte > target_byte)
            })
            .unwrap_or(wrapped.len() - 1);
        let prev_h = if line_idx == 0 {
            0.0
        } else {
            wrapped[line_idx - 1].cum_h
        };
        let center_h = (prev_h + wrapped[line_idx].cum_h) * 0.5;
        let ratio = (center_h / total_h).clamp(0.02, 0.98);
        (line_idx, ratio)
    };

    let mut grouped: BTreeMap<usize, (f32, Vec<AnchoredNote>)> = BTreeMap::new();
    for note in chapter_notes {
        let Some(&(inline_idx, local_byte)) = first_pos.get(note.id.as_str()) else {
            continue;
        };
        let (line_idx, y_ratio) = find_line(inline_idx, local_byte);
        let entry = grouped
            .entry(line_idx)
            .or_insert_with(|| (y_ratio, Vec::new()));
        entry.1.push(note.clone());
    }

    grouped
        .into_iter()
        .map(|(line_idx, (y_ratio, mut list))| {
            list.sort_by_key(|n| (n.start_char, n.created_at));
            LineNoteGroup {
                line_idx,
                y_ratio,
                est_block_h: total_h,
                notes: list,
            }
        })
        .collect()
}

/// Render a block centered (1-col) or spine-padded (2-col) alongside its zero-gap colored
/// short-dash ribbons (when the block carries anchored notes).
#[allow(clippy::too_many_arguments)]
pub fn render_block_row_with_edge_notes(
    state: AppState,
    block: ReaderBlock,
    chapter_notes: &[AnchoredNote],
    container_max_w: Option<f32>,
    pad_x: f32,
    col_width_px: f32,
    max_block_h: Option<f32>,
    max_ribbon_w: f32,
    dock: RibbonDock,
) -> AnyElement {
    render_block_row_with_edge_notes_anchored(
        state,
        block,
        chapter_notes,
        container_max_w,
        pad_x,
        col_width_px,
        max_block_h,
        max_ribbon_w,
        dock,
        None,
    )
}

/// Same as [`render_block_row_with_edge_notes`], optionally attaching `prose_ref` to the
/// prose wrapper so callers (such as Android text-selection anchoring when native
/// `SelectableView` omits `page_bounds`) can measure the block's exact on-screen box.
#[allow(clippy::too_many_arguments)]
pub fn render_block_row_with_edge_notes_anchored(
    state: AppState,
    block: ReaderBlock,
    chapter_notes: &[AnchoredNote],
    container_max_w: Option<f32>,
    pad_x: f32,
    col_width_px: f32,
    max_block_h: Option<f32>,
    max_ribbon_w: f32,
    dock: RibbonDock,
    prose_ref: Option<&ElementRef>,
) -> AnyElement {
    let settings = state.settings.get_untracked();
    let font_size = settings.font_size.unwrap_or(DEFAULT_READER_FONT_SIZE);
    let line_spacing = settings.spacing.plain_line_spacing();
    let gloss_enabled = settings.gloss_enabled;
    let gloss_font_size = settings.gloss_font_size;
    let indent_paragraphs = settings.indent_paragraphs;

    let groups = group_block_notes_by_line(
        &block,
        chapter_notes,
        col_width_px,
        font_size,
        line_spacing,
        gloss_enabled,
        gloss_font_size,
        indent_paragraphs,
    );

    if groups.is_empty() {
        let block_el = crate::ui::reader::blocks::render_block_with_bounds(
            state,
            block,
            Some(col_width_px),
            max_block_h,
        );
        let mut prose_box = match dock {
            RibbonDock::ScreenRight => {
                if let Some(max_w) = container_max_w {
                    view()
                        .w_full()
                        .max_w(px(max_w))
                        .mx(auto())
                        .px(px(pad_x))
                        .child(block_el)
                } else {
                    view().w_full().child(block_el)
                }
            }
            RibbonDock::SpineLeft => view()
                .w_full()
                .pr(px(TWO_COL_SPINE_GUTTER))
                .child(block_el),
            RibbonDock::SpineRight => view()
                .w_full()
                .pl(px(TWO_COL_SPINE_GUTTER))
                .child(block_el),
        };
        if let Some(r) = prose_ref {
            prose_box = prose_box.element_ref(r);
        }
        return prose_box.into_element();
    }

    // Live CoreText/Parley inline probes measure each note's exact optical midline Y inside
    // this block row so ribbons align pixel-for-pixel to their real rendered line!
    let measured_ys: Signal<BTreeMap<String, f32>> = signal(BTreeMap::new());
    let block_el = crate::ui::reader::blocks::render_block_with_probes(
        state,
        block,
        Some(col_width_px),
        max_block_h,
        Some((measured_ys, 0.0)),
    );

    let mut prose_box = match dock {
        RibbonDock::ScreenRight => {
            if let Some(max_w) = container_max_w {
                view()
                    .w_full()
                    .max_w(px(max_w))
                    .mx(auto())
                    .px(px(pad_x))
                    .child(block_el)
            } else {
                view().w_full().child(block_el)
            }
        }
        RibbonDock::SpineLeft => view()
            .w_full()
            .pr(px(TWO_COL_SPINE_GUTTER))
            .child(block_el),
        RibbonDock::SpineRight => view()
            .w_full()
            .pl(px(TWO_COL_SPINE_GUTTER))
            .child(block_el),
    };
    if let Some(r) = prose_ref {
        prose_box = prose_box.element_ref(r);
    }

    let init_h = groups
        .first()
        .map(|g| g.est_block_h)
        .unwrap_or(28.0)
        .max(22.0);
    let row_height = signal(init_h);
    let fallback_groups = groups;

    view()
        .w_full()
        .on_layout(move |b: &Bounds<Points>| {
            let h = b.size.height.0;
            if h > 1.0 && (row_height.get_untracked() - h).abs() > 0.5 {
                row_height.set(h);
            }
        })
        .child(prose_box)
        .child(dynamic(move || {
            let ys = measured_ys.get();
            let resolved = resolve_line_groups_from_probes(&fallback_groups, &ys, font_size);
            let mut layer = view()
                .absolute()
                .top(px(0.0))
                .bottom(px(0.0))
                .left(px(0.0))
                .right(px(0.0))
                .pointer_events(PointerEvents::BoxNone);
            for (line_idx, exact_mid_y, y_ratio, notes) in resolved {
                layer = layer.child(render_line_ribbon(
                    state,
                    line_idx,
                    exact_mid_y,
                    y_ratio,
                    notes,
                    row_height,
                    max_ribbon_w,
                    dock,
                ));
            }
            layer
        }))
        .into_element()
}

/// Group notes by their real measured CoreText optical midline Y (clustering notes within
/// `font_size * 0.58` onto the same visual line), falling back to estimated `y_ratio` for any
/// note whose inline probe has not reported yet.
fn resolve_line_groups_from_probes(
    fallback: &[LineNoteGroup],
    measured_ys: &BTreeMap<String, f32>,
    font_size: f32,
) -> Vec<(usize, Option<f32>, f32, Vec<AnchoredNote>)> {
    if measured_ys.is_empty() {
        return fallback
            .iter()
            .map(|g| (g.line_idx, None, g.y_ratio, g.notes.clone()))
            .collect();
    }

    let mut measured_items: Vec<(f32, AnchoredNote)> = Vec::new();
    let mut unmeasured: Vec<(usize, f32, AnchoredNote)> = Vec::new();
    for g in fallback {
        for n in &g.notes {
            if let Some(&mid_y) = measured_ys.get(&n.id) {
                measured_items.push((mid_y, n.clone()));
            } else {
                unmeasured.push((g.line_idx, g.y_ratio, n.clone()));
            }
        }
    }
    measured_items.sort_by(|a, b| a.0.total_cmp(&b.0));

    let same_line_tol = (font_size * 0.58).max(8.0);
    let mut clusters: Vec<(f32, usize, Vec<AnchoredNote>)> = Vec::new();
    for (mid_y, note) in measured_items {
        if let Some((sum_y, cnt, list)) = clusters.last_mut()
            && (mid_y - (*sum_y / *cnt as f32)).abs() <= same_line_tol
        {
            *sum_y += mid_y;
            *cnt += 1;
            list.push(note);
        } else {
            clusters.push((mid_y, 1, vec![note]));
        }
    }

    let mut out: Vec<(usize, Option<f32>, f32, Vec<AnchoredNote>)> = clusters
        .into_iter()
        .enumerate()
        .map(|(idx, (sum_y, cnt, mut list))| {
            list.sort_by_key(|n| (n.start_char, n.created_at));
            (idx, Some(sum_y / cnt as f32), 0.5, list)
        })
        .collect();

    if !unmeasured.is_empty() {
        let mut by_line: BTreeMap<usize, (f32, Vec<AnchoredNote>)> = BTreeMap::new();
        for (lidx, yr, n) in unmeasured {
            let e = by_line.entry(lidx).or_insert_with(|| (yr, Vec::new()));
            e.1.push(n);
        }
        for (lidx, (yr, mut list)) in by_line {
            list.sort_by_key(|n| (n.start_char, n.created_at));
            out.push((lidx + 1000, None, yr, list));
        }
    }
    out
}

/// Render ONE visual line's flush, zero-gap (`gap: 0`), normalized-sum-1.0 multi-color note
/// ribbon together with its hover whisper preview & click inspector overlays.
#[allow(clippy::too_many_arguments)]
fn render_line_ribbon(
    state: AppState,
    line_idx: usize,
    exact_mid_y: Option<f32>,
    y_ratio: f32,
    notes: Vec<AnchoredNote>,
    row_height: Signal<f32>,
    max_ribbon_w: f32,
    dock: RibbonDock,
) -> View {
    let ribbon_ref = element_ref();
    let left_anchored = dock.is_left_anchored();
    let char_counts: Vec<usize> = notes.iter().map(|n| n.note.chars().count()).collect();
    let widths = compute_normalized_dash_widths(&char_counts, max_ribbon_w);
    let expanded_by_focus: std::sync::Arc<[Vec<f32>]> = (0..notes.len())
        .map(|fi| compute_hover_expanded_dash_widths(&char_counts, max_ribbon_w, fi))
        .collect::<Vec<_>>()
        .into();
    let group_ids: Vec<String> = notes.iter().map(|n| n.id.clone()).collect();
    let group_ids_for_whisper = group_ids.clone();
    let group_ids_for_inspector = group_ids.clone();
    let group_notes_for_whisper = notes.clone();
    let group_notes_for_inspector = notes.clone();

    // Index of the currently hovered or inspected segment inside this line's ribbon.
    let focused_seg_idx = {
        let ids = group_ids.clone();
        computed(move || {
            let target = state
                .hovered_note_id
                .get()
                .or_else(|| state.active_note_id.get())?;
            ids.iter().position(|id| id == &target)
        })
    };

    let ribbon_hover_any = {
        let ids = group_ids.clone();
        computed(move || {
            state
                .hovered_note_id
                .get()
                .is_some_and(|hid| ids.iter().any(|id| id == &hid))
        })
    };

    let ribbon_tid = format!("note-ribbon-line-{line_idx}");
    let mut segments_row = view()
        .element_ref(&ribbon_ref)
        .test_id(ribbon_tid.as_str())
        .flex_row()
        .items_center()
        .when(left_anchored, |v| v.justify_start())
        .when(!left_anchored, |v| v.justify_end())
        .gap(px(0.0));

    let seg_count = notes.len();
    for (idx, (note, rest_w)) in notes.into_iter().zip(widths.into_iter()).enumerate() {
        let nid_enter = note.id.clone();
        let nid_leave = note.id.clone();
        let nid_press = note.id.clone();
        let nid_height = note.id.clone();
        let nid_op = note.id.clone();
        let nid_halo = note.id.clone();
        let col_bar = note.color.clone();
        let col_halo = note.color.clone();
        let is_leftmost = idx == 0;
        let is_rightmost = idx + 1 == seg_count;
        // Round ONLY the free outer tip (left tip when right-anchored; right tip when left-anchored)
        // so the anchored end kisses the screen edge or center vertical spine flush!
        let round_left = !left_anchored && is_leftmost;
        let round_right = left_anchored && is_rightmost;

        let exp_for_bar = expanded_by_focus.clone();
        let exp_for_hit = expanded_by_focus.clone();

        let dash_tid = format!("note-dash-{}", note.id);
        let bar_tid = format!("note-dash-bar-{}", note.id);
        let bar = view()
            .test_id(bar_tid.as_str())
            .w(move || {
                let w = if seg_count >= 2 {
                    focused_seg_idx
                        .get()
                        .and_then(|fi| exp_for_bar.get(fi).and_then(|v| v.get(idx)).copied())
                        .unwrap_or(rest_w)
                } else {
                    rest_w
                };
                px(w)
            })
            .h(move || {
                let base_h = state.settings.get().note_dash_thickness.clamp(1.5, 8.0);
                let active = state.hovered_note_id.get().as_deref() == Some(nid_height.as_str())
                    || state.active_note_id.get().as_deref() == Some(nid_height.as_str());
                let focus_h = (base_h + 3.0).clamp(base_h * 1.4, 11.5);
                px(if active { focus_h } else { base_h })
            })
            .when(round_left, |v| v.rounded_l(px(999.0)))
            .when(round_right, |v| v.rounded_r(px(999.0)))
            .when(!round_left && !round_right, |v| v.rounded_none())
            .bg(move || note_ink_color(&col_bar, state.palette().dark))
            .opacity(move || {
                let focused = state.hovered_note_id.get().as_deref() == Some(nid_op.as_str())
                    || state.active_note_id.get().as_deref() == Some(nid_op.as_str());
                if focused {
                    1.0_f32
                } else if ribbon_hover_any.get() {
                    0.42_f32
                } else {
                    0.88_f32
                }
            })
            .border_y(move || {
                let focused = state.hovered_note_id.get().as_deref() == Some(nid_halo.as_str())
                    || state.active_note_id.get().as_deref() == Some(nid_halo.as_str());
                px(if focused { 1.5 } else { 0.0 })
            })
            .border_color(move || note_ink_tint(&col_halo, state.palette().dark));

        // Generous 22px vertical hit target with 0px horizontal padding/margin; on multi-note
        // lines, hovering magnifies the active segment cleanly via accordion expansion!
        let seg_hit = view()
            .test_id(dash_tid.as_str())
            .h(px(22.0))
            .w(move || {
                let w = if seg_count >= 2 {
                    focused_seg_idx
                        .get()
                        .and_then(|fi| exp_for_hit.get(fi).and_then(|v| v.get(idx)).copied())
                        .unwrap_or(rest_w)
                } else {
                    rest_w
                };
                px(w)
            })
            .items_center()
            .justify_center()
            .cursor(Cursor::Pointer)
            .on_mouse_enter(move |_: &MouseEvent| {
                state.hovered_note_id.set(Some(nid_enter.clone()));
            })
            .on_mouse_leave(move |_: &MouseEvent| {
                if state.hovered_note_id.get_untracked().as_deref() == Some(nid_leave.as_str()) {
                    state.hovered_note_id.set(None);
                }
            })
            .on_press(move || {
                let already =
                    state.active_note_id.get_untracked().as_deref() == Some(nid_press.as_str());
                batch(|| {
                    state.selection.set(None);
                    state.note_composer.set(None);
                    state.hovered_note_id.set(None);
                    state.active_note_editing.set(false);
                    if already {
                        state.active_note_id.set(None);
                    } else {
                        state.active_note_id.set(Some(nid_press.clone()));
                    }
                });
            })
            .child(bar);

        segments_row = segments_row.child(seg_hit);
    }

    // 1. Non-blocking 2-line Whisper Preview overlay on hover (auto-hides when card opens)
    let whisper_note_id = computed(move || {
        if state.active_note_id.get().is_some() || state.note_composer.get().is_some() {
            return None;
        }
        let hid = state.hovered_note_id.get()?;
        group_ids_for_whisper
            .iter()
            .any(|id| id == &hid)
            .then_some(hid)
    });

    // 2. Full Contextual Note Inspector Card overlay on click
    let active_note_in_group = computed(move || {
        let aid = state.active_note_id.get()?;
        group_ids_for_inspector
            .iter()
            .any(|id| id == &aid)
            .then_some(aid)
    });

    view()
        .absolute()
        .when(left_anchored, |v| v.left(px(0.0)))
        .when(!left_anchored, |v| v.right(px(0.0)))
        .top(move || {
            let mid_y = exact_mid_y.unwrap_or_else(|| row_height.get() * y_ratio);
            // Center the 4px/7.5px colored dash inside its 22px hit target directly on `mid_y`.
            // Allow negative top (up to -8px) so line 0 at small font sizes never gets pushed down.
            px((mid_y - 11.0).max(-8.0))
        })
        .child(segments_row)
        .child(dynamic(move || {
            let hid = whisper_note_id.get()?;
            let note = group_notes_for_whisper
                .iter()
                .find(|n| n.id == hid)?
                .clone();
            Some(render_whisper_overlay(state, &ribbon_ref, note, dock))
        }))
        .child(dynamic(move || {
            let aid = active_note_in_group.get()?;
            let note = group_notes_for_inspector
                .iter()
                .find(|n| n.id == aid)?
                .clone();
            Some(render_note_inspector_overlay(
                state,
                &ribbon_ref,
                note,
                group_notes_for_inspector.clone(),
                dock,
            ))
        }))
}

/// Feather-light 2-line summary tooltip anchored cleanly opposite the active prose so the
/// highlighted text stays 100% unobstructed while hovering.
fn render_whisper_overlay(
    state: AppState,
    ribbon_ref: &ElementRef,
    note: AnchoredNote,
    dock: RibbonDock,
) -> AnyElement {
    let col_stripe = note.color.clone();
    let col_dot = note.color.clone();
    let char_count = note.note.chars().count();
    let short_time = format_note_timestamp_short(note.created_at);
    let meta_left = if state.is_english() {
        format!("{char_count} chars · Click to inspect")
    } else {
        format!("{char_count} 字 · 点击查看/编辑")
    };
    let placement = dock.popover_placement();
    let stripe_on_left = placement == Placement::Right;

    let stripe = view()
        .w(px(3.5))
        .bg(move || note_ink_color(&col_stripe, state.palette().dark));

    let body = view()
        .flex_1()
        .px(px(12.0))
        .py(px(9.0))
        .gap(px(5.0))
        .child(
            text(note.note)
                .text_size(px(13.0))
                .line_height(LineHeight::Multiple(1.48))
                .text_color(move || state.palette().text)
                .number_of_lines(2),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(5.0))
                        .child(
                            view()
                                .w(px(6.0))
                                .h(px(6.0))
                                .rounded(px(999.0))
                                .bg(move || note_ink_color(&col_dot, state.palette().dark)),
                        )
                        .child(
                            text(meta_left)
                                .text_size(px(11.0))
                                .text_color(move || state.palette().text_subtle),
                        ),
                )
                .child(
                    text(short_time)
                        .text_size(px(11.0))
                        .text_color(move || state.palette().text_subtle),
                ),
        );

    let mut card = view()
        .test_id("note-whisper-preview")
        .w(px(268.0))
        .rounded(px(11.0))
        .bg(move || state.palette().popover)
        .border_1()
        .border_color(move || state.palette().border)
        .shadow(state.palette().card_shadow())
        .overflow_hidden()
        .flex_row();
    if stripe_on_left {
        card = card.child(stripe).child(body);
    } else {
        card = card.child(body).child(stripe);
    }

    overlay()
        .anchor(ribbon_ref)
        .placement(placement)
        .align(Align::Center)
        .offset(px(12.0))
        .margin(px(12.0))
        .pointer_events(PointerEvents::None)
        .child(card)
        .into_element()
}

/// Full contextual Note Inspector / Editor / Delete card opened by clicking any dash.
fn render_note_inspector_overlay(
    state: AppState,
    ribbon_ref: &ElementRef,
    note: AnchoredNote,
    siblings: Vec<AnchoredNote>,
    dock: RibbonDock,
) -> AnyElement {
    let is_editing = signal(false);
    let is_confirming_del = signal(false);
    let draft_body = signal(note.note.clone());
    let draft_color = signal(note.color.clone());
    let note_id = note.id.clone();
    let created_str = format_note_timestamp(note.created_at);
    let edited_str = (note.updated_at > note.created_at + 1000)
        .then(|| format_note_timestamp_short(note.updated_at));
    let original_body = note.note.clone();

    let close_card = move || {
        batch(|| {
            state.active_note_editing.set(false);
            state.active_note_id.set(None);
        });
    };

    let card_content = {
        let nid_swatch = note_id.clone();
        let nid_save = note_id.clone();
        let nid_del = note_id.clone();
        let orig_body_for_swatch = original_body.clone();
        let orig_body_for_view = original_body.clone();
        let current_nid_for_sib = note_id.clone();
        let current_nid_for_pos = note_id.clone();

        view()
            .test_id("note-inspector-card")
            .w(move || {
                if is_m3_mobile() {
                    px((window().width.0 - 20.0).max(300.0))
                } else {
                    px(356.0)
                }
            })
            .rounded(px(15.0))
            .bg(move || state.palette().popover)
            .border_1()
            .border_color(move || state.palette().border)
            .shadow(state.palette().popover_shadow())
            .overflow_hidden()
            // Horizontal swipe across the inspector card steps directly to prev/next chapter note
            // (especially handy on Android touchscreens where 3-4 sibling dashes are narrow!).
            .on_pan_end(move |ev: &PanEvent| {
                if ev.cancelled || is_editing.get_untracked() || is_confirming_del.get_untracked() {
                    return;
                }
                let dx = ev.translation.x.0;
                let dy = ev.translation.y.0;
                if dx.abs() > dy.abs() * 1.2 && (dx.abs() >= 42.0 || ev.velocity_x.abs() >= 380.0) {
                    if dx < 0.0 || ev.velocity_x < -380.0 {
                        state.step_active_note(1);
                    } else {
                        state.step_active_note(-1);
                    }
                }
            })
            // Top 3.5px ink accent stripe
            .child(
                view()
                    .h(px(3.5))
                    .w_full()
                    .bg(move || note_ink_color(&draft_color.get(), state.palette().dark)),
            )
            // Header: 5 ink color swatches + creation timestamp + Edit / Delete / Close actions
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .px(px(14.0))
                    .py(px(10.0))
                    .border_b_1()
                    .border_color(move || state.palette().border_subtle)
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(0.0))
                            .gap(px(4.0))
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.0))
                                    .children(NOTE_INK_COLORS.iter().map(
                                        move |&(cid, _, _, _, _)| {
                                            let nid_c = nid_swatch.clone();
                                            let body_c = orig_body_for_swatch.clone();
                                            let is_sel = move || draft_color.get() == cid;
                                            view()
                                                .w(px(18.0))
                                                .h(px(18.0))
                                                .rounded(px(999.0))
                                                .items_center()
                                                .justify_center()
                                                .border(px(1.5))
                                                .border_color(move || {
                                                    if is_sel() {
                                                        note_ink_color(cid, state.palette().dark)
                                                    } else {
                                                        transparent_black()
                                                    }
                                                })
                                                .cursor(Cursor::Pointer)
                                                .hover(|s| s.opacity(0.84))
                                                .on_press(move || {
                                                    draft_color.set(cid.to_string());
                                                    // Persist recolor immediately when viewing
                                                    if !is_editing.get_untracked() {
                                                        state.update_anchored_note(
                                                            nid_c.clone(),
                                                            body_c.clone(),
                                                            cid.to_string(),
                                                        );
                                                    }
                                                })
                                                .child(
                                                    view()
                                                        .w(move || {
                                                            px(if is_sel() { 11.0 } else { 13.0 })
                                                        })
                                                        .h(move || {
                                                            px(if is_sel() { 11.0 } else { 13.0 })
                                                        })
                                                        .rounded(px(999.0))
                                                        .bg(move || {
                                                            note_ink_color(
                                                                cid,
                                                                state.palette().dark,
                                                            )
                                                        }),
                                                )
                                        },
                                    )),
                            )
                            .child(
                                text({
                                    let c_str = created_str.clone();
                                    let e_str = edited_str.clone();
                                    move || {
                                        if state.is_english() {
                                            match &e_str {
                                                Some(ed) => format!("Created {c_str} · Edited {ed}"),
                                                None => format!("Created {c_str}"),
                                            }
                                        } else {
                                            match &e_str {
                                                Some(ed) => format!("创建于 {c_str} · 改于 {ed}"),
                                                None => format!("创建于 {c_str}"),
                                            }
                                        }
                                    }
                                })
                                .text_size(px(11.0))
                                .text_color(move || state.palette().text_subtle)
                                .number_of_lines(1),
                            ),
                    )
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(2.0))
                            .child(when(
                                move || !is_editing.get(),
                                move || {
                                    view()
                                        .test_id("note-card-edit-btn")
                                        .w(px(28.0))
                                        .h(px(28.0))
                                        .rounded(px(8.0))
                                        .items_center()
                                        .justify_center()
                                        .hover(|s| s.opacity(0.75))
                                        .cursor(Cursor::Pointer)
                                        .on_press(move || {
                                            is_confirming_del.set(false);
                                            is_editing.set(true);
                                            state.active_note_editing.set(true);
                                        })
                                        .child(icon(icons::NOTES, 14.0, move || {
                                            AdaptiveColor::from(state.palette().text_muted)
                                        }))
                                },
                            ))
                            .child(
                                view()
                                    .test_id("note-card-delete-btn")
                                    .w(px(28.0))
                                    .h(px(28.0))
                                    .rounded(px(8.0))
                                    .items_center()
                                    .justify_center()
                                    .hover(|s| s.opacity(0.75))
                                    .cursor(Cursor::Pointer)
                                    .on_press(move || {
                                        is_editing.set(false);
                                        state.active_note_editing.set(false);
                                        is_confirming_del.set(true);
                                    })
                                    .child(icon(icons::TRASH, 14.0, move || {
                                        AdaptiveColor::from(state.palette().danger)
                                    })),
                            )
                            .child(
                                view()
                                    .test_id("note-card-close-btn")
                                    .w(px(28.0))
                                    .h(px(28.0))
                                    .rounded(px(8.0))
                                    .items_center()
                                    .justify_center()
                                    .hover(|s| s.opacity(0.75))
                                    .cursor(Cursor::Pointer)
                                    .on_press(close_card)
                                    .child(icon(icons::CLOSE, 14.0, move || {
                                        AdaptiveColor::from(state.palette().text_muted)
                                    })),
                            ),
                    ),
            )
            // Body: Note content (scrollable) OR Multi-line Editor with live dash-length meter.
            // The anchored passage is already highlighted in-place in the book while inspected,
            // so omitting a redundant quote box keeps the inspector compact and focused on notes.
            .child(
                view()
                    .px(px(14.0))
                    .py(px(12.0))
                    .gap(px(10.0))
                    .child(dynamic(move || {
                        if is_editing.get() {
                            view()
                                .gap(px(8.0))
                                .child(
                                    view()
                                        .rounded(px(10.0))
                                        .bg(move || state.palette().field)
                                        .border_1()
                                        .border_color(move || {
                                            note_ink_color(&draft_color.get(), state.palette().dark)
                                        })
                                        .px(px(10.0))
                                        .py(px(8.0))
                                        .child(
                                            input()
                                                .test_id("note-card-editor")
                                                .multiline(true)
                                                .auto_focus(true)
                                                .w_full()
                                                .min_h(px(76.0))
                                                .max_h(px(180.0))
                                                .value(move || draft_body.get())
                                                .placeholder(move || {
                                                    state.t("note_placeholder").to_string()
                                                })
                                                .placeholder_color(move || {
                                                    state.palette().text_subtle
                                                })
                                                .text_size(px(13.5))
                                                .text_color(move || state.palette().text)
                                                .on_change(move |v: &str| {
                                                    draft_body.set(v.to_string())
                                                }),
                                        ),
                                )
                                .child(dash_length_meter_row(state, draft_body, draft_color))
                                .into_element()
                        } else {
                            let body_text = orig_body_for_view.clone();
                            scroll()
                                .max_h(px(210.0))
                                .child(
                                    text(body_text)
                                        .text_size(px(14.0))
                                        .line_height(LineHeight::Multiple(1.62))
                                        .text_color(move || state.palette().text),
                                )
                                .into_element()
                        }
                    })),
            )
            // Footer: Confirm Delete / Edit Actions / View Meta + Sibling Segment Switcher
            .child(
                view()
                    .px(px(14.0))
                    .py(px(10.0))
                    .bg(move || state.palette().field.opacity(0.55))
                    .border_t_1()
                    .border_color(move || state.palette().border_subtle)
                    .child(dynamic(move || {
                        if is_confirming_del.get() {
                            let nid_confirm = nid_del.clone();
                            return view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap(px(8.0))
                                .child(
                                    text(move || {
                                        if state.is_english() {
                                            "Delete this note?"
                                        } else {
                                            "确定删除这条笔记吗？"
                                        }
                                    })
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(move || state.palette().danger),
                                )
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(ghost_btn(
                                            state,
                                            move || {
                                                if state.is_english() {
                                                    "Keep"
                                                } else {
                                                    "保留"
                                                }
                                            },
                                            move || is_confirming_del.set(false),
                                        ))
                                        .child(
                                            view()
                                                .test_id("note-card-confirm-delete")
                                                .px(px(12.0))
                                                .py(px(6.0))
                                                .rounded(px(8.0))
                                                .bg(move || state.palette().danger)
                                                .hover(|s| s.opacity(0.86))
                                                .cursor(Cursor::Pointer)
                                                .on_press(move || {
                                                    state.delete_anchored_note(nid_confirm.clone());
                                                })
                                                .child(
                                                    text(move || {
                                                        if state.is_english() {
                                                            "Delete"
                                                        } else {
                                                            "确认删除"
                                                        }
                                                    })
                                                    .text_size(px(12.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(rgb(0xFFFFFF)),
                                                ),
                                        ),
                                )
                                .into_element();
                        }

                        if is_editing.get() {
                            let nid_commit = nid_save.clone();
                            let reset_body = note.note.clone();
                            let reset_color = note.color.clone();
                            return view()
                                .flex_row()
                                .items_center()
                                .justify_end()
                                .gap(px(8.0))
                                .child(ghost_btn(
                                    state,
                                    move || state.t("cancel"),
                                    move || {
                                        draft_body.set(reset_body.clone());
                                        draft_color.set(reset_color.clone());
                                        is_editing.set(false);
                                        state.active_note_editing.set(false);
                                    },
                                ))
                                .child(primary_btn(
                                    state,
                                    move || state.t("save"),
                                    move || {
                                        let body = draft_body.get_untracked();
                                        let col = draft_color.get_untracked();
                                        if !body.trim().is_empty() {
                                            state.update_anchored_note(
                                                nid_commit.clone(),
                                                body,
                                                col,
                                            );
                                            is_editing.set(false);
                                            state.active_note_editing.set(false);
                                        }
                                    },
                                ))
                                .into_element();
                        }

                        let chars_len = note.note.chars().count();
                        let sibs = siblings.clone();
                        let cur_id = current_nid_for_sib.clone();
                        let chapter_pos = state.active_note_chapter_position(&current_nid_for_pos);
                        let nav_group = chapter_pos.filter(|&(_, total)| total > 1).map(
                            |(pos, total)| {
                                let has_prev = pos > 1;
                                let has_next = pos < total;
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(2.0))
                                    .child(
                                        view()
                                            .test_id("note-card-prev-btn")
                                            .w(px(22.0))
                                            .h(px(22.0))
                                            .rounded(px(6.0))
                                            .items_center()
                                            .justify_center()
                                            .opacity(if has_prev { 0.88 } else { 0.28 })
                                            .when(has_prev, |v| {
                                                v.hover(|s| s.opacity(1.0))
                                                    .cursor(Cursor::Pointer)
                                                    .on_press(move || {
                                                        state.step_active_note(-1);
                                                    })
                                            })
                                            .child(icon(icons::CHEVRON_LEFT, 13.0, move || {
                                                AdaptiveColor::from(state.palette().text_muted)
                                            })),
                                    )
                                    .child(
                                        text(format!("{pos}/{total}"))
                                            .test_id("note-card-pos-badge")
                                            .text_size(px(11.0))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(move || state.palette().text_subtle),
                                    )
                                    .child(
                                        view()
                                            .test_id("note-card-next-btn")
                                            .w(px(22.0))
                                            .h(px(22.0))
                                            .rounded(px(6.0))
                                            .items_center()
                                            .justify_center()
                                            .opacity(if has_next { 0.88 } else { 0.28 })
                                            .when(has_next, |v| {
                                                v.hover(|s| s.opacity(1.0))
                                                    .cursor(Cursor::Pointer)
                                                    .on_press(move || {
                                                        state.step_active_note(1);
                                                    })
                                            })
                                            .child(icon(icons::CHEVRON_RIGHT, 13.0, move || {
                                                AdaptiveColor::from(state.palette().text_muted)
                                            })),
                                    )
                            },
                        );

                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        text(move || {
                                            if state.is_english() {
                                                format!("{chars_len} chars")
                                            } else {
                                                format!("{chars_len} 字")
                                            }
                                        })
                                        .text_size(px(11.5))
                                        .text_color(move || state.palette().text_subtle),
                                    )
                                    .when(sibs.len() > 1, |v| {
                                        v.child(
                                            view()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(0.0))
                                                .rounded(px(999.0))
                                                .overflow_hidden()
                                                .border_1()
                                                .border_color(move || state.palette().border)
                                                .children(sibs.into_iter().map(move |sib| {
                                                    let sid = sib.id.clone();
                                                    let scol = sib.color.clone();
                                                    let is_cur = sid == cur_id;
                                                    view()
                                                        .w(px(16.0))
                                                        .h(px(10.0))
                                                        .bg(move || {
                                                            note_ink_color(
                                                                &scol,
                                                                state.palette().dark,
                                                            )
                                                        })
                                                        .opacity(if is_cur { 1.0 } else { 0.42 })
                                                        .cursor(Cursor::Pointer)
                                                        .on_press(move || {
                                                            state.active_note_editing.set(false);
                                                            state.active_note_id.set(Some(
                                                                sid.clone(),
                                                            ));
                                                        })
                                                })),
                                        )
                                    }),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.0))
                                    .when_some(nav_group, |v, nav| v.child(nav))
                                    .child(ghost_btn(
                                        state,
                                        move || {
                                            if state.is_english() {
                                                "Edit"
                                            } else {
                                                "编辑"
                                            }
                                        },
                                        move || {
                                            is_editing.set(true);
                                            state.active_note_editing.set(true);
                                        },
                                    )),
                            )
                            .into_element()
                    })),
            )
    };

    if is_m3_mobile() {
        overlay()
            .bottom(px(12.0))
            .left_0()
            .right_0()
            .items_center()
            .on_press_outside(move |_: &Point<Points>| close_card())
            .on_cancel(close_card)
            .child(card_content)
            .into_element()
    } else {
        overlay()
            .anchor(ribbon_ref)
            .placement(dock.popover_placement())
            .align(Align::Center)
            .offset(px(12.0))
            .margin(px(14.0))
            .on_press_outside(move |_: &Point<Points>| close_card())
            .on_cancel(close_card)
            .child(card_content)
            .into_element()
    }
}

/// Inline anchored Note Composer opened directly beside the selected text (replaces the old
/// red-bordered sidebar form!).
pub fn note_composer_overlay(state: AppState, comp: NoteComposerState) -> AnyElement {
    let draft_body = signal(comp.extra.clone());
    let draft_color = signal(comp.color.clone());
    let quote = comp.quote.clone();
    let range = comp.selection_range;
    let anchor_bounds = comp.page_bounds;

    let dismiss = move || state.note_composer.set(None);
    let q_save = quote.clone();

    let card = view()
        .test_id("inline-note-composer")
        .w(move || {
            if is_m3_mobile() {
                px((window().width.0 - 20.0).max(300.0))
            } else {
                px(364.0)
            }
        })
        .rounded(px(15.0))
        .bg(move || state.palette().popover)
        .border_1()
        .border_color(move || state.palette().border)
        .shadow(state.palette().popover_shadow())
        .overflow_hidden()
        .child(
            view()
                .h(px(3.5))
                .w_full()
                .bg(move || note_ink_color(&draft_color.get(), state.palette().dark)),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .px(px(14.0))
                .py(px(10.0))
                .border_b_1()
                .border_color(move || state.palette().border_subtle)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .children(NOTE_INK_COLORS.iter().map(move |&(cid, _, _, _, _)| {
                            let is_sel = move || draft_color.get() == cid;
                            view()
                                .w(px(18.0))
                                .h(px(18.0))
                                .rounded(px(999.0))
                                .items_center()
                                .justify_center()
                                .border(px(1.5))
                                .border_color(move || {
                                    if is_sel() {
                                        note_ink_color(cid, state.palette().dark)
                                    } else {
                                        transparent_black()
                                    }
                                })
                                .cursor(Cursor::Pointer)
                                .hover(|s| s.opacity(0.84))
                                .on_press(move || draft_color.set(cid.to_string()))
                                .child(
                                    view()
                                        .w(move || px(if is_sel() { 11.0 } else { 13.0 }))
                                        .h(move || px(if is_sel() { 11.0 } else { 13.0 }))
                                        .rounded(px(999.0))
                                        .bg(move || note_ink_color(cid, state.palette().dark)),
                                )
                        }))
                        .child(
                            text(move || {
                                if state.is_english() {
                                    "New Note"
                                } else {
                                    "新批注"
                                }
                            })
                            .text_size(px(11.5))
                            .text_color(move || state.palette().text_subtle)
                            .ml(px(4.0)),
                        ),
                )
                .child(
                    view()
                        .w(px(26.0))
                        .h(px(26.0))
                        .rounded(px(8.0))
                        .items_center()
                        .justify_center()
                        .hover(|s| s.opacity(0.75))
                        .cursor(Cursor::Pointer)
                        .on_press(dismiss)
                        .child(icon(icons::CLOSE, 14.0, move || {
                            AdaptiveColor::from(state.palette().text_muted)
                        })),
                ),
        )
        .child(
            view()
                .px(px(14.0))
                .py(px(12.0))
                .gap(px(10.0))
                .when(!quote.trim().is_empty(), |v| {
                    let q = quote.clone();
                    v.child(
                        view()
                            .pl(px(10.0))
                            .pr(px(10.0))
                            .py(px(6.0))
                            .rounded_r(px(8.0))
                            .bg(move || state.palette().field.opacity(0.85))
                            .border_l(px(2.5))
                            .border_color(move || {
                                note_ink_color(&draft_color.get(), state.palette().dark)
                            })
                            .child(
                                text(format!("“{q}”"))
                                    .text_size(px(12.5))
                                    .line_height(LineHeight::Multiple(1.45))
                                    .italic()
                                    .text_color(move || state.palette().text_muted)
                                    .number_of_lines(2),
                            ),
                    )
                })
                .child(
                    view()
                        .rounded(px(10.0))
                        .bg(move || state.palette().field)
                        .border_1()
                        .border_color(move || {
                            note_ink_color(&draft_color.get(), state.palette().dark)
                        })
                        .px(px(10.0))
                        .py(px(8.0))
                        .child(
                            input()
                                .test_id("inline-note-composer-input")
                                .multiline(true)
                                .auto_focus(true)
                                .w_full()
                                .min_h(px(80.0))
                                .max_h(px(180.0))
                                .value(move || draft_body.get())
                                .placeholder(move || {
                                    if state.is_english() {
                                        "Write your thought…".to_string()
                                    } else {
                                        "写下你的想法、批注或联想…".to_string()
                                    }
                                })
                                .placeholder_color(move || state.palette().text_subtle)
                                .text_size(px(13.5))
                                .text_color(move || state.palette().text)
                                .on_change(move |v: &str| draft_body.set(v.to_string())),
                        ),
                )
                .child(dash_length_meter_row(state, draft_body, draft_color)),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .px(px(14.0))
                .py(px(10.0))
                .bg(move || state.palette().field.opacity(0.55))
                .border_t_1()
                .border_color(move || state.palette().border_subtle)
                .child(ghost_btn(state, move || state.t("cancel"), dismiss))
                .child(primary_btn(state, move || state.t("save"), move || {
                    let body = draft_body.get_untracked();
                    let col = draft_color.get_untracked();
                    if let Some(r) = range {
                        state.create_anchored_note_from_composer(q_save.clone(), body, col, r);
                    } else {
                        state.create_reader_note(q_save.clone(), body);
                    }
                })),
        );

    if is_m3_mobile() {
        overlay()
            .bottom(px(12.0))
            .left_0()
            .right_0()
            .items_center()
            .on_press_outside(move |_: &Point<Points>| dismiss())
            .on_cancel(dismiss)
            .child(card)
            .into_element()
    } else if let Some(bounds) = anchor_bounds {
        overlay()
            .anchor_bounds(move || bounds)
            .placement(Placement::Bottom)
            .align(Align::Center)
            .offset(px(10.0))
            .margin(px(14.0))
            .on_press_outside(move |_: &Point<Points>| dismiss())
            .on_cancel(dismiss)
            .child(card)
            .into_element()
    } else {
        overlay()
            .top(px(80.0))
            .right(px(28.0))
            .on_press_outside(move |_: &Point<Points>| dismiss())
            .on_cancel(dismiss)
            .child(card)
            .into_element()
    }
}

/// Live character count + real-time right-edge dash length preview bar inside the editor.
fn dash_length_meter_row(
    state: AppState,
    draft_body: Signal<String>,
    draft_color: Signal<String>,
) -> View {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(
            text(move || {
                let len = draft_body.get().trim().chars().count();
                if state.is_english() {
                    format!("{len} chars")
                } else {
                    format!("{len} 字")
                }
            })
            .text_size(px(11.0))
            .text_color(move || state.palette().text_subtle),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    text(move || {
                        if state.is_english() {
                            "Dash length"
                        } else {
                            "短线长度"
                        }
                    })
                    .text_size(px(11.0))
                    .text_color(move || state.palette().text_subtle),
                )
                .child(
                    view()
                        .h(move || px(state.settings.get().note_dash_thickness.clamp(1.5, 8.0)))
                        .w(move || {
                            let len = draft_body.get().trim().chars().count();
                            let w = compute_normalized_dash_widths(&[len], 64.0)[0];
                            px(w)
                        })
                        .rounded_l(px(999.0))
                        .bg(move || note_ink_color(&draft_color.get(), state.palette().dark)),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_note_scales_monotonically_within_unit_ribbon_cap() {
        let max_w = 64.0;
        let short = compute_normalized_dash_widths(&[4], max_w)[0];
        let med = compute_normalized_dash_widths(&[36], max_w)[0];
        let long = compute_normalized_dash_widths(&[180], max_w)[0];
        assert!(short >= 12.0 && short < med && med < long);
        assert!((long - max_w).abs() < 0.01, "single long note caps at 1.0 * max_w");
    }

    #[test]
    fn multiple_notes_on_same_line_always_sum_to_exactly_one_ribbon_width() {
        let max_w = 64.0;
        // Brief multi-note lines scale gently in [0.65, 1.0] * max_w (never overshadowing a
        // deep 140-char single note), while rich multi-note lines saturate cleanly at 1.0 * max_w.
        let brief_two: f32 = compute_normalized_dash_widths(&[4, 4], max_w).iter().sum();
        let deep_single = compute_normalized_dash_widths(&[140], max_w)[0];
        assert!(
            brief_two >= max_w * 0.65 && brief_two < deep_single,
            "two tiny 4-char notes ({brief_two:.2}) should stay shorter than one 140-char note ({deep_single:.2})"
        );

        for counts in [
            vec![8usize, 120],
            vec![8, 120, 40],
            vec![2, 15, 60, 200],
            vec![30, 30, 30, 30],
        ] {
            let ws = compute_normalized_dash_widths(&counts, max_w);
            assert_eq!(ws.len(), counts.len());
            let sum: f32 = ws.iter().sum();
            assert!(
                (sum - max_w).abs() < 0.05,
                "rich multi-note line {counts:?} must saturate at 1.0 ({max_w}), got {sum:.3} ({ws:?})"
            );
            for pair in counts.windows(2).zip(ws.windows(2)) {
                let ((c1, c2), (w1, w2)) = ((pair.0[0], pair.0[1]), (pair.1[0], pair.1[1]));
                if c1 < c2 {
                    assert!(w1 < w2, "longer note must get wider dash: {c1}->{w1} vs {c2}->{w2}");
                }
            }
        }
    }

    #[test]
    fn hover_accordion_expands_focused_segment_while_staying_inside_spine_gutter() {
        let counts = [12usize, 14, 15, 13];
        let rest = compute_normalized_dash_widths(&counts, 46.0);
        let expanded = compute_hover_expanded_dash_widths(&counts, 46.0, 2);
        let exp_sum: f32 = expanded.iter().sum();
        assert!(
            exp_sum <= TWO_COL_SPINE_GUTTER - 8.0 + 0.1,
            "expanded 2-col ribbon ({exp_sum:.2}) must leave breathing room inside {TWO_COL_SPINE_GUTTER}px spine gutter"
        );
        assert!(
            expanded[2] > rest[2] * 1.45,
            "focused segment must magnify substantially on hover: rest={:.2}, expanded={:.2}",
            rest[2],
            expanded[2]
        );
        assert!(
            expanded.iter().all(|&w| w >= 9.5),
            "all sibling segments remain comfortably clickable: {expanded:?}"
        );
    }

    #[test]
    fn format_notes_as_markdown_groups_by_chapter_and_respects_color_filter() {
        let notes = vec![
            AnchoredNote {
                id: "a".into(),
                chapter: 0,
                start_block: 1,
                start_char: 0,
                end_block: 1,
                end_char: 12,
                color: "jade".into(),
                quote: "agent contract".into(),
                note: "核心架构约束".into(),
                created_at: 1_798_500_000_000,
                updated_at: 1_798_500_000_000,
            },
            AnchoredNote {
                id: "b".into(),
                chapter: 2,
                start_block: 0,
                start_char: 5,
                end_block: 0,
                end_char: 20,
                color: "terracotta".into(),
                quote: "why trace".into(),
                note: "需要核实延迟开销".into(),
                created_at: 1_798_500_100_000,
                updated_at: 1_798_500_100_000,
            },
        ];
        let mut ch_titles = HashMap::new();
        ch_titles.insert(0, "Foundations".into());
        ch_titles.insert(2, "Observability".into());

        let md_all = format_notes_as_markdown("Agentic Reliability", &ch_titles, &notes, None, false);
        assert!(md_all.contains("# Agentic Reliability — 读书笔记"));
        assert!(md_all.contains("## 第 1 章 · Foundations"));
        assert!(md_all.contains("## 第 3 章 · Observability"));
        assert!(md_all.contains("[松绿]"));
        assert!(md_all.contains("[赭红]"));
        assert!(md_all.contains("> agent contract"));
        assert!(md_all.contains("核心架构约束"));

        let md_jade =
            format_notes_as_markdown("Agentic Reliability", &ch_titles, &notes, Some("jade"), true);
        assert!(md_jade.contains("1 note(s) · Filter: Jade"));
        assert!(md_jade.contains("核心架构约束"));
        assert!(!md_jade.contains("需要核实延迟开销"));
    }

    #[test]
    fn real_text_line_metrics_align_last_line_and_ruby_line_to_exact_optical_midline() {
        use crate::ui::reader::blocks::{
            resolve_note_mid_ys_from_lines, text_line_optical_mid_y,
        };
        use nsh_core::{TextLine, prelude::px};

        let font_size = 18.0_f32;
        let line_h = 30.24_f32; // 1.68x spacing
        let cap_h = 12.6_f32;
        let x_h = 8.8_f32;
        let normal_asc = 21.37_f32; // includes half-leading strut above baseline
        let expected_offset_above_baseline = (cap_h + x_h) * 0.25; // 5.35px

        // 5-line paragraph where line 1 has a tall Ruby gloss inflating ascender to 34px,
        // and line 4 is the last line ("architecture currently supports.").
        let ruby_h = 42.0_f32;
        let ruby_asc = 34.0_f32;
        let lines = vec![
            TextLine {
                start: 0,
                end: 40,
                y: px(0.0),
                height: px(line_h),
                ascender: px(normal_asc),
                descender: px(line_h - normal_asc),
                cap_height: px(cap_h),
                x_height: px(x_h),
                ..TextLine::default()
            },
            TextLine {
                start: 40,
                end: 80,
                y: px(line_h),
                height: px(ruby_h),
                ascender: px(ruby_asc),
                descender: px(ruby_h - ruby_asc),
                cap_height: px(cap_h),
                x_height: px(x_h),
                ..TextLine::default()
            },
            TextLine {
                start: 80,
                end: 120,
                y: px(line_h + ruby_h),
                height: px(line_h),
                ascender: px(normal_asc),
                descender: px(line_h - normal_asc),
                cap_height: px(cap_h),
                x_height: px(x_h),
                ..TextLine::default()
            },
            TextLine {
                start: 120,
                end: 160,
                y: px(line_h * 2.0 + ruby_h),
                height: px(line_h),
                ascender: px(normal_asc),
                descender: px(line_h - normal_asc),
                cap_height: px(cap_h),
                x_height: px(x_h),
                ..TextLine::default()
            },
            TextLine {
                start: 160,
                end: 192,
                y: px(line_h * 3.0 + ruby_h),
                height: px(line_h),
                ascender: px(normal_asc),
                descender: px(line_h - normal_asc),
                cap_height: px(cap_h),
                x_height: px(x_h),
                ..TextLine::default()
            },
        ];

        // Ruby line's baseline is at `line_h + ruby_asc`, so its optical midline tracks the bottom
        // English words (NOT pulled upward into the Chinese gloss above!).
        let ruby_mid = text_line_optical_mid_y(&lines[1], font_size);
        let expected_ruby_mid = (line_h + ruby_asc) - expected_offset_above_baseline;
        assert!((ruby_mid - expected_ruby_mid).abs() < 0.05);

        // Last line's optical midline tracks its exact baseline minus optical center offset.
        let resolved = resolve_note_mid_ys_from_lines(
            &lines,
            &[
                ("n_ruby".into(), 52),
                ("n_last_a".into(), 160),
                ("n_last_b".into(), 178),
            ],
            0.0,
            font_size,
        );
        let map: BTreeMap<String, f32> = resolved.into_iter().collect();
        let expected_last_mid =
            (line_h * 3.0 + ruby_h + normal_asc) - expected_offset_above_baseline;
        assert!((map["n_last_a"] - expected_last_mid).abs() < 0.05);
        assert!((map["n_last_b"] - expected_last_mid).abs() < 0.05);

        // Notes on the same real line cluster dynamically into a single normalized-sum-1.0 group.
        let mk_note = |id: &str, sc: usize| AnchoredNote {
            id: id.into(),
            chapter: 0,
            start_block: 0,
            start_char: sc,
            end_block: 0,
            end_char: sc + 10,
            color: "jade".into(),
            quote: "architecture".into(),
            note: "note body".into(),
            created_at: 1,
            updated_at: 1,
        };
        let fallback = vec![
            LineNoteGroup {
                line_idx: 1,
                y_ratio: 0.3,
                est_block_h: 160.0,
                notes: vec![mk_note("n_ruby", 52)],
            },
            LineNoteGroup {
                line_idx: 3,
                y_ratio: 0.72,
                est_block_h: 160.0,
                notes: vec![mk_note("n_last_a", 160)],
            },
            LineNoteGroup {
                line_idx: 4,
                y_ratio: 0.90,
                est_block_h: 160.0,
                notes: vec![mk_note("n_last_b", 178)],
            },
        ];
        let clusters = resolve_line_groups_from_probes(&fallback, &map, font_size);
        assert_eq!(clusters.len(), 2, "n_last_a and n_last_b must merge onto one real line");
        assert_eq!(clusters[0].3.len(), 1);
        assert_eq!(clusters[1].3.len(), 2);
        assert!((clusters[1].1.unwrap() - expected_last_mid).abs() < 0.05);
    }
}
