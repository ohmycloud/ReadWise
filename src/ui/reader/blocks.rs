//! Native NSH block renderer for ReadWise chapters:
//! Headings, paragraphs, inline ruby vocabulary glosses (with zero-layout-shift silencing!),
//! colored highlights, inline & block code, tables, blockquotes, images, links, and Typst PDF math.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use nsh_core::LineHeight;
use nsh_core::element::ImageSrc;
use nsh_core::prelude::*;

use crate::icons::{self, icon};
use crate::palette::{
    DEFAULT_READER_FONT_SIZE, MONO_FONT_FAMILY, note_ink_tint, reader_font_family,
};
use crate::services::html_blocks::{BlockKind, InlineNode, ReaderBlock, TableRowData};
use crate::services::reading_aids::{
    TableChartData, extract_table_chart, fit_image_size, format_cjk_typography_runs,
    inlines_plain_text, knuth_plass_justify_inlines, normalize_image_uri, probe_image_dimensions,
    split_inlines_into_sentences, table_to_markdown,
};
use crate::services::syntax_highlight::{
    TokenKind, detect_language, highlight_code_with_lang, token_color,
};
use crate::services::word_card::context_sentence;
use crate::state::{AppState, LightboxImage, TablePreviewState};
use crate::ui::components::{copy_to_clipboard, open_external_url};

/// Approximate display column width of a single source code line (tabs = 4 cols, CJK/wide = 2 cols).
pub(crate) fn code_line_display_cols(line: &str) -> usize {
    let mut cols = 0usize;
    for ch in line.chars() {
        match ch {
            '\t' => cols += 4,
            '\r' => {}
            c if (c as u32) >= 0x1100 => cols += 2,
            _ => cols += 1,
        }
    }
    cols
}

/// Shared width-aware check determining whether a code block needs horizontal scrolling instead of
/// soft wrapping, kept 1:1 synchronized between pagination height measurement and live rendering.
pub(crate) fn code_block_needs_h_scroll(code: &str, col_width_px: f32, code_size: f32) -> bool {
    let avail_inner_w = (col_width_px - 32.0).max(140.0);
    let max_cols = (avail_inner_w / (code_size * 0.62)).floor().max(20.0) as usize;
    code.split('\n')
        .any(|line| code_line_display_cols(line) > max_cols)
}

/// Reactive sink `(measured_mid_ys, block_top_offset)` fed by native `Text::on_text_layout`
/// (`TextGeometry::lines()`) so right-edge & center-spine note dashes align pixel-for-pixel to
/// the real CoreText / Android StaticLayout optical midline of their anchored text glyphs without
/// injecting any extra views or characters into the prose.
pub type NoteProbeSink = (Signal<BTreeMap<String, f32>>, f32);

pub fn render_block(state: AppState, block: ReaderBlock) -> AnyElement {
    render_block_with_probes(state, block, None, None, None)
}

pub fn render_block_with_width(
    state: AppState,
    block: ReaderBlock,
    col_width_px: Option<f32>,
) -> AnyElement {
    render_block_with_probes(state, block, col_width_px, None, None)
}

pub fn render_block_with_bounds(
    state: AppState,
    block: ReaderBlock,
    col_width_px: Option<f32>,
    max_block_h: Option<f32>,
) -> AnyElement {
    render_block_with_probes(state, block, col_width_px, max_block_h, None)
}

