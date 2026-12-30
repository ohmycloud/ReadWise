//! All Reader floating popovers & overlays:
//! TOC, Bookmarks, Highlights & Notes (with Note Composer), In-Book Search,
//! live `aA` Customise (Theme / Text / Glosses), Offline Word Card, Selection Action Toolbar,
//! and Full-Screen Image Lightbox.

use nsh_core::LineHeight;
use nsh_core::prelude::*;
use readwise_core::settings::{ReaderColumns, ReaderSpacing, ReaderTextWidth, ReaderTurnMode};
use readwise_core::themes::quick_favorite_themes;

use crate::icons::{self, icon};
use crate::palette::{
    AppPalette, DEFAULT_READER_FONT_SIZE, highlight_color_name_for_slot, is_m3_mobile,
    note_ink_color,
};
use crate::services::html_blocks::select_active_toc_entry;
use crate::services::location::{ReaderLocation, split_note_content};
use crate::services::tts::speak_text;
use crate::state::{
    AppState, CustomiseTab, FocusStyle, LightboxImage, ReaderPopover,
};
use crate::ui::components::{
    copy_to_clipboard, editorial_slider, font_picker_dropdown, ghost_btn, gloss_bg_row,
    gloss_color_row, gloss_live_preview, highlight_color_row, icon_btn, m3_bottom_sheet,
    m3_segmented_bar, m3_segmented_item, m3_tonal_icon_circle, modal_shell,
    note_dash_thickness_control, open_external_url,
    pen_color_row, pill_chip, primary_btn, secondary_btn, segmented_option, segmented_strip,
    text_field, word_bg_row, word_color_row,
};

pub fn active_reader_popover(state: AppState) -> Overlay {
    let kind = state.reader_popover.get_untracked();
    let close = move || state.reader_popover.set(ReaderPopover::None);

    let panel_body = match kind {
        ReaderPopover::Toc => toc_panel(state),
        ReaderPopover::Bookmarks => bookmarks_panel(state),
        ReaderPopover::Notes => notes_panel(state),
        ReaderPopover::Search => search_panel(state),
        ReaderPopover::Customise => customise_panel(state),
        ReaderPopover::Tools => reader_tools_sheet_panel(state),
        ReaderPopover::None => view().into_element(),
    };

    if is_m3_mobile() {
        let ratio = match kind {
            ReaderPopover::Tools => 0.48,
            ReaderPopover::Customise => 0.72,
            _ => 0.80,
        };
        return m3_bottom_sheet(
            state,
            ratio,
            close,
            view()
                .flex_1()
                .w_full()
                .h(move || {
                    let max_h = (window().height.0 * ratio - 26.0).max(240.0);
                    let target = match kind {
                        ReaderPopover::Tools => 270.0,
                        ReaderPopover::Customise => match state.customise_tab.get() {
                            CustomiseTab::Theme => 400.0,
                            CustomiseTab::Text => 580.0,
                            CustomiseTab::Glosses => {
                                if state.settings.get().gloss_enabled {
                                    520.0
                                } else {
                                    300.0
                                }
                            }
                        },
                        _ => max_h,
                    };
                    px(max_h.min(target))
                })
                .child(panel_body),
        );
    }

    let panel_w = match kind {
        ReaderPopover::Customise => 368.0_f32,
        ReaderPopover::Notes => 420.0_f32,
        _ => 360.0_f32,
    };
    let anchor_left = matches!(
        kind,
        ReaderPopover::Toc | ReaderPopover::Bookmarks | ReaderPopover::Notes
    );

    overlay()
        .inset_0()
        .child(
            view()
                .absolute()
                .inset_0()
                .bg(move || state.palette().scrim.opacity(0.32))
                .on_press(close),
        )
        .child(
            view()
                .absolute()
                .top(px(54.0))
                .when(anchor_left, |v| v.left(px(18.0)))
                .when(!anchor_left, |v| v.right(px(18.0)))
                .w(move || px((window().width.0 - 36.0).clamp(280.0, panel_w)))
                .h(move || {
                    let avail = (window().height.0 - 76.0).max(260.0);
                    let nominal = match kind {
                        ReaderPopover::Customise => match state.customise_tab.get() {
                            CustomiseTab::Theme => 430.0,
                            CustomiseTab::Text => 695.0,
                            CustomiseTab::Glosses => {
                                if state.settings.get().gloss_enabled {
                                    585.0
                                } else {
                                    320.0
                                }
                            }
                        },
                        _ => 540.0,
                    };
                    px(avail.min(nominal))
                })
                .rounded(px(16.0))
                .bg(move || state.palette().popover)
                .border_1()
                .border_color(move || state.palette().border)
                .shadow_lg()
                .overflow_hidden()
                .child(panel_body),
        )
}