pub fn render_block_with_probes(
    state: AppState,
    block: ReaderBlock,
    col_width_px: Option<f32>,
    max_block_h: Option<f32>,
    note_probes: Option<NoteProbeSink>,
) -> AnyElement {
    let settings = state.settings.get_untracked();
    let body_size = settings.font_size.unwrap_or(DEFAULT_READER_FONT_SIZE);
    let line_height = settings.spacing.plain_line_spacing();
    let font_fam = reader_font_family(settings.font);
    let bold_body = settings.bold_text;
    let indent = settings.indent_paragraphs;
    let justify = settings.justify_text;
    let gloss_enabled = settings.gloss_enabled;
    let typography_polish = state.typography_polish.get_untracked();
    let plain_arc: Arc<str> = Arc::from(block.plain_text.as_str());

    match block.kind {
        BlockKind::HorizontalRule => view()
            .my(px(12.0))
            .h(px(1.0))
            .w_full()
            .bg(move || state.palette().border_subtle)
            .into_element(),

        BlockKind::Heading { level, inlines } => {
            let scale = match level {
                1 => 1.65,
                2 => 1.38,
                3 => 1.2,
                _ => 1.08,
            };
            let h_size = body_size * scale;
            let h_mt = if level <= 2 { 10.0 } else { 6.0 };
            let mut t = text("")
                .text_size(px(h_size))
                .line_height(LineHeight::Multiple(1.35))
                .font_family(font_fam)
                .font_weight(FontWeight::BOLD)
                .text_color(move || state.palette().text)
                .mt(px(h_mt))
                .mb(px(2.0));
            if block.centered {
                t = t.text_center();
            }
            let h_probes = note_probes.map(|(sig, base)| (sig, base + h_mt));
            let mut tracker = NoteOffsetTracker::new(0);
            t = push_inlines(
                t,
                state,
                &inlines,
                &plain_arc,
                h_size,
                font_fam,
                true,
                gloss_enabled,
                typography_polish,
                h_probes.is_some().then_some(&mut tracker),
            );
            if let Some(sink) = h_probes {
                t = attach_note_text_layout(t, sink, tracker.finish(), h_size);
            }
            t.into_element()
        }

        BlockKind::Blockquote { inlines } => {
            let split_key = (state.chapter_idx.get_untracked(), block.index);
            let is_split = computed(move || state.sentence_split_blocks.get().contains(&split_key));
            let inlines_arc: Arc<[InlineNode]> = Arc::from(inlines);
            let plain_for_q = plain_arc.clone();
            let q_probes = note_probes.map(|(sig, base)| (sig, base + 16.0));

            view()
                .my(px(6.0))
                .pl(px(16.0))
                .pr(px(14.0))
                .py(px(10.0))
                .rounded_r(px(10.0))
                .bg(move || state.palette().field.opacity(0.65))
                .border_l(px(3.0))
                .border_color(move || state.palette().accent)
                .child(dynamic(move || {
                    if is_split.get() {
                        render_split_sentences(
                            state,
                            &inlines_arc,
                            &plain_for_q,
                            body_size * 0.96,
                            line_height,
                            font_fam,
                            bold_body,
                            gloss_enabled,
                            typography_polish,
                            true,
                            q_probes,
                        )
                    } else {
                        let mut t = text("")
                            .text_size(px(body_size * 0.96))
                            .line_height(LineHeight::Multiple(line_height))
                            .font_family(font_fam)
                            .italic()
                            .text_color(move || state.palette().text_muted);
                        let mut tracker = NoteOffsetTracker::new(0);
                        t = push_inlines(
                            t,
                            state,
                            &inlines_arc,
                            &plain_for_q,
                            body_size * 0.96,
                            font_fam,
                            bold_body,
                            gloss_enabled,
                            typography_polish,
                            q_probes.is_some().then_some(&mut tracker),
                        );
                        if let Some(sink) = q_probes {
                            t = attach_note_text_layout(
                                t,
                                sink,
                                tracker.finish(),
                                body_size * 0.96,
                            );
                        }
                        t.into_element()
                    }
                }))
                .into_element()
        }

        BlockKind::CodeBlock {
            code,
            language,
            full_code,
            part,
        } => {
            let copy_src = full_code
                .as_deref()
                .map(str::to_string)
                .unwrap_or_else(|| code.clone());
            let detect_src = full_code.as_deref().unwrap_or(&code);
            let detected_lang = detect_language(detect_src, language.as_deref());
            let tokens = highlight_code_with_lang(&code, detected_lang);
            let base_badge = detected_lang.display_badge(language.as_deref());
            let badge_label = match (base_badge, part) {
                (Some(lang_lbl), Some((p, total))) if total > 1 => {
                    Some(format!("{lang_lbl} · {p}/{total}"))
                }
                (None, Some((p, total))) if total > 1 => Some(format!("CODE · {p}/{total}")),
                (Some(lang_lbl), _) => Some(lang_lbl.to_string()),
                (None, _) => None,
            };
            let code_size = (body_size * 0.86).clamp(11.5, 15.5);

            let mut code_text = text("")
                .text_size(px(code_size))
                .line_height(LineHeight::Multiple(1.55))
                .font_family(MONO_FONT_FAMILY)
                .text_color(move || state.palette().text);

            for tok in tokens {
                let kind = tok.kind;
                let mut span = text(tok.text)
                    .font_family(MONO_FONT_FAMILY)
                    .text_color(move || {
                        let p = state.palette();
                        token_color(kind, p.dark, p.text)
                    });
                if kind == TokenKind::Comment {
                    span = span.italic();
                } else if kind == TokenKind::Keyword {
                    span = span.font_weight(FontWeight::MEDIUM);
                }
                code_text = code_text.child(span);
            }

            let effective_col_w = col_width_px.unwrap_or(680.0);
            let needs_h_scroll = code_block_needs_h_scroll(&code, effective_col_w, code_size);
            let line_count = code.split('\n').count().max(1);
            let est_body_h = line_count as f32 * (code_size * 1.55 * 1.04) + 28.0;
            let v_scroll_cap = max_block_h.and_then(|col_h| {
                let cap = (col_h - 62.0).max(110.0);
                (est_body_h > cap).then_some(cap)
            });

            view()
                .my(px(8.0))
                .rounded(px(10.0))
                .bg(move || state.palette().field)
                .border_1()
                .border_color(move || state.palette().border_subtle)
                .overflow_hidden()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .px(px(12.0))
                        .py(px(6.0))
                        .border_b_1()
                        .border_color(move || state.palette().border_subtle.opacity(0.65))
                        .child(view().when_some(badge_label, |v, label| {
                            v.child(
                                text(label)
                                    .text_size(px(10.5))
                                    .font_family(MONO_FONT_FAMILY)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(move || state.palette().text_subtle),
                            )
                        }))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(4.0))
                                .px(px(7.0))
                                .py(px(3.0))
                                .rounded(px(6.0))
                                .hover(|s| s.opacity(0.78))
                                .cursor(Cursor::Pointer)
                                .on_press(move || {
                                    copy_to_clipboard(copy_src.clone());
                                    state.show_toast(state.t("copied"), false);
                                })
                                .child(icon(icons::COPY, 12.0, move || {
                                    AdaptiveColor::from(state.palette().text_subtle)
                                }))
                                .child(
                                    text(move || state.t("copy"))
                                        .text_size(px(11.0))
                                        .text_color(move || state.palette().text_subtle),
                                ),
                        ),
                )
                .child({
                    let inner = view().px(px(14.0)).py(px(12.0)).child(code_text);
                    match (needs_h_scroll, v_scroll_cap) {
                        (true, Some(max_h)) => scroll()
                            .max_h(px(max_h))
                            .child(scroll().horizontal().child(inner))
                            .into_element(),
                        (false, Some(max_h)) => scroll().max_h(px(max_h)).child(inner).into_element(),
                        (true, None) => scroll().horizontal().child(inner).into_element(),
                        (false, None) => inner.into_element(),
                    }
                })
                .into_element()
        }

        BlockKind::Table { rows } => {
            let table_key = (state.chapter_idx.get_untracked(), block.index);
            render_table_card(
                state,
                rows,
                table_key,
                plain_arc,
                body_size,
                font_fam,
                gloss_enabled,
                typography_polish,
                col_width_px,
                max_block_h,
            )
            .into_element()
        }

        BlockKind::Image { src, .. } => {
            let uri = normalize_image_uri(&src);
            let natural = probe_image_dimensions(&src);
            let (nat_w, nat_h) = natural
                .map(|(w, h)| (w as f32, h as f32))
                .unwrap_or((640.0, 400.0));
            let max_w = (col_width_px.unwrap_or(680.0) - 8.0).max(120.0);
            let max_h = max_block_h
                .map(|h| 460.0_f32.min(h * 0.72))
                .unwrap_or(460.0);
            let (disp_w, disp_h) = fit_image_size(natural, max_w, max_h);
            let img_src = ImageSrc::from(uri).size(size(px(nat_w), px(nat_h)));
            let click_path = src.clone();
            view()
                .w_full()
                .my(px(10.0))
                .items_center()
                .cursor(Cursor::Pointer)
                .on_press(move || {
                    state
                        .lightbox_image
                        .set(Some(LightboxImage::FilePath(click_path.clone())));
                })
                .child(
                    view()
                        .test_id("reader-image-card")
                        .max_w(relative(1.0))
                        .p(px(4.0))
                        .rounded(px(10.0))
                        .bg(move || {
                            if state.palette().dark {
                                Hsla::from(rgb(0xF5F2EB))
                            } else {
                                transparent_black()
                            }
                        })
                        .child(
                            image(img_src)
                                .w(px(disp_w))
                                .h(px(disp_h))
                                .max_w(relative(1.0))
                                .rounded(px(8.0))
                                .object_fit(ResizeMode::Contain),
                        ),
                )
                .into_element()
        }

        BlockKind::MathFigure {
            png_bytes,
            width,
            height,
            ..
        } => {
            use base64::Engine as _;
            let b64 = base64::engine::general_purpose::STANDARD.encode(png_bytes.as_slice());
            let data_uri = format!("data:image/png;base64,{b64}");
            let click_bytes = png_bytes.clone();
            let max_w = (col_width_px.unwrap_or(680.0) - 16.0).max(120.0);
            let max_h = max_block_h
                .map(|h| 460.0_f32.min(h * 0.72))
                .unwrap_or(460.0);
            let (display_w, display_h) = fit_image_size(
                (width > 0 && height > 0).then_some((width, height)),
                max_w,
                max_h,
            );
            view()
                .my(px(10.0))
                .items_center()
                .cursor(Cursor::Pointer)
                .on_press(move || {
                    state
                        .lightbox_image
                        .set(Some(LightboxImage::PngBytes(click_bytes.clone())));
                })
                .child(
                    view()
                        .p(px(8.0))
                        .rounded(px(10.0))
                        .bg(rgb(0xFFFFFF))
                        .child(
                            image(data_uri)
                                .w(px(display_w))
                                .h(px(display_h))
                                .object_fit(ResizeMode::Contain),
                        ),
                )
                .into_element()
        }

        BlockKind::Paragraph { inlines } => {
            let split_key = (state.chapter_idx.get_untracked(), block.index);
            let is_split = computed(move || state.sentence_split_blocks.get().contains(&split_key));
            let inlines_arc: Arc<[InlineNode]> = Arc::from(inlines);
            let centered = block.centered;
            let continuation = block.continuation;

            dynamic(move || {
                if is_split.get() {
                    render_split_sentences(
                        state,
                        &inlines_arc,
                        &plain_arc,
                        body_size,
                        line_height,
                        font_fam,
                        bold_body,
                        gloss_enabled,
                        typography_polish,
                        false,
                        note_probes,
                    )
                } else {
                    let apply_indent = indent && !centered && !continuation;
                    let kp_rewritten = if typography_polish && justify && !centered {
                        col_width_px.and_then(|cw| {
                            knuth_plass_justify_inlines(
                                &inlines_arc,
                                cw,
                                font_fam,
                                body_size,
                                bold_body,
                                apply_indent,
                            )
                        })
                    } else {
                        None
                    };
                    let active_inlines: &[InlineNode] = kp_rewritten
                        .as_deref()
                        .unwrap_or(&inlines_arc);

                    let mut t = text("")
                        .w_full()
                        .text_size(px(body_size))
                        .line_height(LineHeight::Multiple(line_height))
                        .font_family(font_fam)
                        .text_color(move || state.palette().text)
                        .when(bold_body, |x| x.font_weight(FontWeight::MEDIUM))
                        .when(centered, |x| x.text_center())
                        .when(justify && !centered, |x| x.text_justify());
                    let mut initial_utf16 = 0u32;
                    if apply_indent {
                        t = t.child("\u{3000}\u{3000}");
                        initial_utf16 = 2;
                    }
                    let mut tracker = NoteOffsetTracker::new(initial_utf16);
                    t = push_inlines(
                        t,
                        state,
                        active_inlines,
                        &plain_arc,
                        body_size,
                        font_fam,
                        bold_body,
                        gloss_enabled,
                        typography_polish,
                        note_probes.is_some().then_some(&mut tracker),
                    );
                    if let Some(sink) = note_probes {
                        t = attach_note_text_layout(t, sink, tracker.finish(), body_size);
                    }
                    t.into_element()
                }
            })
            .into_element()
        }
    }
}

/// Render a sentence-split paragraph (`3` 按句拆读): each sentence breathes on its own line
/// with a subtle editorial guide marker, keeping all inline Ruby glosses and highlights intact.
#[allow(clippy::too_many_arguments)]
fn render_split_sentences(
    state: AppState,
    inlines: &[InlineNode],
    plain_arc: &Arc<str>,
    font_size: f32,
    line_height: f32,
    font_fam: &'static str,
    bold_body: bool,
    gloss_enabled: bool,
    typography_polish: bool,
    italic_mode: bool,
    note_probes: Option<NoteProbeSink>,
) -> AnyElement {
    let sentences = split_inlines_into_sentences(inlines);
    let mut seen_notes: HashSet<String> = HashSet::new();
    let mut col = view().gap(px(8.0));
    for sentence in sentences {
        let mut t = text("")
            .flex_1()
            .text_size(px(font_size))
            .line_height(LineHeight::Multiple(line_height))
            .font_family(font_fam)
            .text_color(move || {
                let p = state.palette();
                if italic_mode { p.text_muted } else { p.text }
            })
            .when(bold_body && !italic_mode, |x| x.font_weight(FontWeight::MEDIUM))
            .when(italic_mode, |x| x.italic());
        let mut tracker = NoteOffsetTracker::new(0);
        t = push_inlines(
            t,
            state,
            &sentence,
            plain_arc,
            font_size,
            font_fam,
            bold_body,
            gloss_enabled,
            typography_polish,
            note_probes.is_some().then_some(&mut tracker),
        );
        let sentence_offsets: Vec<(String, u32)> = tracker
            .finish()
            .into_iter()
            .filter(|(id, _)| seen_notes.insert(id.clone()))
            .collect();

        let mut row = view()
            .flex_row()
            .items_start()
            .gap(px(10.0))
            .child(
                view()
                    .w(px(3.0))
                    .h(px((font_size * 0.82).max(10.0)))
                    .mt(px(font_size * 0.42))
                    .rounded(px(999.0))
                    .bg(move || state.palette().accent.opacity(0.45)),
            );

        if let Some((sink_sig, base_top)) = note_probes
            && !sentence_offsets.is_empty()
        {
            let row_top_sig = signal(0.0_f32);
            let local_mids_sig: Signal<Vec<(String, f32)>> = signal(Vec::new());
            let offsets = sentence_offsets;
            t = t.on_text_layout(move |geom: &nsh_core::TextGeometry| {
                let lines = geom.lines();
                if is_collapsed_approx_lines(&lines, font_size) {
                    return;
                }
                let local = resolve_note_mid_ys_from_lines(&lines, &offsets, 0.0, font_size);
                let rt = row_top_sig.get_untracked();
                let shifted: Vec<(String, f32)> = local
                    .iter()
                    .map(|(id, y)| (id.clone(), base_top + rt + *y))
                    .collect();
                local_mids_sig.set(local);
                commit_measured_note_ys(sink_sig, &shifted);
            });
            row = row.on_layout(move |b: &Bounds<Points>| {
                let rt = b.origin.y.0;
                if (row_top_sig.get_untracked() - rt).abs() > 0.5 {
                    row_top_sig.set(rt);
                    let local = local_mids_sig.get_untracked();
                    if !local.is_empty() {
                        let shifted: Vec<(String, f32)> = local
                            .iter()
                            .map(|(id, y)| (id.clone(), base_top + rt + *y))
                            .collect();
                        commit_measured_note_ys(sink_sig, &shifted);
                    }
                }
            });
        }
        col = col.child(row.child(t));
    }
    col.into_element()
}

fn estimate_table_cell_width(text: &str, font_size: f32) -> f32 {
    let mut w = 0.0_f32;
    for ch in text.trim().chars() {
        let adv = if ch == ' ' {
            0.30
        } else if (ch as u32) >= 0x2E80 {
            1.02
        } else if ch.is_ascii_uppercase() || matches!(ch, 'm' | 'w' | '@' | '%') {
            0.70
        } else if matches!(ch, 'i' | 'l' | 'I' | '.' | ',' | ':' | ';' | '\'' | '!' | '|') {
            0.34
        } else {
            0.56
        };
        w += adv * font_size;
    }
    w + 26.0
}