/// Option A Warm Editorial M3 Reader Tools Bottom Sheet (launched via `⋮` in mobile reader bar).
fn reader_tools_sheet_panel(state: AppState) -> AnyElement {
    let tool_tile = |svg_icon: &'static str,
                     label_key: &'static str,
                     active: Box<dyn Fn() -> bool>,
                     on_click: Box<dyn Fn()>| {
        view()
            .flex_1()
            .min_w(px(96.0))
            .py(px(14.0))
            .px(px(10.0))
            .gap(px(8.0))
            .rounded(px(18.0))
            .items_center()
            .justify_center()
            .bg(move || {
                let m3 = state.palette().m3;
                if active() {
                    m3.primary_container
                } else {
                    m3.surface_container_low
                }
            })
            .hover(|s| s.opacity(0.9))
            .active(|s| s.opacity(0.76))
            .cursor(Cursor::Pointer)
            .on_press(move || on_click())
            .child(icon(svg_icon, 21.0, move || {
                AdaptiveColor::from(state.palette().m3.primary)
            }))
            .child(
                text(move || state.t(label_key))
                    .text_size(px(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(move || state.palette().m3.on_surface)
                    .number_of_lines(1),
            )
    };

    view()
        .flex_1()
        .w_full()
        .px(px(18.0))
        .pb(px(16.0))
        .gap(px(14.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(move || state.t("reader_tools"))
                        .text_size(px(17.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(move || state.palette().m3.on_surface),
                )
                .child(icon_btn(state, icons::CLOSE, 16.0, false, move || {
                    state.reader_popover.set(ReaderPopover::None);
                })),
        )
        .child(
            view()
                .flex_row()
                .gap(px(10.0))
                .child(tool_tile(
                    icons::LIST,
                    "contents",
                    Box::new(|| false),
                    Box::new(move || state.reader_popover.set(ReaderPopover::Toc)),
                ))
                .child(tool_tile(
                    icons::BOOKMARK,
                    "bookmarks",
                    Box::new(|| false),
                    Box::new(move || state.reader_popover.set(ReaderPopover::Bookmarks)),
                ))
                .child(tool_tile(
                    icons::NOTES,
                    "notes",
                    Box::new(|| false),
                    Box::new(move || state.reader_popover.set(ReaderPopover::Notes)),
                )),
        )
        .child(
            view()
                .flex_row()
                .gap(px(10.0))
                .child(tool_tile(
                    icons::SEARCH,
                    "in_book_search",
                    Box::new(|| false),
                    Box::new(move || state.reader_popover.set(ReaderPopover::Search)),
                ))
                .child(tool_tile(
                    icons::SPARKLES,
                    "reader_ai",
                    Box::new(move || state.reader_ai_open.get()),
                    Box::new(move || {
                        state.reader_popover.set(ReaderPopover::None);
                        state.reader_ai_open.set(true);
                    }),
                ))
                .child(tool_tile(
                    icons::FOCUS_TARGET,
                    "focus_mode_short",
                    Box::new(move || state.focus_mode.get()),
                    Box::new(move || {
                        state.reader_popover.set(ReaderPopover::None);
                        state.toggle_focus_mode();
                    }),
                )),
        )
        .into_element()
}

fn panel_header(state: AppState, title_key: &'static str) -> View {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .px(px(16.0))
        .py(px(12.0))
        .border_b_1()
        .border_color(move || state.palette().border_subtle)
        .child(
            text(move || state.t(title_key))
                .text_size(px(15.0))
                .font_weight(FontWeight::BOLD)
                .text_color(move || state.palette().text),
        )
        .child(icon_btn(state, icons::CLOSE, 15.0, false, move || {
            state.reader_popover.set(ReaderPopover::None);
        }))
}

fn toc_panel(state: AppState) -> AnyElement {
    let entries = state
        .reader_book
        .get_untracked()
        .map(|b| b.toc())
        .unwrap_or_default();
    let entries_for_active = entries.clone();
    let selected_toc_idx = computed(move || {
        let cur_ch = state.chapter_idx.get();
        let blocks = state.chapter_blocks.get();
        let vis = state.visible_block_range.get();
        let clicked = state.active_toc_index.get();
        select_active_toc_entry(&entries_for_active, cur_ch, &blocks, vis, clicked)
    });

    view()
        .flex_1()
        .w_full()
        .h_full()
        .child(panel_header(state, "contents"))
        .child(
            scroll()
                .flex_1()
                .child(
                    view()
                        .p(px(10.0))
                        .gap(px(2.0))
                        .children(entries.into_iter().enumerate().map(|(entry_idx, entry)| {
                            let target_ch = entry.chapter;
                            let target_frag = entry.fragment.clone();
                            let target_title = entry.title.clone();
                            let indent_px = (entry.level.min(3) as f32) * 16.0;
                            let is_active = move || selected_toc_idx.get() == Some(entry_idx);
                            view()
                                .pl(px(12.0 + indent_px))
                                .pr(px(12.0))
                                .py(px(9.0))
                                .rounded(px(9.0))
                                .bg(move || {
                                    if is_active() {
                                        state.palette().accent_soft
                                    } else {
                                        transparent_black()
                                    }
                                })
                                .hover(|s| s.opacity(0.84))
                                .cursor(Cursor::Pointer)
                                .on_press(move || {
                                    state.goto_toc_entry(
                                        entry_idx,
                                        target_ch,
                                        target_frag.clone(),
                                        target_title.clone(),
                                    );
                                    state.reader_popover.set(ReaderPopover::None);
                                })
                                .child(
                                    text(entry.title)
                                        .text_size(px(if entry.level == 0 { 13.5 } else { 12.5 }))
                                        .font_weight(
                                            if selected_toc_idx.get_untracked() == Some(entry_idx)
                                                || entry.level == 0
                                            {
                                                FontWeight::MEDIUM
                                            } else {
                                                FontWeight::NORMAL
                                            },
                                        )
                                        .text_color(move || {
                                            let p = state.palette();
                                            if is_active() { p.accent } else { p.text }
                                        })
                                        .number_of_lines(2),
                                )
                        })),
                ),
        )
        .into_element()
}

fn bookmarks_panel(state: AppState) -> AnyElement {
    let total_ch = state
        .reader_book
        .get_untracked()
        .map(|b| b.chapter_count())
        .unwrap_or(1);

    view()
        .flex_1()
        .w_full()
        .h_full()
        .child(panel_header(state, "bookmarks"))
        .child(
            scroll().flex_1().child(
                view().p(px(12.0)).gap(px(8.0)).child(dynamic(move || {
                    let bms = state.reader_bookmarks.get();
                    if bms.is_empty() {
                        return view()
                            .py(px(36.0))
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                text(move || state.t("no_bookmarks"))
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(move || state.palette().text_muted),
                            )
                            .child(
                                text(move || state.t("no_bookmarks_hint"))
                                    .text_size(px(12.0))
                                    .text_color(move || state.palette().text_subtle)
                                    .text_center(),
                            )
                            .into_element();
                    }
                    view()
                        .gap(px(6.0))
                        .children(bms.into_iter().map(|bm| {
                            let loc = ReaderLocation::decode(&bm.location, total_ch);
                            let bm_id = bm.id.clone();
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap(px(8.0))
                                .p(px(10.0))
                                .rounded(px(10.0))
                                .bg(move || state.palette().card)
                                .border_1()
                                .border_color(move || state.palette().border_subtle)
                                .cursor(Cursor::Pointer)
                                .on_press(move || {
                                    state.goto_chapter_block(loc.chapter, loc.block);
                                    state.reader_popover.set(ReaderPopover::None);
                                })
                                .child(
                                    view()
                                        .flex_1()
                                        .gap(px(2.0))
                                        .child(
                                            text(bm.label)
                                                .text_size(px(13.0))
                                                .text_color(move || state.palette().text)
                                                .number_of_lines(2),
                                        )
                                        .child(
                                            text(format!("Ch {}", loc.chapter + 1))
                                                .text_size(px(11.0))
                                                .text_color(move || state.palette().text_subtle),
                                        ),
                                )
                                .child(icon_btn(state, icons::TRASH, 14.0, false, move || {
                                    if let Some(book) = state.reader_book.get_untracked() {
                                        let book_id = book.id();
                                        let id_del = bm_id.clone();
                                        state.spawn_task(async move {
                                            if let Ok(list) = crate::services::db::run_db(move |db| {
                                                db.delete_bookmark(&book_id, &id_del)?;
                                                db.get_bookmarks(&book_id)
                                            })
                                            .await
                                            {
                                                state.reader_bookmarks.set(list);
                                            }
                                        });
                                    }
                                }))
                        }))
                        .into_element()
                })),
            ),
        )
        .into_element()
}

fn notes_panel(state: AppState) -> AnyElement {
    use std::collections::HashMap;

    use crate::palette::{NOTE_INK_COLORS, canonical_note_ink_key, note_ink_label};
    use crate::ui::reader::notes_margin::{
        compute_normalized_dash_widths, format_note_timestamp, format_notes_as_markdown,
    };

    let color_filter: Signal<Option<&'static str>> = signal(None);

    view()
        .flex_1()
        .w_full()
        .h_full()
        .child(panel_header(state, "highlights_and_notes"))
        .child(
            scroll()
                .flex_1()
                .child(
                    view()
                        .p(px(14.0))
                        .gap(px(14.0))
                        // Colored short-dash anchored notes index (color filter + Markdown export + jump)
                        .child(dynamic(move || {
                            let _rev = state.reader_anchored_notes_rev.get();
                            let active_filter = color_filter.get();
                            let book_opt = state.reader_book.get();
                            let anchored = book_opt
                                .as_ref()
                                .map(|b| b.all_anchored_notes())
                                .unwrap_or_default();
                            if anchored.is_empty() {
                                return view().into_element();
                            }
                            let total_count = anchored.len();
                            let mut color_counts: HashMap<&'static str, usize> = HashMap::new();
                            for n in &anchored {
                                *color_counts
                                    .entry(canonical_note_ink_key(&n.color))
                                    .or_insert(0) += 1;
                            }
                            let filtered: Vec<_> = anchored
                                .iter()
                                .filter(|n| {
                                    active_filter.is_none_or(|f| {
                                        canonical_note_ink_key(&n.color) == f
                                    })
                                })
                                .cloned()
                                .collect();
                            let shown_count = filtered.len();

                            let notes_for_export = anchored.clone();
                            let book_title_export = book_opt
                                .as_ref()
                                .map(|b| b.title())
                                .unwrap_or_default();
                            let toc_for_export: HashMap<usize, String> = book_opt
                                .as_ref()
                                .map(|b| {
                                    let mut map = HashMap::new();
                                    for entry in b.toc() {
                                        map.entry(entry.chapter).or_insert(entry.title);
                                    }
                                    map
                                })
                                .unwrap_or_default();

                            view()
                                .gap(px(9.0))
                                // Section header + one-click Markdown Export CTA
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(8.0))
                                        .child(
                                            text(move || {
                                                if state.is_english() {
                                                    if active_filter.is_some() {
                                                        format!(
                                                            "Margin Notes ({shown_count}/{total_count})"
                                                        )
                                                    } else {
                                                        format!("Margin Notes ({total_count})")
                                                    }
                                                } else if active_filter.is_some() {
                                                    format!(
                                                        "彩色短线笔记 ({shown_count}/{total_count})"
                                                    )
                                                } else {
                                                    format!("彩色短线笔记 ({total_count})")
                                                }
                                            })
                                            .text_size(px(12.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(move || state.palette().text_muted),
                                        )
                                        .child(
                                            view()
                                                .test_id("export-notes-md-btn")
                                                .flex_row()
                                                .items_center()
                                                .gap(px(4.0))
                                                .px(px(8.0))
                                                .py(px(4.0))
                                                .rounded(px(7.0))
                                                .bg(move || state.palette().field)
                                                .border_1()
                                                .border_color(move || state.palette().border_subtle)
                                                .hover(|s| s.opacity(0.82))
                                                .cursor(Cursor::Pointer)
                                                .on_press(move || {
                                                    let en = state.is_english();
                                                    let md = format_notes_as_markdown(
                                                        &book_title_export,
                                                        &toc_for_export,
                                                        &notes_for_export,
                                                        active_filter,
                                                        en,
                                                    );
                                                    copy_to_clipboard(md);
                                                    let msg = if en {
                                                        format!(
                                                            "Copied {shown_count} note(s) as Markdown ✓"
                                                        )
                                                    } else {
                                                        format!(
                                                            "已复制 {shown_count} 条笔记 (Markdown) ✓"
                                                        )
                                                    };
                                                    state.show_toast(msg, false);
                                                })
                                                .child(icon(icons::COPY, 11.5, move || {
                                                    AdaptiveColor::from(state.palette().accent)
                                                }))
                                                .child(
                                                    text(move || state.t("export_notes_markdown"))
                                                        .text_size(px(11.0))
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(move || state.palette().accent),
                                                ),
                                        ),
                                )
                                // Five-ink color semantics filter strip
                                .child(
                                    view()
                                        .flex_row()
                                        .flex_wrap()
                                        .items_center()
                                        .gap(px(5.0))
                                        .child(
                                            view()
                                                .test_id("notes-filter-all")
                                                .px(px(8.0))
                                                .py(px(3.5))
                                                .rounded(px(999.0))
                                                .bg(move || {
                                                    if active_filter.is_none() {
                                                        state.palette().accent_soft
                                                    } else {
                                                        state.palette().field
                                                    }
                                                })
                                                .border_1()
                                                .border_color(move || {
                                                    if active_filter.is_none() {
                                                        state.palette().accent.opacity(0.55)
                                                    } else {
                                                        state.palette().border_subtle
                                                    }
                                                })
                                                .hover(|s| s.opacity(0.84))
                                                .cursor(Cursor::Pointer)
                                                .on_press(move || color_filter.set(None))
                                                .child(
                                                    text(move || {
                                                        format!(
                                                            "{} {total_count}",
                                                            state.t("all")
                                                        )
                                                    })
                                                    .text_size(px(11.0))
                                                    .font_weight(if active_filter.is_none() {
                                                        FontWeight::SEMIBOLD
                                                    } else {
                                                        FontWeight::MEDIUM
                                                    })
                                                    .text_color(move || {
                                                        if active_filter.is_none() {
                                                            state.palette().accent
                                                        } else {
                                                            state.palette().text_muted
                                                        }
                                                    }),
                                                ),
                                        )
                                        .children(NOTE_INK_COLORS.iter().map(
                                            move |&(cid, _, _, _, _)| {
                                                let cnt = color_counts.get(cid).copied().unwrap_or(0);
                                                let is_sel = active_filter == Some(cid);
                                                let tid = format!("notes-filter-{cid}");
                                                view()
                                                    .test_id(tid.as_str())
                                                    .flex_row()
                                                    .items_center()
                                                    .gap(px(4.0))
                                                    .px(px(7.5))
                                                    .py(px(3.5))
                                                    .rounded(px(999.0))
                                                    .bg(move || {
                                                        if is_sel {
                                                            crate::palette::note_ink_tint(
                                                                cid,
                                                                state.palette().dark,
                                                            )
                                                        } else {
                                                            state.palette().field
                                                        }
                                                    })
                                                    .border_1()
                                                    .border_color(move || {
                                                        if is_sel {
                                                            note_ink_color(
                                                                cid,
                                                                state.palette().dark,
                                                            )
                                                        } else {
                                                            state.palette().border_subtle
                                                        }
                                                    })
                                                    .opacity(if cnt == 0 && !is_sel {
                                                        0.42
                                                    } else {
                                                        1.0
                                                    })
                                                    .hover(|s| s.opacity(0.86))
                                                    .cursor(Cursor::Pointer)
                                                    .on_press(move || {
                                                        if color_filter.get_untracked() == Some(cid)
                                                        {
                                                            color_filter.set(None);
                                                        } else {
                                                            color_filter.set(Some(cid));
                                                        }
                                                    })
                                                    .child(
                                                        view()
                                                            .w(px(7.5))
                                                            .h(px(7.5))
                                                            .rounded(px(999.0))
                                                            .bg(move || {
                                                                note_ink_color(
                                                                    cid,
                                                                    state.palette().dark,
                                                                )
                                                            }),
                                                    )
                                                    .child(
                                                        text(move || {
                                                            if cnt > 0 {
                                                                format!("{cnt}")
                                                            } else {
                                                                note_ink_label(
                                                                    cid,
                                                                    state.is_english(),
                                                                )
                                                                .to_string()
                                                            }
                                                        })
                                                        .text_size(px(11.0))
                                                        .font_weight(if is_sel {
                                                            FontWeight::SEMIBOLD
                                                        } else {
                                                            FontWeight::NORMAL
                                                        })
                                                        .text_color(move || {
                                                            if is_sel {
                                                                note_ink_color(
                                                                    cid,
                                                                    state.palette().dark,
                                                                )
                                                            } else {
                                                                state.palette().text_muted
                                                            }
                                                        }),
                                                    )
                                            },
                                        )),
                                )
                                .when(filtered.is_empty(), |v| {
                                    v.child(
                                        view()
                                            .py(px(18.0))
                                            .items_center()
                                            .child(
                                                text(move || {
                                                    if state.is_english() {
                                                        "No notes in this color"
                                                    } else {
                                                        "该颜色下暂无笔记"
                                                    }
                                                })
                                                .text_size(px(12.0))
                                                .text_color(move || state.palette().text_subtle),
                                            ),
                                    )
                                })
                                .children(filtered.into_iter().map(|note| {
                                    let nid_jump = note.id.clone();
                                    let nid_del = note.id.clone();
                                    let ch = note.chapter;
                                    let blk = note.start_block;
                                    let col_bar = note.color.clone();
                                    let dash_w = compute_normalized_dash_widths(
                                        &[note.note.chars().count()],
                                        52.0,
                                    )[0];
                                    let ts = format_note_timestamp(note.created_at);
                                    let quote = note.quote.clone();
                                    let body = note.note.clone();

                                    view()
                                        .p(px(11.0))
                                        .rounded(px(11.0))
                                        .bg(move || state.palette().card)
                                        .border_1()
                                        .border_color(move || state.palette().border_subtle)
                                        .gap(px(6.0))
                                        .cursor(Cursor::Pointer)
                                        .hover(|s| s.opacity(0.92))
                                        .on_press(move || {
                                            state.goto_chapter_block(ch, blk);
                                            state.reader_popover.set(ReaderPopover::None);
                                            state.active_note_id.set(Some(nid_jump.clone()));
                                        })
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
                                                        .gap(px(8.0))
                                                        .child(
                                                            view()
                                                                .w(px(dash_w))
                                                                .h(move || {
                                                                    px(state
                                                                        .settings
                                                                        .get()
                                                                        .note_dash_thickness
                                                                        .clamp(1.5, 8.0))
                                                                })
                                                                .rounded(px(999.0))
                                                                .bg(move || {
                                                                    note_ink_color(
                                                                        &col_bar,
                                                                        state.palette().dark,
                                                                    )
                                                                }),
                                                        )
                                                        .child(
                                                            text(format!("Ch {} · {ts}", ch + 1))
                                                                .text_size(px(11.0))
                                                                .text_color(move || {
                                                                    state.palette().text_subtle
                                                                }),
                                                        ),
                                                )
                                                .child(icon_btn(
                                                    state,
                                                    icons::TRASH,
                                                    13.0,
                                                    false,
                                                    move || {
                                                        state.delete_anchored_note(nid_del.clone());
                                                    },
                                                )),
                                        )
                                        .when(!quote.trim().is_empty(), |v| {
                                            v.child(
                                                text(format!("“{quote}”"))
                                                    .text_size(px(12.0))
                                                    .italic()
                                                    .text_color(move || state.palette().text_muted)
                                                    .number_of_lines(2),
                                            )
                                        })
                                        .child(
                                            text(body)
                                                .text_size(px(13.0))
                                                .line_height(LineHeight::Multiple(1.5))
                                                .text_color(move || state.palette().text)
                                                .number_of_lines(3),
                                        )
                                }))
                                .into_element()
                        }))
                        // Highlights jump list
                        .child(dynamic(move || {
                            let _rev = state.reader_highlights_rev.get();
                            let hls = state
                                .reader_book
                                .get()
                                .map(|b| b.all_highlights())
                                .unwrap_or_default();
                            if hls.is_empty() {
                                return view().into_element();
                            }
                            let hls_len = hls.len();
                            view()
                                .gap(px(6.0))
                                .child(
                                    text(move || {
                                        format!("{} ({})", state.t("highlight"), hls_len)
                                    })
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(move || state.palette().text_muted),
                                )
                                .children(hls.into_iter().map(|(ch, hl, excerpt)| {
                                    let dot = AppPalette::highlight_dot(&hl.color);
                                    let del_id = hl.id.clone();
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(8.0))
                                        .p(px(9.0))
                                        .rounded(px(9.0))
                                        .bg(move || state.palette().card)
                                        .border_1()
                                        .border_color(move || state.palette().border_subtle)
                                        .cursor(Cursor::Pointer)
                                        .on_press(move || {
                                            state.goto_chapter_block(ch, hl.start_block);
                                            state.reader_popover.set(ReaderPopover::None);
                                        })
                                        .child(
                                            view()
                                                .flex_1()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(8.0))
                                                .child(
                                                    view()
                                                        .w(px(8.0))
                                                        .h(px(8.0))
                                                        .rounded(px(999.0))
                                                        .bg(dot),
                                                )
                                                .child(
                                                    text(format!(
                                                        "Ch {} · {}",
                                                        ch + 1,
                                                        if excerpt.is_empty() {
                                                            "…"
                                                        } else {
                                                            &excerpt
                                                        }
                                                    ))
                                                    .text_size(px(12.5))
                                                    .text_color(move || state.palette().text)
                                                    .number_of_lines(2),
                                                ),
                                        )
                                        .child(icon_btn(state, icons::TRASH, 13.5, false, move || {
                                            state.delete_highlights_by_ids(vec![del_id.clone()]);
                                        }))
                                }))
                                .into_element()
                        }))
                        // Legacy Book Notes list (hidden empty placeholder when anchored notes exist)
                        .child(dynamic(move || {
                            let notes = state.reader_notes.get();
                            let _rev = state.reader_anchored_notes_rev.get();
                            let has_anchored = state
                                .reader_book
                                .get()
                                .is_some_and(|b| !b.all_anchored_notes().is_empty());
                            if notes.is_empty() {
                                if has_anchored {
                                    return view().into_element();
                                }
                                return view()
                                    .py(px(24.0))
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(
                                        text(move || state.t("no_notes"))
                                            .text_size(px(13.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(move || state.palette().text_muted),
                                    )
                                    .child(
                                        text(move || state.t("no_notes_hint"))
                                            .text_size(px(12.0))
                                            .text_color(move || state.palette().text_subtle)
                                            .text_center(),
                                    )
                                    .into_element();
                            }
                            let notes_len = notes.len();
                            view()
                                .gap(px(8.0))
                                .child(
                                    text(move || format!("{} ({})", state.t("notes"), notes_len))
                                        .text_size(px(12.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(move || state.palette().text_muted),
                                )
                                .children(notes.into_iter().map(|note| {
                                    let content_str = note.content.clone();
                                    let (q, body) = split_note_content(&content_str);
                                    let quote = q.to_string();
                                    let draft = signal(body.to_string());
                                    let nid_save = note.id.clone();
                                    let nid_del = note.id.clone();
                                    let q_save = quote.clone();
                                    view()
                                        .p(px(11.0))
                                        .rounded(px(10.0))
                                        .bg(move || state.palette().card)
                                        .border_1()
                                        .border_color(move || state.palette().border_subtle)
                                        .gap(px(8.0))
                                        .child(
                                            text(format!("“{quote}”"))
                                                .text_size(px(12.5))
                                                .italic()
                                                .text_color(move || state.palette().text_muted)
                                                .number_of_lines(3),
                                        )
                                        .child(
                                            text_field(
                                                state,
                                                move || draft.get(),
                                                move || state.t("note_placeholder").to_string(),
                                                move |v| draft.set(v.to_string()),
                                            )
                                            .multiline(true),
                                        )
                                        .child(
                                            view()
                                                .flex_row()
                                                .justify_end()
                                                .gap(px(6.0))
                                                .child(ghost_btn(
                                                    state,
                                                    move || state.t("delete"),
                                                    move || state.delete_note(nid_del.clone()),
                                                ))
                                                .child(secondary_btn(
                                                    state,
                                                    move || state.t("save"),
                                                    move || {
                                                        state.update_note_body(
                                                            nid_save.clone(),
                                                            q_save.clone(),
                                                            draft.get_untracked(),
                                                        );
                                                    },
                                                )),
                                        )
                                }))
                                .into_element()
                        })),
                ),
        )
        .into_element()
}

fn search_panel(state: AppState) -> AnyElement {
    let query = signal(state.reader_search_query.get_untracked());

    view()
        .flex_1()
        .w_full()
        .h_full()
        .child(panel_header(state, "in_book_search"))
        .child(
            view()
                .p(px(12.0))
                .gap(px(8.0))
                .border_b_1()
                .border_color(move || state.palette().border_subtle)
                .child(
                    view()
                        .flex_row()
                        .gap(px(8.0))
                        .child(
                            text_field(
                                state,
                                move || query.get(),
                                move || state.t("search_placeholder").to_string(),
                                move |v| query.set(v.to_string()),
                            )
                            .flex_1()
                            .auto_focus(true)
                            .on_submit(move |v: &str| state.run_reader_search(v.to_string())),
                        )
                        .child(primary_btn(state, move || state.t("in_book_search"), move || {
                            state.run_reader_search(query.get_untracked());
                        })),
                )
                .child(
                    text(move || {
                        let hits = state.reader_search_hits.get().len();
                        if state.reader_search_query.get().trim().is_empty() {
                            String::new()
                        } else if state.is_english() {
                            format!("{hits} match(es)")
                        } else {
                            format!("找到 {hits} 处")
                        }
                    })
                    .text_size(px(11.5))
                    .text_color(move || state.palette().text_subtle),
                ),
        )
        .child(
            scroll().flex_1().child(
                view().p(px(10.0)).gap(px(6.0)).child(dynamic(move || {
                    let hits = state.reader_search_hits.get();
                    view()
                        .gap(px(6.0))
                        .children(hits.into_iter().map(|hit| {
                            let ch = hit.chapter;
                            let blk = hit.block;
                            view()
                                .p(px(10.0))
                                .rounded(px(9.0))
                                .bg(move || state.palette().card)
                                .border_1()
                                .border_color(move || state.palette().border_subtle)
                                .hover(|s| s.opacity(0.86))
                                .cursor(Cursor::Pointer)
                                .on_press(move || {
                                    state.goto_chapter_block(ch, blk);
                                    state.reader_popover.set(ReaderPopover::None);
                                })
                                .child(
                                    text(format!("Ch {}", ch + 1))
                                        .text_size(px(11.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(move || state.palette().accent),
                                )
                                .child(
                                    text(hit.excerpt)
                                        .text_size(px(12.5))
                                        .text_color(move || state.palette().text)
                                        .number_of_lines(3),
                                )
                        }))
                        .into_element()
                })),
            ),
        )
        .into_element()
}

/// Live `aA` Reading Appearance & Customise popover (Theme / Text / Glosses).
/// Uses Option A Warm Editorial M3 header + Outlined Segmented Button bar on Android/mobile.
fn customise_panel(state: AppState) -> AnyElement {
    let m3 = is_m3_mobile();
    view()
        .flex_1()
        .w_full()
        .h_full()
        .child(if m3 {
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .px(px(18.0))
                .pt(px(2.0))
                .pb(px(10.0))
                .child(
                    view()
                        .flex_row()
                        .items_baseline()
                        .gap(px(8.0))
                        .child(
                            text("aA")
                                .text_size(px(16.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || state.palette().m3.on_surface_variant),
                        )
                        .child(
                            text(move || state.t("reader_settings_title"))
                                .text_size(px(17.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(move || state.palette().m3.on_surface),
                        ),
                )
                .child(icon_btn(state, icons::CLOSE, 16.0, false, move || {
                    state.reader_popover.set(ReaderPopover::None);
                }))
        } else {
            panel_header(state, "reader_settings_title")
        })
        .child(if m3 {
            view().px(px(18.0)).pb(px(10.0)).child(
                m3_segmented_bar(state)
                    .child(m3_segmented_item(
                        state,
                        move || state.t("reader_settings_theme"),
                        move || state.customise_tab.get() == CustomiseTab::Theme,
                        true,
                        move || state.customise_tab.set(CustomiseTab::Theme),
                    ))
                    .child(m3_segmented_item(
                        state,
                        move || state.t("reader_settings_text"),
                        move || state.customise_tab.get() == CustomiseTab::Text,
                        true,
                        move || state.customise_tab.set(CustomiseTab::Text),
                    ))
                    .child(m3_segmented_item(
                        state,
                        move || state.t("reader_settings_annotations"),
                        move || state.customise_tab.get() == CustomiseTab::Glosses,
                        false,
                        move || state.customise_tab.set(CustomiseTab::Glosses),
                    )),
            )
        } else {
            // 3-way segmented pill bar matching the editorial reading customizer
            view()
                .px(px(14.0))
                .py(px(10.0))
                .border_b_1()
                .border_color(move || state.palette().border_subtle)
                .child(
                    segmented_strip(state)
                        .child(segmented_option(
                            state,
                            move || state.t("reader_settings_theme"),
                            move || state.customise_tab.get() == CustomiseTab::Theme,
                            move || state.customise_tab.set(CustomiseTab::Theme),
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("reader_settings_text"),
                            move || state.customise_tab.get() == CustomiseTab::Text,
                            move || state.customise_tab.set(CustomiseTab::Text),
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("reader_settings_annotations"),
                            move || state.customise_tab.get() == CustomiseTab::Glosses,
                            move || state.customise_tab.set(CustomiseTab::Glosses),
                        )),
                )
        })
        .child(
            scroll()
                .flex_1()
                .child(view().px(px(if m3 { 18.0 } else { 16.0 })).py(px(14.0)).child(dynamic(move || {
                    match state.customise_tab.get() {
                        CustomiseTab::Theme => customise_theme_tab(state),
                        CustomiseTab::Text => customise_text_tab(state),
                        CustomiseTab::Glosses => customise_gloss_tab(state),
                    }
                }))),
        )
        .into_element()
}

fn customise_theme_tab(state: AppState) -> AnyElement {
    view()
        .gap(px(16.0))
        // 3×2 quick theme specimen grid (favorite & curated Chinese traditional themes)
        .child(dynamic(move || {
            let quick = quick_favorite_themes(&state.all_themes.get());
            let active_id = state.active_theme.get().id;
            let en = state.is_english();
            view()
                .gap(px(8.0))
                .children(quick.chunks(3).map(|row| {
                    view()
                        .flex_row()
                        .gap(px(8.0))
                        .children(row.iter().map(|theme| {
                            let is_sel = theme.id == active_id;
                            let surface = crate::palette::hex_to_hsla(&theme.surface);
                            let ink = crate::palette::hex_to_hsla(&theme.text);
                            let acc = crate::palette::hex_to_hsla(&theme.accent);
                            let label = theme.short_label(en);
                            let theme_apply = theme.clone();
                            view()
                                .flex_1()
                                .py(px(12.0))
                                .px(px(8.0))
                                .rounded(px(11.0))
                                .items_center()
                                .justify_center()
                                .bg(surface)
                                .border(px(if is_sel { 2.5 } else { 1.0 }))
                                .border_color(if is_sel { acc } else { ink.opacity(0.2) })
                                .hover(|s| s.opacity(0.92))
                                .cursor(Cursor::Pointer)
                                .on_press(move || state.apply_theme(theme_apply.clone()))
                                .child(
                                    text(label)
                                        .text_size(px(14.0))
                                        .font_weight(if is_sel {
                                            FontWeight::BOLD
                                        } else {
                                            FontWeight::MEDIUM
                                        })
                                        .text_color(ink)
                                        .number_of_lines(1),
                                )
                        }))
                }))
                .into_element()
        }))
        // Selection / Pen color
        .child(pen_color_row(state))
        // Highlighter color
        .child(highlight_color_row(state))
        // Reset Theme (isolated: resets theme + pen/highlighter slots only)
        .child(
            view().pt(px(4.0)).child(
                secondary_btn(
                    state,
                    move || state.t("reader_reset_theme"),
                    move || {
                        state.update_settings(|s| {
                            s.selection_color_slot = 0;
                            s.highlight_color_slot = 4;
                        });
                        if let Some(yuzan) =
                            readwise_core::themes::ColorTheme::builtin_by_id("yuzan")
                        {
                            state.apply_theme(yuzan);
                        }
                    },
                )
                .w_full(),
            ),
        )
        .into_element()
}

fn customise_text_tab(state: AppState) -> AnyElement {
    view()
        .gap(px(14.0))
        // Font family floating dropdown (all 14 fonts)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(
                    text(move || state.t("reader_font"))
                        .w(px(62.0))
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || state.palette().text_muted),
                )
                .child(font_picker_dropdown(state)),
        )
        // Font size (− / Slider / + / value)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    text(move || state.t("reader_text_size"))
                        .w(px(62.0))
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || state.palette().text_muted),
                )
                .child(
                    view()
                        .w(px(26.0))
                        .h(px(26.0))
                        .rounded(px(7.0))
                        .items_center()
                        .justify_center()
                        .bg(move || state.palette().field)
                        .border_1()
                        .border_color(move || state.palette().border_subtle)
                        .hover(|s| s.opacity(0.84))
                        .cursor(Cursor::Pointer)
                        .on_press(move || {
                            state.update_settings(|s| {
                                let v = s.font_size.unwrap_or(DEFAULT_READER_FONT_SIZE);
                                s.font_size = Some((v - 1.0).clamp(8.0, 20.0));
                            });
                        })
                        .child(
                            text("−")
                                .text_size(px(15.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || state.palette().text),
                        ),
                )
                .child(editorial_slider(
                    state,
                    8.0,
                    20.0,
                    1.0,
                    move || {
                        state
                            .settings
                            .get()
                            .font_size
                            .unwrap_or(DEFAULT_READER_FONT_SIZE) as f64
                    },
                    move |v| {
                        state.update_settings(|s| {
                            s.font_size = Some((v as f32).round().clamp(8.0, 20.0));
                        });
                    },
                ))
                .child(
                    view()
                        .w(px(26.0))
                        .h(px(26.0))
                        .rounded(px(7.0))
                        .items_center()
                        .justify_center()
                        .bg(move || state.palette().field)
                        .border_1()
                        .border_color(move || state.palette().border_subtle)
                        .hover(|s| s.opacity(0.84))
                        .cursor(Cursor::Pointer)
                        .on_press(move || {
                            state.update_settings(|s| {
                                let v = s.font_size.unwrap_or(DEFAULT_READER_FONT_SIZE);
                                s.font_size = Some((v + 1.0).clamp(8.0, 20.0));
                            });
                        })
                        .child(
                            text("+")
                                .text_size(px(15.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || state.palette().text),
                        ),
                )
                .child(
                    text(move || {
                        format!(
                            "{:.0}",
                            state
                                .settings
                                .get()
                                .font_size
                                .unwrap_or(DEFAULT_READER_FONT_SIZE)
                        )
                    })
                    .w(px(24.0))
                    .text_right()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || state.palette().text),
                ),
        )
        // Line Spacing (Snug 1.30 / Even 1.55 / Airy 1.85+)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(
                    text(move || state.t("reader_line_spacing"))
                        .w(px(62.0))
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || state.palette().text_muted),
                )
                .child(
                    segmented_strip(state)
                        .flex_1()
                        .child(segmented_option(
                            state,
                            move || state.t("reader_spacing_snug"),
                            move || state.settings.get().spacing.plain_line_spacing() <= 1.42,
                            move || {
                                state.update_settings(|s| {
                                    s.spacing = ReaderSpacing::Custom(1.3);
                                });
                            },
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("reader_text_even"),
                            move || {
                                let sp = state.settings.get().spacing.plain_line_spacing();
                                sp > 1.42 && sp < 1.72
                            },
                            move || {
                                state.update_settings(|s| s.spacing = ReaderSpacing::Default);
                            },
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("reader_spacing_airy"),
                            move || state.settings.get().spacing.plain_line_spacing() >= 1.72,
                            move || {
                                state.update_settings(|s| s.spacing = ReaderSpacing::Comfortable);
                            },
                        )),
                ),
        )
        // Text Width
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(
                    text(move || state.t("reader_text_width"))
                        .w(px(62.0))
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || state.palette().text_muted),
                )
                .child(
                    segmented_strip(state)
                        .flex_1()
                        .child(segmented_option(
                            state,
                            move || state.t("reader_width_narrow"),
                            move || state.settings.get().text_width == ReaderTextWidth::Narrow,
                            move || {
                                state.update_settings(|s| s.text_width = ReaderTextWidth::Narrow);
                            },
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("reader_text_even"),
                            move || state.settings.get().text_width == ReaderTextWidth::Even,
                            move || {
                                state.update_settings(|s| s.text_width = ReaderTextWidth::Even);
                            },
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("reader_width_wide"),
                            move || state.settings.get().text_width == ReaderTextWidth::Wide,
                            move || {
                                state.update_settings(|s| s.text_width = ReaderTextWidth::Wide);
                            },
                        )),
                ),
        )
        // Alignment
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(
                    text(move || state.t("reader_text_align"))
                        .w(px(62.0))
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || state.palette().text_muted),
                )
                .child(
                    segmented_strip(state)
                        .flex_1()
                        .child(segmented_option(
                            state,
                            move || state.t("reader_align_left"),
                            move || !state.settings.get().justify_text,
                            move || state.update_settings(|s| s.justify_text = false),
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("reader_align_justified"),
                            move || state.settings.get().justify_text,
                            move || state.update_settings(|s| s.justify_text = true),
                        )),
                ),
        )
        // Paragraphs
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(
                    text(move || state.t("reader_text_paragraphs"))
                        .w(px(62.0))
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || state.palette().text_muted),
                )
                .child(
                    segmented_strip(state)
                        .flex_1()
                        .child(segmented_option(
                            state,
                            move || state.t("reader_paragraph_spaced"),
                            move || !state.settings.get().indent_paragraphs,
                            move || state.update_settings(|s| s.indent_paragraphs = false),
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("reader_paragraph_indented"),
                            move || state.settings.get().indent_paragraphs,
                            move || state.update_settings(|s| s.indent_paragraphs = true),
                        )),
                ),
        )
        // Page Turn Mode (synced 1:1 with Settings)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(
                    text(move || state.t("page_turn_mode"))
                        .w(px(62.0))
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || state.palette().text_muted),
                )
                .child(
                    segmented_strip(state)
                        .flex_1()
                        .child(segmented_option(
                            state,
                            move || state.t("turn_curl"),
                            move || state.settings.get().turn_mode == ReaderTurnMode::Curl,
                            move || state.update_settings(|s| s.turn_mode = ReaderTurnMode::Curl),
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("turn_slide"),
                            move || state.settings.get().turn_mode == ReaderTurnMode::Slide,
                            move || state.update_settings(|s| s.turn_mode = ReaderTurnMode::Slide),
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("turn_scroll"),
                            move || state.settings.get().turn_mode == ReaderTurnMode::Scroll,
                            move || {
                                state.update_settings(|s| s.turn_mode = ReaderTurnMode::Scroll);
                            },
                        )),
                ),
        )
        // Columns (visible in paged modes)
        .child(when(
            move || state.settings.get().turn_mode.is_paged(),
            move || {
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        text(move || state.t("reader_columns"))
                            .w(px(62.0))
                            .text_size(px(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(move || state.palette().text_muted),
                    )
                    .child(
                        segmented_strip(state)
                            .flex_1()
                            .child(segmented_option(
                                state,
                                move || state.t("reader_columns_one"),
                                move || state.settings.get().columns == ReaderColumns::One,
                                move || {
                                    state.update_settings(|s| s.columns = ReaderColumns::One);
                                },
                            ))
                            .child(segmented_option(
                                state,
                                move || state.t("reader_columns_two"),
                                move || state.settings.get().columns == ReaderColumns::Two,
                                move || {
                                    state.update_settings(|s| s.columns = ReaderColumns::Two);
                                },
                            ))
                            .child(segmented_option(
                                state,
                                move || state.t("reader_columns_auto"),
                                move || state.settings.get().columns == ReaderColumns::Auto,
                                move || {
                                    state.update_settings(|s| s.columns = ReaderColumns::Auto);
                                },
                            )),
                    )
            },
        ))
        // Bold Text toggle
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(
                    text(move || state.t("bold_text"))
                        .w(px(62.0))
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || state.palette().text_muted),
                )
                .child(
                    segmented_strip(state)
                        .flex_1()
                        .child(segmented_option(
                            state,
                            move || state.t("disabled_off"),
                            move || !state.settings.get().bold_text,
                            move || state.update_settings(|s| s.bold_text = false),
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("enabled_on"),
                            move || state.settings.get().bold_text,
                            move || state.update_settings(|s| s.bold_text = true),
                        )),
                ),
        )
        // Publishing Typography Polish (English Hyphenation + CJK Squeeze & Spacing; synced with Settings)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(
                    text(move || state.t("typography_polish"))
                        .w(px(62.0))
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || state.palette().text_muted),
                )
                .child(
                    segmented_strip(state)
                        .flex_1()
                        .child(segmented_option(
                            state,
                            move || state.t("disabled_off"),
                            move || !state.typography_polish.get(),
                            move || state.set_typography_polish(false),
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("enabled_on"),
                            move || state.typography_polish.get(),
                            move || state.set_typography_polish(true),
                        )),
                ),
        )
        // Focus Mode (Torto-inspired paragraph-by-paragraph close reading)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(
                    text(move || state.t("focus_mode"))
                        .w(px(62.0))
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || state.palette().text_muted),
                )
                .child(
                    segmented_strip(state)
                        .flex_1()
                        .child(segmented_option(
                            state,
                            move || state.t("disabled_off"),
                            move || !state.focus_mode.get(),
                            move || {
                                if state.focus_mode.get_untracked() {
                                    state.toggle_focus_mode();
                                }
                            },
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("enabled_on"),
                            move || state.focus_mode.get(),
                            move || {
                                if !state.focus_mode.get_untracked() {
                                    state.toggle_focus_mode();
                                }
                            },
                        )),
                ),
        )
        // Focus Style (Dim Context vs Highlight Band)
        .child(when(
            move || state.focus_mode.get(),
            move || {
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        text(move || state.t("focus_style"))
                            .w(px(62.0))
                            .text_size(px(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(move || state.palette().text_muted),
                    )
                    .child(
                        segmented_strip(state)
                            .flex_1()
                            .child(segmented_option(
                                state,
                                move || state.t("focus_style_dim"),
                                move || state.focus_style.get() == FocusStyle::Dim,
                                move || state.focus_style.set(FocusStyle::Dim),
                            ))
                            .child(segmented_option(
                                state,
                                move || state.t("focus_style_highlight"),
                                move || state.focus_style.get() == FocusStyle::Highlight,
                                move || state.focus_style.set(FocusStyle::Highlight),
                            )),
                    )
            },
        ))
        // Note Dash Thickness (1.5..=8.0 px; synced 1:1 with Settings)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    text(move || state.t("note_dash_thickness"))
                        .w(px(62.0))
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || state.palette().text_muted),
                )
                .child(note_dash_thickness_control(state, true).flex_1()),
        )
        // Reset text settings
        .child(
            view().pt(px(2.0)).child(ghost_btn(
                state,
                move || format!("↺  {}", state.t("reader_text_reset")),
                move || state.update_settings(|s| s.reset_text()),
            )),
        )
        .into_element()
}

fn customise_gloss_tab(state: AppState) -> AnyElement {
    view()
        .gap(px(14.0))
        // Live baseline-aligned Ruby Preview card
        .child(gloss_live_preview(state))
        // Enable toggle
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(move || state.t("reader_show_annotations"))
                        .text_size(px(13.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || state.palette().text),
                )
                .child(pill_chip(
                    state,
                    move || {
                        if state.settings.get().gloss_enabled {
                            state.t("enabled_on")
                        } else {
                            state.t("disabled_off")
                        }
                    },
                    move || state.settings.get().gloss_enabled,
                    move || state.update_settings(|s| s.gloss_enabled = !s.gloss_enabled),
                )),
        )
        // Detailed gloss styling controls (visible when glosses enabled)
        .child(when(
            move || state.settings.get().gloss_enabled,
            move || {
                view()
                    .gap(px(13.0))
                    // Gloss Size Slider
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                text(move || state.t("reader_annotation_size"))
                                    .w(px(66.0))
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(move || state.palette().text_muted),
                            )
                            .child(editorial_slider(
                                state,
                                6.0,
                                12.0,
                                0.5,
                                move || state.settings.get().gloss_font_size as f64,
                                move |v| {
                                    state.update_settings(|s| {
                                        s.gloss_font_size =
                                            ((v as f32) * 2.0).round() / 2.0;
                                    });
                                },
                            ))
                            .child(
                                text(move || {
                                    format!("{:.1}", state.settings.get().gloss_font_size)
                                })
                                .w(px(34.0))
                                .text_right()
                                .text_size(px(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || state.palette().text),
                            ),
                    )
                    .child(gloss_color_row(state))
                    .child(gloss_bg_row(state))
                    .child(word_color_row(state))
                    .child(word_bg_row(state))
            },
        ))
        .child(
            view().pt(px(2.0)).child(ghost_btn(
                state,
                move || format!("↺  {}", state.t("reader_annotations_reset")),
                move || state.update_settings(|s| s.reset_annotations()),
            )),
        )
        .into_element()
}