/// Compute exact shared per-column pixel widths across ALL rows of a table so vertical column
/// dividers align pixel-for-pixel from header through every body row.
/// Returns `(col_widths, needs_h_scroll)`.
pub(crate) fn compute_table_column_widths(
    rows: &[TableRowData],
    avail_width: f32,
    cell_font_size: f32,
) -> (Vec<f32>, bool) {
    let col_count = rows.iter().map(|r| r.cells.len()).max().unwrap_or(0);
    if col_count == 0 {
        return (Vec::new(), false);
    }

    let mut natural = vec![72.0_f32; col_count];
    for row in rows {
        for (ci, cell) in row.cells.iter().enumerate() {
            let txt = inlines_plain_text(&cell.inlines);
            let mut est = estimate_table_cell_width(&txt, cell_font_size);
            if cell.is_header {
                est += 6.0;
            }
            let clamped = est.clamp(72.0, 290.0);
            if clamped > natural[ci] {
                natural[ci] = clamped;
            }
        }
    }

    let avail = (avail_width - 2.0).max(240.0);
    let sum: f32 = natural.iter().sum();

    if sum <= avail {
        // Expand columns proportionally so the aligned table fills 100% of the card cleanly.
        let scale = avail / sum.max(1.0);
        let mut widths: Vec<f32> = natural.iter().map(|&w| (w * scale).floor()).collect();
        let used: f32 = widths.iter().sum();
        if let Some(last) = widths.last_mut() {
            *last += (avail - used).max(0.0);
        }
        return (widths, false);
    }

    // Gently compress moderately wide tables so 3–5 column tables fit cleanly without horizontal scroll.
    if sum <= avail * 1.32 {
        let min_floor = 68.0_f32;
        if min_floor * col_count as f32 <= avail {
            let excess_total: f32 = natural.iter().map(|&w| (w - min_floor).max(0.0)).sum();
            let target_excess = (avail - min_floor * col_count as f32).max(0.0);
            let ratio = if excess_total > 0.0 {
                (target_excess / excess_total).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut widths: Vec<f32> = natural
                .iter()
                .map(|&w| (min_floor + (w - min_floor).max(0.0) * ratio).floor())
                .collect();
            let used: f32 = widths.iter().sum();
            if let Some(last) = widths.last_mut() {
                *last += (avail - used).max(0.0);
            }
            return (widths, false);
        }
    }

    (natural, true)
}

/// Estimate the true rendered height of a `BlockKind::Table` card (including outer `my(8px)`,
/// borders, header bar, optional horizontal scrollbar, and multi-line wrapped cells), kept
/// 1:1 synchronized between pagination height measurement and `render_table_card`'s overflow cap.
pub(crate) fn estimate_table_card_height(
    rows: &[TableRowData],
    col_width_px: f32,
    body_size: f32,
) -> f32 {
    if rows.is_empty() {
        return 60.0;
    }
    let cell_font_size = (body_size * 0.88).clamp(12.0, 16.0);
    let (col_widths, needs_h_scroll) =
        compute_table_column_widths(rows, col_width_px, cell_font_size);
    let line_h = cell_font_size * 1.42 * 1.08;
    let mut rows_h = 0.0_f32;
    for (ri, row) in rows.iter().enumerate() {
        let mut max_lines = 1usize;
        for (ci, cell) in row.cells.iter().enumerate() {
            let cell_w = col_widths.get(ci).copied().unwrap_or(110.0);
            let inner_w = (cell_w - 25.0).max(28.0);
            let txt = inlines_plain_text(&cell.inlines);
            let mut lines = 0usize;
            for seg in txt.split('\n') {
                let raw_w = (estimate_table_cell_width(seg, cell_font_size) - 26.0).max(0.0);
                let seg_lines = if raw_w <= inner_w {
                    1
                } else {
                    (raw_w / inner_w).ceil().max(1.0) as usize
                };
                lines += seg_lines;
            }
            if lines > max_lines {
                max_lines = lines;
            }
        }
        let border_h = if ri > 0 { 1.0 } else { 0.0 };
        rows_h += max_lines as f32 * line_h + 17.0 + border_h;
    }
    let chrome_h = 54.0 + if needs_h_scroll { 12.0 } else { 0.0 };
    chrome_h + rows_h
}

/// Editorial Table card with uniform aligned columns, one-click GFM Markdown copy, and
/// automatic numeric bar-chart toggle.
#[allow(clippy::too_many_arguments)]
pub fn render_table_card(
    state: AppState,
    rows: Vec<TableRowData>,
    table_key: (usize, usize),
    plain_arc: Arc<str>,
    body_size: f32,
    font_fam: &'static str,
    gloss_enabled: bool,
    typography_polish: bool,
    col_width_px: Option<f32>,
    max_block_h: Option<f32>,
) -> View {
    let row_count = rows.len();
    let col_count = rows.iter().map(|r| r.cells.len()).max().unwrap_or(0);
    let cell_font_size = (body_size * 0.88).clamp(12.0, 16.0);
    let avail_table_w = col_width_px.unwrap_or(620.0);
    let (col_widths, needs_h_scroll) =
        compute_table_column_widths(&rows, avail_table_w, cell_font_size);
    let est_table_h = estimate_table_card_height(&rows, avail_table_w, body_size);
    let v_scroll_cap = max_block_h.and_then(|mh| {
        if est_table_h > mh - 4.0 {
            Some((mh - 56.0).max(160.0))
        } else {
            None
        }
    });
    let col_widths_arc: Arc<[f32]> = Arc::from(col_widths);
    let total_table_w: f32 = col_widths_arc.iter().sum();

    let md_copy = table_to_markdown(&rows);
    let chart_data = extract_table_chart(&rows).map(Arc::new);
    let has_chart = chart_data.is_some();
    let rows_arc: Arc<[TableRowData]> = Arc::from(rows);
    let is_chart = computed(move || state.chart_table_blocks.get().contains(&table_key));

    view()
        .w_full()
        .my(px(8.0))
        .rounded(px(10.0))
        .bg(move || state.palette().card)
        .border_1()
        .border_color(move || state.palette().border)
        .overflow_hidden()
        // Table editorial header bar
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .px(px(12.0))
                .py(px(6.0))
                .bg(move || state.palette().field.opacity(0.72))
                .border_b_1()
                .border_color(move || state.palette().border_subtle)
                .gap(px(8.0))
                .child(
                    text(move || {
                        format!("{} · {row_count}×{col_count}", state.t("table_label"))
                    })
                    .text_size(px(11.0))
                    .font_family(MONO_FONT_FAMILY)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(move || state.palette().text_subtle),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .when(has_chart, |v| {
                            v.child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(4.0))
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .rounded(px(6.0))
                                    .bg(move || {
                                        if is_chart.get() {
                                            state.palette().accent_soft
                                        } else {
                                            transparent_black()
                                        }
                                    })
                                    .hover(|s| s.opacity(0.8))
                                    .cursor(Cursor::Pointer)
                                    .on_press(move || {
                                        state.toggle_table_chart(table_key.0, table_key.1);
                                    })
                                    .child(dynamic(move || {
                                        let chart_on = is_chart.get();
                                        icon(
                                            if chart_on {
                                                icons::TABLE_GRID
                                            } else {
                                                icons::BAR_CHART
                                            },
                                            12.0,
                                            move || {
                                                let p = state.palette();
                                                AdaptiveColor::from(if chart_on {
                                                    p.accent
                                                } else {
                                                    p.text_subtle
                                                })
                                            },
                                        )
                                        .into_element()
                                    }))
                                    .child(
                                        text(move || {
                                            if is_chart.get() {
                                                state.t("table_view")
                                            } else {
                                                state.t("chart_view")
                                            }
                                        })
                                        .text_size(px(11.0))
                                        .text_color(move || {
                                            let p = state.palette();
                                            if is_chart.get() {
                                                p.accent
                                            } else {
                                                p.text_subtle
                                            }
                                        }),
                                    ),
                            )
                        })
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(4.0))
                                .px(px(8.0))
                                .py(px(3.0))
                                .rounded(px(6.0))
                                .hover(|s| s.opacity(0.8))
                                .cursor(Cursor::Pointer)
                                .on_press(move || {
                                    copy_to_clipboard(md_copy.clone());
                                    state.show_toast(state.t("copied_markdown"), false);
                                })
                                .child(icon(icons::COPY, 12.0, move || {
                                    AdaptiveColor::from(state.palette().text_subtle)
                                }))
                                .child(
                                    text(move || state.t("copy_markdown"))
                                        .text_size(px(11.0))
                                        .text_color(move || state.palette().text_subtle),
                                ),
                        ),
                ),
        )
        // Table grid OR native horizontal bar chart
        .child(dynamic(move || {
            if is_chart.get()
                && let Some(ref chart) = chart_data
            {
                return render_table_bar_chart(state, chart).into_element();
            }
            let plain_for_cells = plain_arc.clone();
            let widths = col_widths_arc.clone();
            let grid_rows = view()
                .when(!needs_h_scroll, |v| v.w_full())
                .when(needs_h_scroll, |v| v.w(px(total_table_w)))
                .children(rows_arc.iter().enumerate().map(|(ri, row)| {
                    let is_striped = ri % 2 == 0 && ri > 0;
                    let row_is_header = row.cells.first().is_some_and(|c| c.is_header);
                    view()
                        .w_full()
                        .flex_row()
                        .items_stretch()
                        .when(ri > 0, |v| {
                            v.border_t_1()
                                .border_color(move || state.palette().border_subtle)
                        })
                        .children((0..col_count).map(|ci| {
                            let cell_w = widths.get(ci).copied().unwrap_or(110.0);
                            let cell_opt = row.cells.get(ci);
                            let is_header = cell_opt.map_or(row_is_header, |c| c.is_header);
                            let mut t = text("")
                                .w_full()
                                .text_size(px(cell_font_size))
                                .line_height(LineHeight::Multiple(1.42))
                                .font_family(font_fam)
                                .text_color(move || state.palette().text)
                                .when(is_header, |x| x.font_weight(FontWeight::SEMIBOLD));
                            if let Some(cell) = cell_opt {
                                t = push_inlines(
                                    t,
                                    state,
                                    &cell.inlines,
                                    &plain_for_cells,
                                    cell_font_size,
                                    font_fam,
                                    is_header,
                                    gloss_enabled,
                                    typography_polish,
                                    None,
                                );
                            }
                            view()
                                .w(px(cell_w))
                                .flex_shrink(0.0)
                                .px(px(12.0))
                                .py(px(8.0))
                                .bg(move || {
                                    let p = state.palette();
                                    if is_header {
                                        p.field
                                    } else if is_striped {
                                        p.field.opacity(0.28)
                                    } else {
                                        p.card
                                    }
                                })
                                .when(ci > 0, |v| {
                                    v.border_l_1()
                                        .border_color(move || state.palette().border_subtle)
                                })
                                .child(t)
                        }))
                }));

            match (needs_h_scroll, v_scroll_cap) {
                (true, Some(max_h)) => scroll()
                    .max_h(px(max_h))
                    .child(scroll().horizontal().child(grid_rows))
                    .into_element(),
                (false, Some(max_h)) => scroll().max_h(px(max_h)).child(grid_rows).into_element(),
                (true, None) => scroll().horizontal().child(grid_rows).into_element(),
                (false, None) => grid_rows.into_element(),
            }
        }))
}