/// Offline Word Card popup with TTS, US/UK accent toggle, IPA, 8 senses, context sentence,
/// Mark as Known (in-place zero-shift), Add to Vocab, Dictionary web link, and Copy.
/// Renders as an Option A Warm Editorial M3 Modal Bottom Sheet on Android/mobile!
pub fn word_card_overlay(state: AppState) -> Overlay {
    let Some(card) = state.word_card.get_untracked() else {
        return overlay();
    };
    let word = card.word.clone();
    let lemma = card.lemma.clone();
    let gloss = card.gloss.clone();
    let ctx = card.context.clone();
    let content = card.content.clone();

    let word_speak = word.clone();
    let word_accent = word.clone();
    let ctx_speak = ctx.clone();
    let lemma_known = lemma.clone();
    let word_vocab = word.clone();
    let lemma_vocab = lemma.clone();
    let gloss_vocab = gloss.clone();
    let ctx_vocab = ctx.clone();
    let word_dict = word.clone();
    let word_copy = word.clone();

    if is_m3_mobile() {
        return m3_bottom_sheet(
            state,
            0.78,
            move || state.word_card.set(None),
            scroll().child(
                view()
                    .px(px(20.0))
                    .pt(px(6.0))
                    .pb(px(20.0))
                    .gap(px(14.0))
                    // Option A Phone #3 Word Header: Bold word + IPA + Accent/POS pills + circular tonal speaker
                    .child(
                        view()
                            .flex_row()
                            .items_start()
                            .justify_between()
                            .gap(px(12.0))
                            .child(
                                view()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .gap(px(4.0))
                                    .child(
                                        text(word.clone())
                                            .text_size(px(25.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(move || state.palette().m3.on_surface),
                                    )
                                    .child(
                                        view()
                                            .flex_row()
                                            .items_center()
                                            .flex_wrap()
                                            .gap(px(8.0))
                                            .when(!content.phonetic.is_empty(), |v| {
                                                v.child(
                                                    text(content.phonetic.clone())
                                                        .text_size(px(13.5))
                                                        .text_color(move || {
                                                            state.palette().m3.on_surface_variant
                                                        }),
                                                )
                                            })
                                            .child(
                                                view()
                                                    .px(px(9.0))
                                                    .py(px(3.0))
                                                    .rounded(px(999.0))
                                                    .bg(move || {
                                                        state.palette().m3.surface_container_high
                                                    })
                                                    .cursor(Cursor::Pointer)
                                                    .on_press(move || {
                                                        let next = state
                                                            .accent_pref
                                                            .get_untracked()
                                                            .toggle();
                                                        state.set_pronunciation_accent(next);
                                                        speak_text(word_accent.clone(), next);
                                                    })
                                                    .child(
                                                        text(move || {
                                                            state
                                                                .accent_pref
                                                                .get()
                                                                .short_label(state.is_english())
                                                        })
                                                        .text_size(px(11.5))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(move || {
                                                            state.palette().m3.primary
                                                        }),
                                                    ),
                                            )
                                            .when(!content.part_of_speech.is_empty(), |v| {
                                                v.child(
                                                    view()
                                                        .px(px(8.0))
                                                        .py(px(2.5))
                                                        .rounded(px(999.0))
                                                        .bg(move || {
                                                            state.palette().m3.primary_container
                                                        })
                                                        .child(
                                                            text(content.part_of_speech.clone())
                                                                .text_size(px(11.0))
                                                                .font_weight(FontWeight::MEDIUM)
                                                                .text_color(move || {
                                                                    state
                                                                        .palette()
                                                                        .m3
                                                                        .on_primary_container
                                                                }),
                                                        ),
                                                )
                                            }),
                                    ),
                            )
                            .child(m3_tonal_icon_circle(state, icons::VOLUME, 18.0, move || {
                                speak_text(word_speak.clone(), state.accent_pref.get_untracked());
                            })),
                    )
                    // Definitions
                    .child(
                        view().gap(px(6.0)).children(
                            content.senses.iter().take(8).enumerate().map(|(i, sense)| {
                                view()
                                    .flex_row()
                                    .gap(px(8.0))
                                    .child(
                                        text(format!("{}.", i + 1))
                                            .text_size(px(14.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(move || state.palette().m3.primary),
                                    )
                                    .child(
                                        text(sense.clone())
                                            .flex_1()
                                            .text_size(px(14.0))
                                            .line_height(LineHeight::Multiple(1.48))
                                            .text_color(move || state.palette().m3.on_surface),
                                    )
                            }),
                        ),
                    )
                    // Context sentence tonal box
                    .when(!ctx.trim().is_empty(), |v| {
                        v.child(
                            view()
                                .p(px(14.0))
                                .rounded(px(14.0))
                                .bg(move || state.palette().m3.surface_container_high)
                                .gap(px(6.0))
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            text(move || state.t("book_context"))
                                                .text_size(px(11.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(move || {
                                                    state.palette().m3.on_surface_variant
                                                }),
                                        )
                                        .child(ghost_btn(
                                            state,
                                            move || state.t("speak_sentence"),
                                            move || {
                                                speak_text(
                                                    ctx_speak.clone(),
                                                    state.accent_pref.get_untracked(),
                                                );
                                            },
                                        )),
                                )
                                .child(
                                    text(ctx.clone())
                                        .text_size(px(13.0))
                                        .line_height(LineHeight::Multiple(1.5))
                                        .text_color(move || state.palette().m3.on_surface_variant),
                                ),
                        )
                    })
                    // Hint banner
                    .child(dynamic(move || {
                        let hint = state.word_card.get().map(|c| c.hint).unwrap_or_default();
                        (!hint.is_empty()).then(|| {
                            text(hint)
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || state.palette().m3.tertiary)
                        })
                    }))
                    // Equal-width Option A M3 Pill CTAs: Filled [标为已认识] + Outlined [加入生词本]
                    .child(
                        view()
                            .flex_row()
                            .gap(px(10.0))
                            .pt(px(4.0))
                            .child(
                                primary_btn(
                                    state,
                                    move || state.t("mark_known"),
                                    move || state.mark_word_known(lemma_known.clone()),
                                )
                                .flex_1(),
                            )
                            .child(
                                secondary_btn(
                                    state,
                                    move || state.t("add_vocabulary"),
                                    move || {
                                        state.add_word_to_vocab(
                                            word_vocab.clone(),
                                            lemma_vocab.clone(),
                                            gloss_vocab.clone(),
                                            Some(ctx_vocab.clone()),
                                        );
                                    },
                                )
                                .flex_1(),
                            ),
                    )
                    // Secondary utility strip: Dictionary & Copy
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_end()
                            .gap(px(8.0))
                            .child(ghost_btn(
                                state,
                                move || state.t("view_dictionary"),
                                move || {
                                    let url = format!(
                                        "https://www.youdao.com/result?word={}&lang=en",
                                        url_encode(&word_dict)
                                    );
                                    open_external_url(url);
                                },
                            ))
                            .child(ghost_btn(
                                state,
                                move || state.t("copy_word"),
                                move || {
                                    copy_to_clipboard(word_copy.clone());
                                    state.show_toast(state.t("copied"), false);
                                },
                            )),
                    ),
            ),
        );
    }

    modal_shell(
        state,
        460.0,
        move || state.word_card.set(None),
        view()
            .p(px(20.0))
            .gap(px(14.0))
            // Header row: word + Speak + US/UK toggle + POS + close
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        view()
                            .flex_1()
                            .flex_row()
                            .items_center()
                            .flex_wrap()
                            .gap(px(8.0))
                            .child(
                                text(word.clone())
                                    .text_size(px(23.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(move || state.palette().text),
                            )
                            .child(icon_btn(state, icons::VOLUME, 16.0, false, move || {
                                speak_text(word_speak.clone(), state.accent_pref.get_untracked());
                            }))
                            .child(
                                view()
                                    .px(px(8.0))
                                    .py(px(3.5))
                                    .rounded(px(999.0))
                                    .bg(move || state.palette().field)
                                    .border_1()
                                    .border_color(move || state.palette().border_subtle)
                                    .cursor(Cursor::Pointer)
                                    .on_press(move || {
                                        let next = state.accent_pref.get_untracked().toggle();
                                        state.set_pronunciation_accent(next);
                                        speak_text(word_accent.clone(), next);
                                    })
                                    .child(
                                        text(move || {
                                            state
                                                .accent_pref
                                                .get()
                                                .short_label(state.is_english())
                                        })
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(move || state.palette().accent),
                                    ),
                            )
                            .when(!content.part_of_speech.is_empty(), |v| {
                                v.child(
                                    view()
                                        .px(px(7.0))
                                        .py(px(2.5))
                                        .rounded(px(6.0))
                                        .bg(move || state.palette().accent_soft)
                                        .child(
                                            text(content.part_of_speech.clone())
                                                .text_size(px(11.0))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(move || state.palette().accent),
                                        ),
                                )
                            }),
                    )
                    .child(icon_btn(state, icons::CLOSE, 15.0, false, move || {
                        state.word_card.set(None);
                    })),
            )
            // IPA phonetic
            .when(!content.phonetic.is_empty(), |v| {
                v.child(
                    text(content.phonetic.clone())
                        .text_size(px(13.5))
                        .text_color(move || state.palette().text_muted),
                )
            })
            // Numbered senses (scrollable up to 8)
            .child(
                scroll().max_h(px(210.0)).child(
                    view().gap(px(6.0)).children(
                        content.senses.iter().take(8).enumerate().map(|(i, sense)| {
                            view()
                                .flex_row()
                                .gap(px(8.0))
                                .child(
                                    text(format!("{}.", i + 1))
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(move || state.palette().accent),
                                )
                                .child(
                                    text(sense.clone())
                                        .flex_1()
                                        .text_size(px(13.5))
                                        .line_height(LineHeight::Multiple(1.45))
                                        .text_color(move || state.palette().text),
                                )
                        }),
                    ),
                ),
            )
            // Context sentence from book
            .when(!ctx.trim().is_empty(), |v| {
                v.child(
                    view()
                        .p(px(12.0))
                        .rounded(px(10.0))
                        .bg(move || state.palette().field)
                        .gap(px(6.0))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    text(move || state.t("book_context"))
                                        .text_size(px(11.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(move || state.palette().text_subtle),
                                )
                                .child(ghost_btn(
                                    state,
                                    move || state.t("speak_sentence"),
                                    move || {
                                        speak_text(
                                            ctx_speak.clone(),
                                            state.accent_pref.get_untracked(),
                                        );
                                    },
                                )),
                        )
                        .child(
                            text(ctx.clone())
                                .text_size(px(12.5))
                                .line_height(LineHeight::Multiple(1.45))
                                .text_color(move || state.palette().text_muted),
                        ),
                )
            })
            // Hint banner
            .child(dynamic(move || {
                let hint = state.word_card.get().map(|c| c.hint).unwrap_or_default();
                (!hint.is_empty()).then(|| {
                    text(hint)
                        .text_size(px(12.0))
                        .text_color(move || state.palette().jade)
                })
            }))
            // Footer actions
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .pt(px(8.0))
                    .border_t_1()
                    .border_color(move || state.palette().border_subtle)
                    .child(
                        view()
                            .flex_row()
                            .gap(px(8.0))
                            .child(primary_btn(
                                state,
                                move || state.t("mark_known"),
                                move || state.mark_word_known(lemma_known.clone()),
                            ))
                            .child(secondary_btn(
                                state,
                                move || state.t("add_vocabulary"),
                                move || {
                                    state.add_word_to_vocab(
                                        word_vocab.clone(),
                                        lemma_vocab.clone(),
                                        gloss_vocab.clone(),
                                        Some(ctx_vocab.clone()),
                                    );
                                },
                            )),
                    )
                    .child(
                        view()
                            .flex_row()
                            .gap(px(4.0))
                            .child(icon_btn(state, icons::EXTERNAL, 15.0, false, move || {
                                let url = format!(
                                    "https://www.youdao.com/result?word={}&lang=en",
                                    url_encode(&word_dict)
                                );
                                open_external_url(url);
                            }))
                            .child(icon_btn(state, icons::COPY, 15.0, false, move || {
                                copy_to_clipboard(word_copy.clone());
                                state.show_toast(state.t("copied"), false);
                            })),
                    ),
            ),
    )
}

/// Clamp selection page bounds into the visible reader viewport so the floating
/// toolbar always anchors to the on-screen portion of the selected text and never
/// overlaps the 48px reader top bar or bottom footer.
pub(crate) fn clamp_selection_anchor(
    bounds: Bounds<Points>,
    viewport: Size<Points>,
) -> Bounds<Points> {
    let top_min = 52.0_f32;
    let bottom_max = (viewport.height.0 - 40.0).max(top_min + 24.0);
    let left_min = 12.0_f32;
    let right_max = (viewport.width.0 - 12.0).max(left_min + 24.0);

    let y1 = bounds.origin.y.0.clamp(top_min, bottom_max - 4.0);
    let y2 = (bounds.origin.y.0 + bounds.size.height.0).clamp(y1 + 4.0, bottom_max);
    let x1 = bounds.origin.x.0.clamp(left_min, right_max - 4.0);
    let x2 = (bounds.origin.x.0 + bounds.size.width.0).clamp(x1 + 4.0, right_max);

    Bounds {
        origin: point(px(x1), px(y1)),
        size: size(px((x2 - x1).max(4.0)), px((y2 - y1).max(4.0))),
    }
}

/// Prefer floating directly above the selection when there is comfortable room below
/// the 48px reader top bar; otherwise flip directly below the selected text.
pub(crate) fn preferred_selection_placement(
    anchor: Bounds<Points>,
    expanded: bool,
) -> Placement {
    let room_above = anchor.origin.y.0 - 52.0;
    let needed = if expanded { 150.0 } else { 70.0 };
    if room_above < needed {
        Placement::Bottom
    } else {
        Placement::Top
    }
}

/// Mobile / Android selection toolbar placement & vertical clearance offset:
/// Android's native `ActionMode` bar (`复制 | 全选 | 分享`) floats directly **above**
/// the selection (~54dp) while teardrop drag handles hang ~26dp **below** it.
/// Prefer anchoring cleanly **below** the handles (`offset = 30dp`) so the toolbar stays
/// right next to the selected word without colliding with Android's system menu; flip
/// above with extra clearance (`offset = 62dp`) when selecting near the bottom edge.
pub(crate) fn preferred_selection_placement_mobile(
    anchor: Bounds<Points>,
    viewport: Size<Points>,
    expanded: bool,
) -> (Placement, f32) {
    let footer_reserve = 52.0_f32;
    let header_reserve = 58.0_f32;
    let room_below = (viewport.height.0 - footer_reserve) - (anchor.origin.y.0 + anchor.size.height.0);
    let room_above = anchor.origin.y.0 - header_reserve;
    let needed_below = if expanded { 188.0 } else { 132.0 };
    if room_below >= needed_below || room_below >= room_above {
        (Placement::Bottom, 30.0)
    } else {
        (Placement::Top, 62.0)
    }
}

/// Extract a single clean English word from a text selection (stripping surrounding quotes or
/// punctuation such as `"week)."` or `"“resilience,”"`), matching `readwise-makepad`.
pub(crate) fn extract_single_english_word(raw: &str) -> Option<String> {
    let cleaned = raw.trim().trim_matches(|c: char| !c.is_ascii_alphabetic());
    if cleaned.is_empty()
        || cleaned.contains(char::is_whitespace)
        || !cleaned
            .chars()
            .all(|c| c.is_ascii_alphabetic() || c == '-' || c == '\'')
    {
        return None;
    }
    Some(cleaned.to_string())
}

/// Build a context-rich bilingual AI prompt about a reader text selection (matching `readwise-makepad`).
pub(crate) fn build_selection_ai_prompt(
    selected: &str,
    question: &str,
    book_title: Option<&str>,
    context_sentence: Option<&str>,
    english: bool,
) -> Option<String> {
    let selected = selected.trim();
    let question = question.trim();
    if selected.is_empty() || question.is_empty() {
        return None;
    }
    let title = book_title.map(str::trim).filter(|s| !s.is_empty());
    let sentence = context_sentence
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != selected);
    let mut out = String::new();
    if english {
        if let Some(title) = title {
            out.push_str("Book: ");
            out.push_str(title);
            out.push('\n');
        }
        if let Some(sentence) = sentence {
            out.push_str("Context: ");
            out.push_str(sentence);
            out.push_str("\n\n");
        }
        out.push_str("About this selected text:\n\n<selection>\n");
        out.push_str(selected);
        out.push_str("\n</selection>\n\n");
        out.push_str(question);
    } else {
        if let Some(title) = title {
            out.push_str("书名：《");
            out.push_str(title);
            out.push_str("》\n");
        }
        if let Some(sentence) = sentence {
            out.push_str("所在原句：");
            out.push_str(sentence);
            out.push_str("\n\n");
        }
        out.push_str("关于以下选中文字：\n\n<selection>\n");
        out.push_str(selected);
        out.push_str("\n</selection>\n\n");
        out.push_str(question);
    }
    Some(out)
}