fn chart_series_color(state: AppState, idx: usize) -> Hsla {
    let p = state.palette();
    match idx % 4 {
        0 => p.accent,
        1 => p.info,
        2 => p.amber,
        _ => hsla(0.78, 0.36, if p.dark { 0.62 } else { 0.48 }, 1.0),
    }
}

/// Native editorial grouped horizontal bar chart rendered directly from parsed `TableChartData`.
fn render_table_bar_chart(state: AppState, chart: &TableChartData) -> View {
    let max_abs = chart.max_abs.max(1e-9);
    view()
        .p(px(14.0))
        .gap(px(12.0))
        // Legend
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(12.0))
                .children(chart.series_names.iter().enumerate().map(|(si, name)| {
                    let s_name = name.clone();
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            view()
                                .w(px(9.0))
                                .h(px(9.0))
                                .rounded(px(3.0))
                                .bg(move || chart_series_color(state, si)),
                        )
                        .child(
                            text(s_name)
                                .text_size(px(11.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || state.palette().text_muted),
                        )
                })),
        )
        // Category bars
        .child(
            view()
                .gap(px(10.0))
                .children(chart.categories.iter().map(|cat| {
                    let label = cat.label.clone();
                    let vals = cat.values.clone();
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            text(label)
                                .w(px(120.0))
                                .flex_shrink(0.0)
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || state.palette().text)
                                .truncate(),
                        )
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .gap(px(4.0))
                                .children(vals.into_iter().enumerate().filter_map(|(si, entry)| {
                                    let (val, raw_label) = entry?;
                                    let frac = ((val.abs() / max_abs) as f32).clamp(0.02, 1.0);
                                    Some(
                                        view()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(8.0))
                                            .child(
                                                view()
                                                    .flex_1()
                                                    .h(px(12.0))
                                                    .rounded(px(999.0))
                                                    .bg(move || state.palette().field)
                                                    .overflow_hidden()
                                                    .child(
                                                        view()
                                                            .h_full()
                                                            .w(percentage(frac))
                                                            .min_w(px(6.0))
                                                            .rounded(px(999.0))
                                                            .bg(move || {
                                                                chart_series_color(state, si)
                                                            }),
                                                    ),
                                            )
                                            .child(
                                                text(raw_label)
                                                    .w(px(64.0))
                                                    .text_right()
                                                    .text_size(px(11.5))
                                                    .font_family(MONO_FONT_FAMILY)
                                                    .text_color(move || {
                                                        state.palette().text_muted
                                                    })
                                                    .truncate(),
                                            ),
                                    )
                                })),
                        )
                })),
        )
}

fn node_first_char(node: &InlineNode) -> Option<char> {
    match node {
        InlineNode::Text { text, .. } => text.chars().next(),
        InlineNode::Ruby { word, .. } => word.chars().next(),
        InlineNode::MathFormula { copy_text, .. } => copy_text.chars().next(),
        _ => None,
    }
}

fn node_last_char(node: &InlineNode) -> Option<char> {
    match node {
        InlineNode::Text { text, .. } => text.chars().next_back(),
        InlineNode::Ruby { word, .. } => word.chars().next_back(),
        InlineNode::MathFormula { copy_text, .. } => copy_text.chars().next_back(),
        _ => None,
    }
}

/// Tracks exact UTF-16 code unit offsets of every emitted text run and inline attachment inside
/// a `Text` block so `Text::on_text_layout` (`TextGeometry::lines()`) can map each `note_id`
/// directly to the real CoreText / Android StaticLayout `TextLine` containing its first visible
/// glyph.
struct NoteOffsetTracker {
    utf16_cursor: u32,
    anchored: BTreeMap<String, u32>,
    fallback: BTreeMap<String, u32>,
}

impl NoteOffsetTracker {
    fn new(initial_utf16: u32) -> Self {
        Self {
            utf16_cursor: initial_utf16,
            anchored: BTreeMap::new(),
            fallback: BTreeMap::new(),
        }
    }

    fn advance_units(&mut self, units: u32) {
        self.utf16_cursor = self.utf16_cursor.saturating_add(units);
    }