/// Floating Selection Action Toolbar (Ask AI composer, Explain, Define, Highlight 4 colors, Note, More).
pub fn selection_toolbar_overlay(state: AppState) -> Overlay {
    let Some(sel) = state.selection.get_untracked() else {
        return overlay();
    };
    let initial_bounds = sel.page_bounds;
    let selected_text = sel.text.clone();
    let sel_context = sel.context.clone();
    let sel_ai_input = sel.ai_input.clone();
    let sel_range = (sel.block_index, sel.start_char, sel.block_index, sel.end_char);
    let book_title = state
        .reader_book
        .get_untracked()
        .map(|b| b.title())
        .unwrap_or_default();
    let ch_num = state.chapter_idx.get_untracked() + 1;
    let blk_num = sel.block_index + 1;

    let book_title_for_prompt = book_title.clone();
    let send_ai_prompt = move |instruction: String| {
        let Some(prompt) = build_selection_ai_prompt(
            &sel.text,
            &instruction,
            Some(&book_title_for_prompt),
            Some(&sel.context),
            state.is_english(),
        ) else {
            return;
        };
        state.selection.set(None);
        state.send_chat_message(prompt, true);
    };

    let hover_bg = state.palette().field;
    let ai_mode_sig = computed(move || state.selection.get().is_some_and(|s| s.ai_mode));
    let more_open_sig =
        computed(move || state.selection.get().is_some_and(|s| s.more_open && !s.ai_mode));
    let is_compact_bar = computed(move || is_m3_mobile() || window().width < px(520.0));

    let card = view()
        .items_center()
        .max_w(move || px((window().width.0 - 20.0).clamp(288.0, 680.0)))
        .child(dynamic(move || {
            let compact = is_compact_bar.get();
            if ai_mode_sig.get() {
                let draft = signal(sel_ai_input.clone());
                let send_custom = send_ai_prompt.clone();
                let send_submit = send_ai_prompt.clone();
                let chip1 = send_ai_prompt.clone();
                let chip2 = send_ai_prompt.clone();
                let chip3 = send_ai_prompt.clone();
                let web_sel = selected_text.clone();

                let suggestion_pill =
                    |label: &'static str, on_click: Box<dyn Fn()>| {
                        view()
                            .px(px(11.0))
                            .py(px(5.5))
                            .rounded(px(999.0))
                            .bg(move || state.palette().field.opacity(0.85))
                            .hover(move |s| s.bg(hover_bg))
                            .active(|s| s.opacity(0.75))
                            .cursor(Cursor::Pointer)
                            .on_press(move || on_click())
                            .child(
                                text(move || state.t(label))
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(move || state.palette().text),
                            )
                    };

                return view()
                    .test_id("sel-toolbar-card")
                    .w(move || px((window().width.0 - 24.0).clamp(288.0, 520.0)))
                    .rounded(px(20.0))
                    .bg(move || state.palette().popover)
                    .border_1()
                    .border_color(move || state.palette().border)
                    .shadow(state.palette().popover_shadow())
                    .p(px(10.0))
                    .gap(px(8.0))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                text_field(
                                    state,
                                    move || draft.get(),
                                    move || state.t("ask_selection_placeholder").to_string(),
                                    move |v| draft.set(v.to_string()),
                                )
                                .flex_1()
                                .rounded(px(999.0))
                                .auto_focus(true)
                                .on_submit(move |q: &str| {
                                    if !q.trim().is_empty() {
                                        send_submit(q.trim().to_string());
                                    }
                                }),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .justify_center()
                                    .gap(px(5.0))
                                    .h(px(34.0))
                                    .px(px(if compact { 9.5 } else { 12.0 }))
                                    .rounded(px(999.0))
                                    .bg(move || state.palette().field)
                                    .hover(|s| s.opacity(0.84))
                                    .active(|s| s.opacity(0.72))
                                    .cursor(Cursor::Pointer)
                                    .on_press(move || {
                                        let q = format!("{} {}", web_sel, draft.get_untracked());
                                        open_external_url(format!(
                                            "https://www.google.com/search?q={}",
                                            url_encode(&q)
                                        ));
                                    })
                                    .child(icon(icons::GLOBE, 14.5, move || {
                                        AdaptiveColor::from(state.palette().text_muted)
                                    }))
                                    .when(!compact, |v| {
                                        v.child(
                                            text(move || state.t("web_search"))
                                                .text_size(px(12.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(move || state.palette().text),
                                        )
                                    }),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(5.0))
                                    .h(px(34.0))
                                    .px(px(13.0))
                                    .rounded(px(999.0))
                                    .bg(move || state.palette().accent)
                                    .hover(|s| s.opacity(0.9))
                                    .active(|s| s.opacity(0.78))
                                    .cursor(Cursor::Pointer)
                                    .on_press(move || {
                                        let q = draft.get_untracked();
                                        if !q.trim().is_empty() {
                                            send_custom(q);
                                        }
                                    })
                                    .child(icon(icons::SEND, 13.5, move || {
                                        AdaptiveColor::from(state.palette().accent_fg)
                                    }))
                                    .child(
                                        text(move || state.t("send"))
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(move || state.palette().accent_fg),
                                    ),
                            ),
                    )
                    .child(
                        view()
                            .h(px(1.0))
                            .w_full()
                            .bg(move || state.palette().border_subtle),
                    )
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap(px(6.0))
                            .child(
                                view()
                                    .flex_row()
                                    .flex_wrap()
                                    .gap(px(6.0))
                                    .child(suggestion_pill(
                                        "chip_why_word",
                                        Box::new(move || chip1(state.t("chip_why_word").into())),
                                    ))
                                    .child(suggestion_pill(
                                        "chip_origin",
                                        Box::new(move || chip2(state.t("chip_origin").into())),
                                    ))
                                    .child(suggestion_pill(
                                        "chip_example",
                                        Box::new(move || chip3(state.t("chip_example").into())),
                                    )),
                            )
                            .child(
                                view()
                                    .px(px(10.0))
                                    .py(px(5.0))
                                    .rounded(px(999.0))
                                    .hover(move |s| s.bg(hover_bg))
                                    .cursor(Cursor::Pointer)
                                    .on_press(move || {
                                        state.selection.update(|s| {
                                            if let Some(s) = s {
                                                s.ai_mode = false;
                                            }
                                        });
                                    })
                                    .child(
                                        text(move || state.t("back"))
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(move || state.palette().text_muted),
                                    ),
                            ),
                    )
                    .into_element();
            }

            let explain_ai = send_ai_prompt.clone();
            let define_ai = send_ai_prompt.clone();
            let define_more_ai = send_ai_prompt.clone();
            let counter_ai = send_ai_prompt.clone();
            let def_text = selected_text.clone();
            let def_ctx = sel_context.clone();
            let note_quote = selected_text.clone();
            let note_range = sel_range;
            let fact_text = selected_text.clone();
            let rel_text = selected_text.clone();
            let cite_text = selected_text.clone();
            let cite_book = book_title.clone();
            let copy_plain = selected_text.clone();
            let vocab_word = selected_text.clone();
            let vocab_ctx = sel_context.clone();
            let trans_text = selected_text.clone();
            let speak_val = selected_text.clone();
            let more_btn_ref = element_ref();

            let ask_ai_btn = view()
                .test_id("sel-ask-ai-btn")
                .flex_row()
                .items_center()
                .justify_center()
                .gap(px(5.0))
                .h(px(if compact { 36.0 } else { 34.0 }))
                .px(px(if compact { 10.0 } else { 12.0 }))
                .rounded(px(999.0))
                .when(compact, |v| {
                    v.bg(move || state.palette().accent_soft.opacity(0.75))
                })
                .hover(move |s| s.bg(hover_bg))
                .active(|s| s.opacity(0.72))
                .cursor(Cursor::Pointer)
                .on_press(move || {
                    state.selection.update(|s| {
                        if let Some(s) = s {
                            s.ai_mode = true;
                            s.more_open = false;
                        }
                    });
                })
                .when(compact, |v| {
                    v.child(icon(icons::SPARKLES, 15.0, move || {
                        AdaptiveColor::from(state.palette().accent)
                    }))
                })
                .child(
                    text(move || state.t("ask_ai"))
                        .text_size(px(if compact { 13.0 } else { 14.0 }))
                        .font_weight(if compact {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(move || {
                            if compact {
                                state.palette().accent
                            } else {
                                state.palette().text
                            }
                        })
                        .number_of_lines(1),
                );

            let explain_btn = view()
                .test_id("sel-explain-btn")
                .flex_row()
                .items_center()
                .justify_center()
                .gap(px(5.5))
                .h(px(if compact { 36.0 } else { 34.0 }))
                .px(px(if compact { 9.0 } else { 11.0 }))
                .rounded(px(999.0))
                .hover(move |s| s.bg(hover_bg))
                .active(|s| s.opacity(0.72))
                .cursor(Cursor::Pointer)
                .on_press(move || {
                    explain_ai(
                        "请结合上下文清晰解释这段文字的含义以及关键表达。".into(),
                    );
                })
                .child(icon(icons::LIGHTBULB, if compact { 16.0 } else { 17.5 }, move || {
                    AdaptiveColor::from(state.palette().text_muted)
                }))
                .child(
                    text(move || state.t("explain"))
                        .text_size(px(if compact { 13.0 } else { 14.0 }))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || state.palette().text)
                        .number_of_lines(1),
                );

            let define_btn = view()
                .test_id("sel-define-btn")
                .flex_row()
                .items_center()
                .justify_center()
                .gap(px(5.5))
                .h(px(if compact { 36.0 } else { 34.0 }))
                .px(px(if compact { 9.0 } else { 11.0 }))
                .rounded(px(999.0))
                .hover(move |s| s.bg(hover_bg))
                .active(|s| s.opacity(0.72))
                .cursor(Cursor::Pointer)
                .on_press(move || {
                    if let Some(word) = extract_single_english_word(&def_text) {
                        let lemma = readwise_core::vocab::lemma::lemmatize(
                            &readwise_core::vocab::lemma::normalize_token(&word),
                        );
                        if readwise_core::vocab::dictionary::lookup(&word, &lemma)
                            .is_some()
                        {
                            let gloss = state
                                .reader_book
                                .get_untracked()
                                .and_then(|b| {
                                    b.inner.read().unwrap().glosses.get(&lemma).cloned()
                                })
                                .unwrap_or_default();
                            state.selection.set(None);
                            state.open_word_card(word, lemma, gloss, def_ctx.clone());
                            return;
                        }
                    }
                    define_ai(
                        if state.is_english() {
                            "Define the selected words, their parts of speech, and their meaning in this context."
                        } else {
                            "请给出这个词或表达在当前语境下的词性、释义和用法说明。"
                        }
                        .into(),
                    );
                })
                .child(icon(icons::BOOK_A, if compact { 15.5 } else { 17.0 }, move || {
                    AdaptiveColor::from(state.palette().text_muted)
                }))
                .child(
                    text(move || state.t("define"))
                        .text_size(px(if compact { 13.0 } else { 14.0 }))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || state.palette().text)
                        .number_of_lines(1),
                );

            let more_btn = view()
                .test_id("sel-more-btn")
                .element_ref(&more_btn_ref)
                .w(px(34.0))
                .h(px(34.0))
                .mx(px(if compact { 0.0 } else { 2.0 }))
                .rounded(px(999.0))
                .items_center()
                .justify_center()
                .bg(move || {
                    let p = state.palette();
                    if more_open_sig.get() {
                        p.accent_soft
                    } else {
                        p.field
                    }
                })
                .hover(|s| s.opacity(0.84))
                .active(|s| s.opacity(0.7))
                .cursor(Cursor::Pointer)
                .on_press(move || {
                    state.selection.update(|s| {
                        if let Some(s) = s {
                            s.more_open = !s.more_open;
                        }
                    });
                })
                .child(icon(icons::MORE, 18.0, move || {
                    let p = state.palette();
                    AdaptiveColor::from(if more_open_sig.get() {
                        p.accent
                    } else {
                        p.text_muted
                    })
                }));

            let highlight_toggle_btn = view()
                .test_id("sel-highlight-toggle-btn")
                .w(px(34.0))
                .h(px(34.0))
                .rounded(px(999.0))
                .items_center()
                .justify_center()
                .hover(move |s| s.bg(hover_bg))
                .active(|s| s.opacity(0.72))
                .cursor(Cursor::Pointer)
                .on_press(move || {
                    if state.has_overlapping_highlights() {
                        state.remove_overlapping_highlights();
                    } else {
                        state.apply_selection_highlight(None);
                    }
                })
                .child(icon(icons::MARKER_PEN, 18.0, move || {
                    AdaptiveColor::from(state.palette().text_muted)
                }));

            let color_swatches_row = view()
                .flex_row()
                .items_center()
                .gap(px(if compact { 6.0 } else { 4.0 }))
                .px(px(3.0))
                .children(
                    [
                        (4usize, "yellow", "sel-hl-yellow"),
                        (5usize, "green", "sel-hl-green"),
                        (6usize, "blue", "sel-hl-blue"),
                        (7usize, "pink", "sel-hl-pink"),
                    ]
                    .into_iter()
                    .map(move |(slot, col, tid)| {
                        let dot_col = AppPalette::highlight_dot(col);
                        let is_active = move || {
                            highlight_color_name_for_slot(
                                state.settings.get().highlight_color_slot,
                            ) == col
                        };
                        view()
                            .test_id(tid)
                            .w(px(if compact { 30.0 } else { 28.0 }))
                            .h(px(if compact { 30.0 } else { 28.0 }))
                            .rounded(px(999.0))
                            .items_center()
                            .justify_center()
                            .bg(move || {
                                if is_active() {
                                    dot_col.opacity(0.22)
                                } else {
                                    transparent_black()
                                }
                            })
                            .border(px(1.5))
                            .border_color(move || {
                                if is_active() {
                                    dot_col
                                } else {
                                    transparent_black()
                                }
                            })
                            .hover(|s| s.opacity(0.84))
                            .active(|s| s.opacity(0.7))
                            .cursor(Cursor::Pointer)
                            .on_press(move || {
                                state.update_settings(|s| {
                                    s.highlight_color_slot = slot;
                                });
                                state.apply_selection_highlight(Some(col));
                            })
                            .child(
                                view()
                                    .w(move || px(if is_active() { 18.0 } else { 20.0 }))
                                    .h(move || px(if is_active() { 18.0 } else { 20.0 }))
                                    .rounded(px(999.0))
                                    .bg(dot_col),
                            )
                    }),
                );

            let note_btn = view()
                .test_id("sel-note-btn")
                .flex_row()
                .items_center()
                .justify_center()
                .gap(px(5.0))
                .h(px(34.0))
                .when(!compact, |v| v.w(px(34.0)).ml(px(2.0)))
                .when(compact, |v| v.px(px(10.0)).bg(move || state.palette().field.opacity(0.75)))
                .rounded(px(999.0))
                .hover(move |s| s.bg(hover_bg))
                .active(|s| s.opacity(0.72))
                .cursor(Cursor::Pointer)
                .on_press(move || {
                    let anchor = state.selection.get_untracked().and_then(|s| s.page_bounds);
                    state.open_inline_note_composer(note_quote.clone(), note_range, anchor);
                })
                .child(icon(icons::NOTE_BUBBLE, if compact { 16.0 } else { 18.5 }, move || {
                    AdaptiveColor::from(state.palette().text_muted)
                }))
                .when(compact, |v| {
                    v.child(
                        text(move || state.t("note"))
                            .text_size(px(13.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(move || state.palette().text)
                            .number_of_lines(1),
                    )
                });

            // Mobile / narrow screens: sleek 2-row Warm Editorial M3 card strictly clamped
            // within the phone viewport so every single action stays 100% visible & thumb-friendly.
            // Desktop: crisp single-row full-pill capsule.
            let capsule_pill = if compact {
                view()
                    .test_id("sel-toolbar-card")
                    .w(move || px((window().width.0 - 24.0).clamp(296.0, 356.0)))
                    .px(px(8.0))
                    .py(px(7.0))
                    .gap(px(6.0))
                    .rounded(px(18.0))
                    .bg(move || state.palette().popover)
                    .border_1()
                    .border_color(move || state.palette().border)
                    .shadow(state.palette().popover_shadow())
                    // Row 1: Understand & Lookup (问 AI · 解释 · 释义 · ···)
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .gap(px(4.0))
                            .child(ask_ai_btn)
                            .child(explain_btn)
                            .child(define_btn)
                            .child(more_btn),
                    )
                    .child(
                        view()
                            .h(px(1.0))
                            .w_full()
                            .bg(move || state.palette().border_subtle),
                    )
                    // Row 2: Annotate (Highlight pen + 4 ink swatches + Note button)
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .px(px(2.0))
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(highlight_toggle_btn)
                                    .child(color_swatches_row),
                            )
                            .child(note_btn),
                    )
            } else {
                // Sleek desktop editorial full-pill capsule:
                // [ 问 AI | 💡 解释  [A] 释义  (···)  ✎_  🟡 (🟢) 🔵 🩷  💬 ]
                view()
                    .test_id("sel-toolbar-card")
                    .flex_row()
                    .items_center()
                    .h(px(46.0))
                    .px(px(10.0))
                    .gap(px(2.0))
                    .rounded(px(999.0))
                    .bg(move || state.palette().popover)
                    .border_1()
                    .border_color(move || state.palette().border)
                    .shadow(state.palette().popover_shadow())
                    .child(ask_ai_btn)
                    .child(
                        view()
                            .w(px(1.0))
                            .h(px(18.0))
                            .mx(px(3.0))
                            .bg(move || state.palette().border),
                    )
                    .child(explain_btn)
                    .child(define_btn)
                    .child(more_btn)
                    .child(highlight_toggle_btn)
                    .child(color_swatches_row)
                    .child(note_btn)
            };

            view()
                .items_center()
                .child(capsule_pill)
                // Mount the `···` More menu in its own nested `overlay()` anchored directly to
                // `more_btn_ref` so expanding/collapsing `···` NEVER alters the capsule's height
                // or causes the capsule to jump from above the word to below it!
                .child(when(more_open_sig, move || {
                    let define_more_ai = define_more_ai.clone();
                    let counter_ai = counter_ai.clone();
                    let fact_text = fact_text.clone();
                    let rel_text = rel_text.clone();
                    let cite_text = cite_text.clone();
                    let cite_book = cite_book.clone();
                    let copy_plain = copy_plain.clone();
                    let vocab_word = vocab_word.clone();
                    let vocab_ctx = vocab_ctx.clone();
                    let trans_text = trans_text.clone();
                    let speak_val = speak_val.clone();

                    let menu_item = |svg_icon: &'static str,
                                     label_key: &'static str,
                                     destructive: bool,
                                     on_click: Box<dyn Fn()>| {
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .px(px(10.0))
                            .py(px(7.5))
                            .rounded(px(10.0))
                            .hover(move |s| s.bg(hover_bg))
                            .active(|s| s.opacity(0.75))
                            .cursor(Cursor::Pointer)
                            .on_press(move || on_click())
                            .child(icon(svg_icon, 15.0, move || {
                                let p = state.palette();
                                AdaptiveColor::from(if destructive {
                                    p.danger
                                } else {
                                    p.text_muted
                                })
                            }))
                            .child(
                                text(move || state.t(label_key))
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(move || {
                                        let p = state.palette();
                                        if destructive { p.danger } else { p.text }
                                    }),
                            )
                    };

                    let menu_sep = || {
                        view()
                            .h(px(1.0))
                            .my(px(3.0))
                            .mx(px(6.0))
                            .bg(move || state.palette().border_subtle)
                    };

                    overlay()
                        .anchor(&more_btn_ref)
                        .placement(Placement::Bottom)
                        .align(Align::Center)
                        .offset(px(8.0))
                        .margin(px(14.0))
                        .on_press_outside(move |_: &Point<Points>| {
                            state.selection.update(|s| {
                                if let Some(s) = s {
                                    s.more_open = false;
                                }
                            });
                        })
                        .on_cancel(move || {
                            state.selection.update(|s| {
                                if let Some(s) = s {
                                    s.more_open = false;
                                }
                            });
                        })
                        .child(
                            view()
                                .w(move || px((window().width.0 - 28.0).clamp(210.0, 236.0)))
                                .rounded(px(16.0))
                                .bg(move || state.palette().popover)
                                .border_1()
                                .border_color(move || state.palette().border)
                                .shadow(state.palette().popover_shadow())
                                .p(px(6.0))
                                .gap(px(1.0))
                                .child(menu_item(
                                    icons::BOOK_A,
                                    "define",
                                    false,
                                    Box::new(move || {
                                        define_more_ai(
                                            "请给出这个词或表达在当前语境下的详细释义、词性与用法。"
                                                .into(),
                                        );
                                    }),
                                ))
                                .child(menu_item(
                                    icons::SEARCH,
                                    "fact_check",
                                    false,
                                    Box::new(move || {
                                        open_external_url(format!(
                                            "https://www.google.com/search?q={}",
                                            url_encode(&fact_text)
                                        ));
                                    }),
                                ))
                                .child(menu_item(
                                    icons::BOOK_OPEN,
                                    "related",
                                    false,
                                    Box::new(move || {
                                        state.selection.set(None);
                                        state.reader_popover.set(ReaderPopover::Search);
                                        state.run_reader_search(rel_text.clone());
                                    }),
                                ))
                                .child(menu_item(
                                    icons::SPARKLES,
                                    "counterpoint",
                                    false,
                                    Box::new(move || {
                                        counter_ai(
                                            "请针对这段表述提出最有力的不同观点，区分事实、假设与个人见解。"
                                                .into(),
                                        );
                                    }),
                                ))
                                .child(menu_sep())
                                .child(menu_item(
                                    icons::QUOTE,
                                    "copy_quote",
                                    false,
                                    Box::new(move || {
                                        let cited = format!(
                                            "“{}”\n——《{}》，第 {} 章，第 {} 段",
                                            cite_text, cite_book, ch_num, blk_num
                                        );
                                        copy_to_clipboard(cited);
                                        state.selection.set(None);
                                        state.show_toast(state.t("copied"), false);
                                    }),
                                ))
                                .child(menu_item(
                                    icons::COPY,
                                    "copy",
                                    false,
                                    Box::new(move || {
                                        copy_to_clipboard(copy_plain.clone());
                                        state.selection.set(None);
                                        state.show_toast(state.t("copied"), false);
                                    }),
                                ))
                                .child(menu_item(
                                    icons::VOCAB,
                                    "word",
                                    false,
                                    Box::new(move || {
                                        if let Some(w) = extract_single_english_word(&vocab_word) {
                                            state.add_word_to_vocab(
                                                w,
                                                String::new(),
                                                String::new(),
                                                Some(vocab_ctx.clone()),
                                            );
                                            state.selection.set(None);
                                        } else {
                                            state.show_toast(
                                                if state.is_english() {
                                                    "Select one English word to add to Vocabulary"
                                                } else {
                                                    "加入生词仅支持选择一个英文单词"
                                                },
                                                false,
                                            );
                                        }
                                    }),
                                ))
                                .child(menu_item(
                                    icons::EXTERNAL,
                                    "translate",
                                    false,
                                    Box::new(move || {
                                        open_external_url(format!(
                                            "https://translate.google.com/?sl=auto&tl=zh-CN&text={}",
                                            url_encode(&trans_text)
                                        ));
                                    }),
                                ))
                                .child(menu_item(
                                    icons::VOLUME,
                                    "speak",
                                    false,
                                    Box::new(move || {
                                        speak_text(
                                            speak_val.clone(),
                                            state.accent_pref.get_untracked(),
                                        );
                                    }),
                                ))
                                .child(menu_sep())
                                .child(menu_item(
                                    icons::TRASH,
                                    "remove_highlight",
                                    true,
                                    Box::new(move || state.remove_overlapping_highlights()),
                                )),
                        )
                }))
                .into_element()
        }));

    if let Some(fallback) = initial_bounds {
        overlay()
            .anchor_bounds(move || {
                let raw = state
                    .selection
                    .get()
                    .and_then(|s| s.page_bounds)
                    .unwrap_or(fallback);
                clamp_selection_anchor(raw, window())
            })
            .placement(move || {
                let vp = window();
                let raw = state
                    .selection
                    .get()
                    .and_then(|s| s.page_bounds)
                    .unwrap_or(fallback);
                let anchor = clamp_selection_anchor(raw, vp);
                // Only `ai_mode` changes the toolbar's own height; `more_open` mounts
                // in its own anchored overlay so the toolbar itself NEVER drifts or flips!
                if is_m3_mobile() {
                    preferred_selection_placement_mobile(anchor, vp, ai_mode_sig.get()).0
                } else {
                    preferred_selection_placement(anchor, ai_mode_sig.get())
                }
            })
            .align(Align::Center)
            .offset(move || {
                if is_m3_mobile() {
                    let vp = window();
                    let raw = state
                        .selection
                        .get()
                        .and_then(|s| s.page_bounds)
                        .unwrap_or(fallback);
                    let anchor = clamp_selection_anchor(raw, vp);
                    px(preferred_selection_placement_mobile(anchor, vp, ai_mode_sig.get()).1)
                } else {
                    px(10.0)
                }
            })
            .margin(move || px(if is_m3_mobile() { 12.0 } else { 14.0 }))
            .on_press_outside(move |_: &Point<Points>| state.selection.set(None))
            .on_cancel(move || state.selection.set(None))
            .child(card)
    } else {
        overlay()
            .bottom(px(58.0))
            .left_0()
            .right_0()
            .items_center()
            .pointer_events(PointerEvents::BoxNone)
            .on_press_outside(move |_: &Point<Points>| state.selection.set(None))
            .on_cancel(move || state.selection.set(None))
            .child(card)
    }
}

/// Full-screen image lightbox modal for EPUB images and PDF figures.
pub fn lightbox_overlay(state: AppState) -> Overlay {
    use nsh_core::element::ImageSrc;
    use crate::services::reading_aids::{
        normalize_image_uri, probe_image_bytes_dimensions, probe_image_dimensions,
    };

    let Some(img) = state.lightbox_image.get_untracked() else {
        return overlay();
    };
    let (src_uri, natural) = match img {
        LightboxImage::FilePath(p) => {
            let dims = probe_image_dimensions(&p);
            (normalize_image_uri(&p), dims)
        }
        LightboxImage::PngBytes(bytes) => {
            use base64::Engine as _;
            let dims = probe_image_bytes_dimensions(bytes.as_slice());
            let b64 = base64::engine::general_purpose::STANDARD.encode(bytes.as_slice());
            (format!("data:image/png;base64,{b64}"), dims)
        }
    };
    let (nat_w, nat_h) = natural
        .map(|(w, h)| (w as f32, h as f32))
        .unwrap_or((900.0, 620.0));
    let img_src = ImageSrc::from(src_uri).size(size(px(nat_w), px(nat_h)));

    overlay()
        .inset_0()
        .bg(rgba(0x0B0C0EE6))
        .items_center()
        .justify_center()
        .p(px(28.0))
        .on_press(move || state.lightbox_image.set(None))
        .child(
            view()
                .absolute()
                .top(px(20.0))
                .right(px(20.0))
                .child(secondary_btn(state, move || state.t("close"), move || {
                    state.lightbox_image.set(None);
                })),
        )
        .child(
            view()
                .max_w(relative(1.0))
                .max_h(relative(1.0))
                .p(px(10.0))
                .rounded(px(12.0))
                .bg(rgb(0xFAF8F4))
                .child(
                    image(img_src)
                        .max_w(relative(1.0))
                        .max_h(relative(1.0))
                        .object_fit(ResizeMode::Contain),
                ),
        )
}