    fn record_attachment(&mut self, anchors: &[(String, String)]) {
        for (nid, _) in anchors {
            self.anchored
                .entry(nid.clone())
                .or_insert(self.utf16_cursor);
            self.fallback
                .entry(nid.clone())
                .or_insert(self.utf16_cursor);
        }
        self.advance_units(1);
    }

    fn record_text(&mut self, anchors: &[(String, String)], s: &str) {
        if !anchors.is_empty() {
            let non_ws_delta = first_non_ws_utf16(s);
            for (nid, _) in anchors {
                self.fallback
                    .entry(nid.clone())
                    .or_insert(self.utf16_cursor);
                if let Some(delta) = non_ws_delta {
                    self.anchored
                        .entry(nid.clone())
                        .or_insert(self.utf16_cursor.saturating_add(delta));
                }
            }
        }
        self.advance_units(s.encode_utf16().count() as u32);
    }

    fn finish(self) -> Vec<(String, u32)> {
        let mut out = Vec::with_capacity(self.fallback.len());
        for (id, fb) in self.fallback {
            let offset = self.anchored.get(&id).copied().unwrap_or(fb);
            out.push((id, offset));
        }
        out
    }
}

fn first_non_ws_utf16(s: &str) -> Option<u32> {
    let mut u16_pos = 0u32;
    for ch in s.chars() {
        if !ch.is_whitespace() && ch != '\u{200A}' && ch != '\u{2009}' && ch != '\u{2060}' {
            return Some(u16_pos);
        }
        u16_pos = u16_pos.saturating_add(ch.len_utf16() as u32);
    }
    None
}

/// Compute the exact optical vertical midline (y-down, in `text()` content-box coordinates) of a
/// laid-out `TextLine` directly from real platform typographic metrics (`y`, `ascender`,
/// `cap_height`, `x_height`).
///
/// On macOS CoreText (`line.y = layout.height - origin.y - ascent`) and Android StaticLayout
/// (`line.y = getLineTop()`, `line.ascender = -getLineAscent()`), `line.y + line.ascender` equals
/// the exact glyph baseline even when generous line-height leading or tall inline Ruby glosses
/// inflate `line.ascender` upward.
pub fn text_line_optical_mid_y(line: &nsh_core::TextLine, font_size: f32) -> f32 {
    let baseline_y = line.y.0 + line.ascender.0;
    // Clamp cap_height & x_height so attachment-inflated fallback metrics can never skew center.
    let cap = line.cap_height.0.min(font_size * 0.85);
    let xh = line.x_height.0.min(font_size * 0.65);
    let center_above_baseline = if cap > 0.5 && xh > 0.5 {
        // Exact optical axis between lowercase x-height center (0.5 * xh) and uppercase /
        // highlight-box center (0.5 * cap) — dead-center for Latin serif/sans and CJK alike.
        (cap + xh) * 0.25
    } else if cap > 0.5 {
        cap * 0.45
    } else if xh > 0.5 {
        xh * 0.60
    } else {
        font_size * 0.30
    };
    (baseline_y - center_above_baseline).max(0.0)
}

/// Map each `(note_id, utf16_anchor_offset)` onto the exact laid-out `TextLine` containing that
/// UTF-16 code unit and return `(note_id, block_local_optical_mid_y)`.
pub fn resolve_note_mid_ys_from_lines(
    lines: &[nsh_core::TextLine],
    note_offsets: &[(String, u32)],
    top_offset: f32,
    font_size: f32,
) -> Vec<(String, f32)> {
    if lines.is_empty() || note_offsets.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(note_offsets.len());
    for (id, offset) in note_offsets {
        let line = lines
            .iter()
            .find(|l| l.start <= *offset && *offset < l.end)
            .or_else(|| lines.iter().rfind(|l| l.start <= *offset))
            .unwrap_or(&lines[0]);
        let mid_y = top_offset + text_line_optical_mid_y(line, font_size);
        if mid_y.is_finite() {
            out.push((id.clone(), mid_y));
        }
    }
    out
}

/// Detect `nsh_core::ApproxTextEngine`'s synthetic single-line placeholder on wrapped multi-line
/// text (`lines.len() == 1`, `cap_height == 0`, text run wider than `line.width`) so headless
/// test runs do not collapse multi-line notes onto line 0. Real platform engines (CoreText,
/// Android StaticLayout, Pango, DirectWrite) always return `false`.
fn is_collapsed_approx_lines(lines: &[nsh_core::TextLine], font_size: f32) -> bool {
    lines.len() == 1
        && lines[0].cap_height.0 <= 0.1
        && lines[0].width.0 > 1.0
        && (lines[0].end.saturating_sub(lines[0].start) as f32) * (font_size * 0.55)
            > lines[0].width.0 * 1.05
}

fn commit_measured_note_ys(sig: Signal<BTreeMap<String, f32>>, updates: &[(String, f32)]) {
    if updates.is_empty() {
        return;
    }
    let changed = {
        let map = sig.get_untracked();
        updates
            .iter()
            .any(|(id, mid_y)| map.get(id).is_none_or(|prev| (*prev - *mid_y).abs() > 0.5))
    };
    if changed {
        sig.update(|map| {
            for (id, mid_y) in updates {
                map.insert(id.clone(), *mid_y);
            }
        });
    }
}

fn attach_note_text_layout(
    t: Text,
    sink: NoteProbeSink,
    note_offsets: Vec<(String, u32)>,
    font_size: f32,
) -> Text {
    if note_offsets.is_empty() {
        return t;
    }
    let (sig, top_offset) = sink;
    t.on_text_layout(move |geom: &nsh_core::TextGeometry| {
        let lines = geom.lines();
        if is_collapsed_approx_lines(&lines, font_size) {
            return;
        }
        let resolved = resolve_note_mid_ys_from_lines(&lines, &note_offsets, top_offset, font_size);
        commit_measured_note_ys(sig, &resolved);
    })
}

#[allow(clippy::too_many_arguments)]
fn push_inlines(
    mut parent: Text,
    state: AppState,
    inlines: &[InlineNode],
    block_plain: &Arc<str>,
    font_size: f32,
    font_fam: &'static str,
    bold_default: bool,
    gloss_enabled: bool,
    typography_polish: bool,
    mut tracker: Option<&mut NoteOffsetTracker>,
) -> Text {
    for (idx, node) in inlines.iter().enumerate() {
        let prev_ch = idx
            .checked_sub(1)
            .and_then(|p| inlines.get(p))
            .and_then(node_last_char);
        let next_ch = inlines.get(idx + 1).and_then(node_first_char);
        parent = push_inline(
            parent,
            state,
            node.clone(),
            block_plain,
            font_size,
            font_fam,
            bold_default,
            gloss_enabled,
            typography_polish,
            prev_ch,
            next_ch,
            tracker.as_deref_mut(),
        );
    }
    parent
}