/// Torto-inspired in-place Footnote Preview floating card (read notes without losing your place).
pub fn footnote_preview_overlay(state: AppState) -> Overlay {
    let Some(note) = state.footnote_preview.get_untracked() else {
        return overlay();
    };
    let target_ch = note.target_chapter;
    let target_blk = note.target_block;

    overlay()
        .inset_0()
        .child(
            view()
                .absolute()
                .inset_0()
                .bg(move || state.palette().scrim.opacity(0.22))
                .on_press(move || state.footnote_preview.set(None)),
        )
        .child(
            view()
                .absolute()
                .bottom(px(46.0))
                .left(px(0.0))
                .right(px(0.0))
                .items_center()
                .px(px(20.0))
                .pointer_events(PointerEvents::BoxNone)
                .child(
                    view()
                        .w(move || px((window().width.0 - 48.0).clamp(300.0, 560.0)))
                        .max_h(px(340.0))
                        .rounded(px(16.0))
                        .bg(move || state.palette().popover)
                        .border_1()
                        .border_color(move || state.palette().border)
                        .shadow_lg()
                        .overflow_hidden()
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .px(px(16.0))
                                .py(px(10.0))
                                .border_b_1()
                                .border_color(move || state.palette().border_subtle)
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            text(move || state.t("footnote_preview"))
                                                .text_size(px(13.5))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(move || state.palette().text),
                                        )
                                        .child(
                                            text(note.label)
                                                .text_size(px(11.5))
                                                .font_family(crate::palette::MONO_FONT_FAMILY)
                                                .text_color(move || state.palette().accent),
                                        ),
                                )
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(ghost_btn(
                                            state,
                                            move || state.t("jump_to_source"),
                                            move || {
                                                state.footnote_preview.set(None);
                                                state.goto_chapter_block(target_ch, target_blk);
                                            },
                                        ))
                                        .child(icon_btn(
                                            state,
                                            icons::CLOSE,
                                            14.5,
                                            false,
                                            move || state.footnote_preview.set(None),
                                        )),
                                ),
                        )
                        .child(
                            scroll().max_h(px(260.0)).child(
                                view().p(px(16.0)).selectable(true).child(
                                    text(note.text)
                                        .text_size(px(13.5))
                                        .line_height(LineHeight::Multiple(1.6))
                                        .text_color(move || state.palette().text),
                                ),
                            ),
                        ),
                ),
        )
}

/// In-place modal preview for referenced `Table N` / `表 N` (supports Markdown copy & bar chart).
pub fn table_preview_overlay(state: AppState) -> Overlay {
    let Some(preview) = state.table_preview.get_untracked() else {
        return overlay();
    };
    modal_shell(
        state,
        740.0,
        move || state.table_preview.set(None),
        view()
            .p(px(18.0))
            .gap(px(12.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(icon(icons::TABLE_GRID, 16.0, move || {
                                AdaptiveColor::from(state.palette().accent)
                            }))
                            .child(
                                text(preview.title)
                                    .text_size(px(15.5))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(move || state.palette().text),
                            ),
                    )
                    .child(icon_btn(state, icons::CLOSE, 15.0, false, move || {
                        state.table_preview.set(None);
                    })),
            )
            .child(
                scroll()
                    .max_h(px(500.0))
                    .child(crate::ui::reader::blocks::render_block(state, preview.block)),
            ),
    )
}

fn url_encode(input: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(input.len() + 16);
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push_str("%20");
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_placement_flips_below_near_top_and_stays_above_in_body() {
        let vp = size(px(1100.0), px(780.0));
        // Selection near top of reader (like first line under 48px top bar)
        let top_sel = clamp_selection_anchor(
            Bounds {
                origin: point(px(160.0), px(78.0)),
                size: size(px(360.0), px(26.0)),
            },
            vp,
        );
        assert_eq!(preferred_selection_placement(top_sel, false), Placement::Bottom);

        // Selection in the middle of the page has plenty of room above
        let mid_sel = clamp_selection_anchor(
            Bounds {
                origin: point(px(160.0), px(340.0)),
                size: size(px(360.0), px(26.0)),
            },
            vp,
        );
        assert_eq!(preferred_selection_placement(mid_sel, false), Placement::Top);
        assert_eq!(preferred_selection_placement(mid_sel, true), Placement::Top);

        // Selection just below top bar where compact bar fits above (room=88 >= 70),
        // but expanded Ask-AI drawer (needed=150) flips below so it never overlaps header
        let upper_sel = clamp_selection_anchor(
            Bounds {
                origin: point(px(160.0), px(140.0)),
                size: size(px(360.0), px(26.0)),
            },
            vp,
        );
        assert_eq!(preferred_selection_placement(upper_sel, false), Placement::Top);
        assert_eq!(preferred_selection_placement(upper_sel, true), Placement::Bottom);
    }

    #[test]
    fn mobile_selection_placement_prefers_below_handles_and_flips_above_near_bottom() {
        let phone = size(px(390.0), px(844.0));
        // Upper-third word selection (like "autonomous" in real Android screenshot):
        // places below the teardrop drag handles (offset 30dp) to avoid Android's native
        // Copy / Select All / Share bar floating directly above the word.
        let upper = clamp_selection_anchor(
            Bounds {
                origin: point(px(140.0), px(160.0)),
                size: size(px(95.0), px(28.0)),
            },
            phone,
        );
        assert_eq!(
            preferred_selection_placement_mobile(upper, phone, false),
            (Placement::Bottom, 30.0)
        );
        assert_eq!(
            preferred_selection_placement_mobile(upper, phone, true),
            (Placement::Bottom, 30.0)
        );

        // Selection near the very bottom of the phone viewport lacks room below, so flip
        // cleanly ABOVE Android's system bar with 62dp vertical clearance.
        let near_bottom = clamp_selection_anchor(
            Bounds {
                origin: point(px(120.0), px(720.0)),
                size: size(px(110.0), px(28.0)),
            },
            phone,
        );
        assert_eq!(
            preferred_selection_placement_mobile(near_bottom, phone, false),
            (Placement::Top, 62.0)
        );
    }

    #[test]
    fn clamp_selection_anchor_keeps_scrolled_rect_inside_reader_body() {
        let vp = size(px(900.0), px(700.0));
        let scrolled_up = clamp_selection_anchor(
            Bounds {
                origin: point(px(120.0), px(-30.0)),
                size: size(px(400.0), px(260.0)),
            },
            vp,
        );
        assert!((scrolled_up.origin.y.0 - 52.0).abs() < 0.1);
        assert!((scrolled_up.bottom().0 - 230.0).abs() < 0.1);
    }

    #[test]
    fn extract_single_english_word_handles_punctuation_and_rejects_phrases() {
        assert_eq!(extract_single_english_word("week").as_deref(), Some("week"));
        assert_eq!(extract_single_english_word(" week). ").as_deref(), Some("week"));
        assert_eq!(
            extract_single_english_word("“high-risk,”").as_deref(),
            Some("high-risk")
        );
        assert_eq!(extract_single_english_word("a handful").as_deref(), None);
        assert_eq!(extract_single_english_word("中文词语").as_deref(), None);
    }

    #[test]
    fn build_selection_ai_prompt_includes_book_context_and_selection_tags() {
        let prompt = build_selection_ai_prompt(
            "week",
            "为什么用这个词？",
            Some("Reliability Handbook"),
            Some("A handful per week."),
            false,
        )
        .expect("prompt built");
        assert!(prompt.contains("书名：《Reliability Handbook》"));
        assert!(prompt.contains("所在原句：A handful per week."));
        assert!(prompt.contains("<selection>\nweek\n</selection>"));
        assert!(prompt.ends_with("为什么用这个词？"));
    }
}