#[allow(clippy::too_many_arguments)]
fn push_inline(
    mut parent: Text,
    state: AppState,
    node: InlineNode,
    block_plain: &Arc<str>,
    font_size: f32,
    font_fam: &'static str,
    bold_default: bool,
    gloss_enabled: bool,
    typography_polish: bool,
    prev_char: Option<char>,
    next_char: Option<char>,
    tracker: Option<&mut NoteOffsetTracker>,
) -> Text {
    match node {
        InlineNode::LineBreak => {
            if let Some(tr) = tracker {
                tr.advance_units(1);
            }
            parent.child("\n")
        }

        InlineNode::InlineImage { src, .. } => {
            if let Some(tr) = tracker {
                tr.advance_units(1);
            }
            let uri = normalize_image_uri(&src);
            let (nat_w, nat_h) = probe_image_dimensions(&src)
                .map(|(w, h)| (w as f32, h as f32))
                .unwrap_or((font_size * 1.15, font_size * 1.15));
            let disp_h = (font_size * 1.15).min(nat_h.max(font_size * 0.85));
            let disp_w = if nat_h > 0.0 {
                (disp_h * (nat_w / nat_h)).clamp(font_size * 0.55, font_size * 6.0)
            } else {
                disp_h
            };
            let img_src = ImageSrc::from(uri).size(size(px(nat_w), px(nat_h)));
            parent.child(
                image(img_src)
                    .w(px(disp_w))
                    .h(px(disp_h))
                    .object_fit(ResizeMode::Contain),
            )
        }

        InlineNode::MathFormula {
            svg: svg_markup,
            width_em,
            height_em,
            copy_text,
            ..
        } => {
            if let Some(tr) = tracker {
                tr.advance_units(1);
            }
            let w = (width_em * font_size).clamp(12.0, 600.0);
            let h = (height_em * font_size).clamp(font_size * 0.9, 140.0);
            parent.child(
                view()
                    .align_middle()
                    .copy_text(copy_text)
                    .px(px(2.0))
                    .items_center()
                    .justify_center()
                    .child(
                        svg(ImageSrc::svg_markup(&svg_markup))
                            .w(px(w))
                            .h(px(h))
                            .text_color(move || AdaptiveColor::from(state.palette().text)),
                    ),
            )
        }

        InlineNode::Ruby {
            word,
            lemma,
            gloss,
            style,
            byte_offset,
        } => {
            if !gloss_enabled {
                if let Some(tr) = tracker {
                    tr.record_text(&style.note_anchors, &word);
                }
                let mut span = text(word)
                    .when(style.bold || bold_default, |t| {
                        t.font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(style.italic, |t| t.italic());
                if !style.note_anchors.is_empty() || style.highlight.is_some() {
                    let note_anchors = style.note_anchors;
                    let base_hl = style.highlight;
                    span = span.bg(move || {
                        resolve_inline_bg(state, &note_anchors, base_hl.as_deref())
                    });
                }
                return parent.child(span);
            }

            if let Some(tr) = tracker {
                tr.record_attachment(&style.note_anchors);
            }
            let plain_for_click = block_plain.clone();
            let word_click = word.clone();
            let lemma_click = lemma.clone();
            let gloss_click = gloss.clone();
            let lemma_check = lemma.clone();
            let word_lower = word.to_ascii_lowercase();
            let gloss_empty = gloss.trim().is_empty();
            let gloss_shared = SharedString::from(gloss);
            let hl_color_row = style.highlight.clone();
            let hl_color_pill = style.highlight.clone();
            let ruby_note_anchors_row = style.note_anchors.clone();
            let ruby_note_anchors_pill = style.note_anchors.clone();

            // Inline ruby widget anchored via `align_text_bottom` so the bottom English word
            // aligns pixel-for-pixel with the surrounding text baseline while the Chinese gloss
            // rises cleanly above it and expands line ascent upward (zero downward sinking).
            // Zero outer horizontal padding + full-width bottom highlight band guarantee a
            // seamless, gap-free highlight strip across glossed words (even when the Chinese
            // gloss above is wider than the English word).
            let ruby_el = view()
                .align_text_bottom()
                .copy_text(word.clone())
                .items_center()
                .cursor(Cursor::Pointer)
                .on_press(move || {
                    let ctx = context_sentence(&plain_for_click, byte_offset);
                    state.open_word_card(
                        word_click.clone(),
                        lemma_click.clone(),
                        gloss_click.clone(),
                        ctx,
                    );
                })
                .child(
                    // Top gloss pill (horizontal margin separates adjacent gloss pills cleanly
                    // above the line without creating blank gaps in the highlight band below).
                    view()
                        .px(px(3.0))
                        .mx(px(1.0))
                        .mb(px(1.0))
                        .rounded(px(3.0))
                        .bg(move || {
                            if gloss_empty || state.silenced_lemmas.get().contains(&lemma_check) {
                                transparent_black()
                            } else {
                                state.palette().gloss_bg.unwrap_or(transparent_black())
                            }
                        })
                        .child(
                            text({
                                let lemma_txt = lemma;
                                move || {
                                    if gloss_empty
                                        || state.silenced_lemmas.get().contains(&lemma_txt)
                                    {
                                        SharedString::from(" ")
                                    } else {
                                        gloss_shared.clone()
                                    }
                                }
                            })
                            .text_size(move || px(state.settings.get().gloss_font_size))
                            .line_height(LineHeight::Multiple(1.1))
                            .text_color(move || state.palette().gloss_fg),
                        ),
                )
                .child(
                    // Full-width bottom highlight strip: fuses edge-to-edge with surrounding
                    // highlighted text spans (0px gap, square corners) whenever highlighted or
                    // illuminated by an active/hovered note dash.
                    view()
                        .w_full()
                        .items_center()
                        .bg(move || {
                            let p = state.palette();
                            if let Some(tint) =
                                active_note_tint(state, &ruby_note_anchors_row, p.dark)
                            {
                                return tint;
                            }
                            if let Some(ref c) = hl_color_row {
                                return p.highlight_fill(c);
                            }
                            transparent_black()
                        })
                        .child(
                            // Standalone pill for active word-card selection or theme `word_bg`
                            // when the word is NOT inside a continuous highlight band.
                            view()
                                .rounded(px(3.0))
                                .bg(move || {
                                    let p = state.palette();
                                    if active_note_tint(state, &ruby_note_anchors_pill, p.dark)
                                        .is_some()
                                        || hl_color_pill.is_some()
                                    {
                                        return transparent_black();
                                    }
                                    let is_active = state
                                        .active_word_card_word
                                        .get()
                                        .is_some_and(|w| w.as_ref() == word_lower);
                                    if is_active {
                                        p.info_soft
                                    } else {
                                        p.word_bg.unwrap_or(transparent_black())
                                    }
                                })
                                .child(
                                    text(word)
                                        .text_size(px(font_size))
                                        .font_family(font_fam)
                                        .when(style.bold || bold_default, |t| {
                                            t.font_weight(FontWeight::SEMIBOLD)
                                        })
                                        .when(style.italic, |t| t.italic())
                                        .text_color(move || {
                                            let p = state.palette();
                                            p.word_fg.unwrap_or(p.text)
                                        }),
                                ),
                        ),
                );
            parent.child(ruby_el)
        }

        InlineNode::Text { text: content, style, .. } => {
            if style.code {
                if let Some(tr) = tracker {
                    tr.record_text(&style.note_anchors, &content);
                }
                parent = parent.child(
                    text(content)
                        .font_family(MONO_FONT_FAMILY)
                        .text_size(px(font_size * 0.86))
                        .bg(move || state.palette().field)
                        .text_color(move || state.palette().accent),
                );
                return parent;
            }

            // Render short `#fragment` footnote/reference markers (e.g. `[1]`, `1`, `*`) as
            // crisp inline superscript pills with an exact clickable hit-target.
            if let Some(ref href) = style.link
                && href.contains('#')
                && content.trim().chars().count() <= 8
            {
                if let Some(tr) = tracker {
                    tr.record_attachment(&style.note_anchors);
                }
                let target_href = href.clone();
                let label = content.trim().to_string();
                let badge = view()
                    .align_text_bottom()
                    .copy_text(label.clone())
                    .px(px(4.0))
                    .py(px(0.5))
                    .mx(px(1.5))
                    .rounded(px(4.0))
                    .bg(move || state.palette().accent_soft)
                    .hover(|s| s.opacity(0.78))
                    .cursor(Cursor::Pointer)
                    .on_press(move || handle_link_press(state, &target_href))
                    .child(
                        text(label)
                            .text_size(px((font_size * 0.78).max(10.0)))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(move || state.palette().accent),
                    );
                return parent.child(badge);
            }

            let has_bg = !style.note_anchors.is_empty() || style.highlight.is_some();
            if typography_polish {
                let runs = format_cjk_typography_runs(&content, prev_char, next_char);
                let mut tr_opt = tracker;
                for run in runs {
                    if let Some(tr) = tr_opt.as_deref_mut() {
                        tr.record_text(&style.note_anchors, &run.text);
                    }
                    let mut span = text(run.text);
                    if run.squeeze_em != 0.0 {
                        span = span.letter_spacing(px(run.squeeze_em * font_size));
                    }
                    if style.bold {
                        span = span.font_weight(FontWeight::BOLD);
                    }
                    if style.italic {
                        span = span.italic();
                    }
                    if has_bg {
                        let note_anchors = style.note_anchors.clone();
                        let base_hl = style.highlight.clone();
                        span = span.bg(move || {
                            resolve_inline_bg(state, &note_anchors, base_hl.as_deref())
                        });
                    }
                    if let Some(ref href) = style.link {
                        let target_href = href.clone();
                        span = span
                            .text_color(move || state.palette().accent)
                            .cursor(Cursor::Pointer)
                            .on_press(move || handle_link_press(state, &target_href));
                    }
                    parent = parent.child(span);
                }
            } else {
                if let Some(tr) = tracker {
                    tr.record_text(&style.note_anchors, &content);
                }
                let mut span = text(content);
                if style.bold {
                    span = span.font_weight(FontWeight::BOLD);
                }
                if style.italic {
                    span = span.italic();
                }
                if has_bg {
                    let note_anchors = style.note_anchors.clone();
                    let base_hl = style.highlight.clone();
                    span = span.bg(move || {
                        resolve_inline_bg(state, &note_anchors, base_hl.as_deref())
                    });
                }
                if let Some(ref href) = style.link {
                    let target_href = href.clone();
                    span = span
                        .text_color(move || state.palette().accent)
                        .cursor(Cursor::Pointer)
                        .on_press(move || handle_link_press(state, &target_href));
                }
                parent = parent.child(span);
            }
            parent
        }
    }
}

fn active_note_tint(
    state: AppState,
    note_anchors: &[(String, String)],
    dark: bool,
) -> Option<Hsla> {
    if note_anchors.is_empty() {
        return None;
    }
    let hovered = state.hovered_note_id.get();
    if let Some(ref hid) = hovered
        && let Some((_, col)) = note_anchors.iter().find(|(id, _)| id == hid)
    {
        return Some(note_ink_tint(col, dark));
    }
    let active = state.active_note_id.get();
    if let Some(ref aid) = active
        && let Some((_, col)) = note_anchors.iter().find(|(id, _)| id == aid)
    {
        return Some(note_ink_tint(col, dark));
    }
    None
}

fn resolve_inline_bg(
    state: AppState,
    note_anchors: &[(String, String)],
    base_hl: Option<&str>,
) -> Hsla {
    let p = state.palette();
    if let Some(tint) = active_note_tint(state, note_anchors, p.dark) {
        return tint;
    }
    if let Some(hl) = base_hl {
        p.highlight_fill(hl)
    } else {
        transparent_black()
    }
}

fn handle_link_press(state: AppState, href: &str) {
    let trimmed = href.trim();
    if trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("mailto:")
    {
        open_external_url(trimmed);
        return;
    }
    let Some(handle) = state.reader_book.get_untracked() else {
        return;
    };
    let cur_ch = state.chapter_idx.get_untracked();
    let gloss_enabled = state.settings.get_untracked().gloss_enabled;

    let (path_part, frag_part) = match trimmed.split_once('#') {
        Some((p, f)) => (p, Some(f)),
        None => (trimmed, None),
    };

    let (target_ch, figure_img) = {
        let book = handle.inner.read().unwrap();
        let fig = frag_part.and_then(|frag| {
            book.chapters
                .get(cur_ch)
                .and_then(|ch| ch.figure_targets.get(frag).cloned())
        });
        let ch = if path_part.is_empty() {
            Some(cur_ch)
        } else {
            let needle = path_part.rsplit('/').next().unwrap_or(path_part);
            book.chapters
                .iter()
                .position(|c| c.source_path.ends_with(needle))
        };
        (ch, fig)
    };

    if let Some(img) = figure_img {
        state.lightbox_image.set(Some(LightboxImage::FilePath(img)));
        return;
    }

    let Some(ch_idx) = target_ch else {
        return;
    };

    // Torto-inspired in-place Footnote / Figure / Table preview for `#fragment` links:
    // lets the reader read a footnote or inspect a referenced figure without losing their place.
    if let Some(frag) = frag_part
        && !frag.is_empty()
    {
        let target_blocks = handle.chapter_blocks_cached(ch_idx, gloss_enabled);
        if let Some(blk) = target_blocks
            .iter()
            .find(|b| b.anchors.iter().any(|a| a.eq_ignore_ascii_case(frag)))
        {
            match &blk.kind {
                BlockKind::Image { src, .. } => {
                    state
                        .lightbox_image
                        .set(Some(LightboxImage::FilePath(src.clone())));
                    return;
                }
                BlockKind::MathFigure { png_bytes, .. } => {
                    state
                        .lightbox_image
                        .set(Some(LightboxImage::PngBytes(png_bytes.clone())));
                    return;
                }
                BlockKind::Table { .. } => {
                    state.table_preview.set(Some(TablePreviewState {
                        title: format!("#{frag}"),
                        block: blk.clone(),
                    }));
                    return;
                }
                _ => {
                    let plain = blk.plain_text.trim();
                    let fl = frag.to_ascii_lowercase();
                    let looks_like_note = fl.contains("fn")
                        || fl.contains("note")
                        || fl.contains("ftn")
                        || fl.contains("ref")
                        || fl.contains("bib")
                        || fl.contains("cite")
                        || fl.contains("end")
                        || (ch_idx == cur_ch && plain.chars().count() <= 1400)
                        || (ch_idx != cur_ch && plain.chars().count() <= 900);
                    if !plain.is_empty() && looks_like_note {
                        state.open_footnote_preview(
                            format!("#{frag}"),
                            plain.to_string(),
                            ch_idx,
                            blk.index,
                        );
                        return;
                    }
                    state.goto_chapter_block(ch_idx, blk.index);
                    return;
                }
            }
        }
    }

    state.goto_chapter(ch_idx);
}
