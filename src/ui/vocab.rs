//! Vocabulary Book & Zen Paper FSRS-5 Flashcard Review Stage.

use nsh_core::LineHeight;
use nsh_core::element::input;
use nsh_core::prelude::*;
use readwise_core::vocab::dictionary::lookup;
use readwise_core::vocab::fsrs::{
    FsrsCard, FsrsRating, build_due_queue, format_compact_status, highlight_word_in_sentence,
    is_due, now_epoch_ms, parse_gloss_pos_rows, preview_intervals,
};
use readwise_core::vocab::models::VocabBookEntry;

use crate::icons::{self, icon};
use crate::palette::is_m3_mobile;
use crate::services::tts::speak_text;
use crate::state::{AppState, VocabFilter};
use crate::ui::components::{
    card_box, copy_to_clipboard, danger_btn, ghost_btn, icon_btn, m3_bottom_sheet, m3_filter_chip,
    m3_search_bar, m3_tonal_icon_circle, modal_shell, pill_chip, primary_btn, secondary_btn,
};

/// Render dictionary/vocab gloss definitions with one clean row per part-of-speech (`n.`, `v.`,
/// `adj.`, `adv.`, etc.) and a fixed-width POS column so wrapped multi-line meanings hang-indent
/// strictly aligned with the start of the definition text after the POS label.
pub(crate) fn render_pos_gloss_rows(
    state: AppState,
    raw_gloss: &str,
    meaning_font_size: f32,
    row_gap: f32,
    max_rows: Option<usize>,
    with_test_ids: bool,
) -> View {
    let mut rows = parse_gloss_pos_rows(raw_gloss);
    if let Some(limit) = max_rows {
        rows.truncate(limit);
    }
    let max_pos_chars = rows
        .iter()
        .map(|(pos, _)| pos.chars().count())
        .max()
        .unwrap_or(0);
    let pos_col_w = match max_pos_chars {
        0 => 0.0,
        1..=2 => 30.0,
        3 => 36.0,
        4 => 42.0,
        5 => 48.0,
        _ => 68.0,
    };
    let pos_font_size = (meaning_font_size - 0.5).max(12.5);

    view().w_full().gap(px(row_gap)).children(
        rows.into_iter().enumerate().map(move |(idx, (pos, meaning))| {
            let mut row = view().flex_row().items_start().w_full().gap(px(8.0));
            if with_test_ids {
                row = row.test_id(&format!("vocab-gloss-row-{idx}"));
            }
            if pos_col_w > 0.0 {
                let mut pos_box = view().w(px(pos_col_w)).flex_shrink(0.0);
                if !pos.is_empty() {
                    let mut pos_txt = text(pos)
                        .text_size(px(pos_font_size))
                        .font_weight(FontWeight::SEMIBOLD)
                        .line_height(LineHeight::Multiple(1.55))
                        .text_color(move || state.palette().accent)
                        .number_of_lines(1);
                    if with_test_ids {
                        pos_txt = pos_txt.test_id(&format!("vocab-gloss-pos-{idx}"));
                    }
                    pos_box = pos_box.child(pos_txt);
                }
                row = row.child(pos_box);
            }
            let mut meaning_txt = text(meaning)
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(meaning_font_size))
                .line_height(LineHeight::Multiple(1.5))
                .text_color(move || state.palette().text);
            if with_test_ids {
                meaning_txt = meaning_txt.test_id(&format!("vocab-gloss-meaning-{idx}"));
            }
            row.child(meaning_txt)
        }),
    )
}

fn filter_vocab(
    entries: &[VocabBookEntry],
    filter: VocabFilter,
    query: &str,
    now: i64,
) -> Vec<VocabBookEntry> {
    let q = query.trim().to_lowercase();
    entries
        .iter()
        .filter(|e| match filter {
            VocabFilter::All => true,
            VocabFilter::Due => is_due(e, now),
            VocabFilter::Learning => e.status == "learning",
            VocabFilter::Mastered => e.status == "mastered",
        })
        .filter(|e| {
            q.is_empty()
                || e.word.to_lowercase().contains(&q)
                || e.lemma.to_lowercase().contains(&q)
                || e.gloss
                    .as_deref()
                    .is_some_and(|g| g.to_lowercase().contains(&q))
                || e.context_sentence
                    .as_deref()
                    .is_some_and(|s| s.to_lowercase().contains(&q))
        })
        .cloned()
        .collect()
}

pub fn vocab_page(state: AppState) -> AnyElement {
    let m3 = computed(is_m3_mobile);
    let summary = computed(move || {
        let entries = state.vocab_entries.get();
        let now = now_epoch_ms();
        let total = entries.len();
        let due = entries.iter().filter(|e| is_due(e, now)).count();
        let learning = entries.iter().filter(|e| e.status == "learning").count();
        let mastered = entries.iter().filter(|e| e.status == "mastered").count();
        (total, due, learning, mastered)
    });

    let visible = move || {
        let entries = state.vocab_entries.get();
        let f = state.vocab_filter.get();
        let q = state.vocab_search.get();
        filter_vocab(&entries, f, &q, now_epoch_ms())
    };

    view()
        .flex_1()
        .h_full()
        .bg(move || state.palette().surface_bg(m3.get()))
        // Header (Option A Warm Editorial M3 on Android/mobile; classic header on desktop)
        .child(dynamic(move || {
            if m3.get() {
                view()
                    .px(px(16.0))
                    .pt(px(14.0))
                    .pb(px(10.0))
                    .gap(px(12.0))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0))
                            .child(
                                view()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .gap(px(2.0))
                                    .child(
                                        text(move || state.t("vocabulary"))
                                            .text_size(px(24.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(move || state.palette().m3.on_surface),
                                    )
                                    .child(
                                        text(move || {
                                            let (total, due, _, mastered) = summary.get();
                                            if state.is_english() {
                                                format!("{total} words · {due} due · {mastered} mastered")
                                            } else {
                                                format!("{total} 词 · 待复习 {due} · 已掌握 {mastered}")
                                            }
                                        })
                                        .text_size(px(12.5))
                                        .text_color(move || state.palette().m3.on_surface_variant)
                                        .truncate(),
                                    ),
                            )
                            .child(dynamic(move || {
                                let (_, due, learning, _) = summary.get();
                                if due > 0 {
                                    primary_btn(
                                        state,
                                        move || format!("{} ({due})", state.t("start_review")),
                                        move || state.start_vocab_review(None),
                                    )
                                    .into_element()
                                } else if learning > 0 {
                                    secondary_btn(
                                        state,
                                        move || format!("{} ({learning})", state.t("practice_early")),
                                        move || state.start_vocab_review(None),
                                    )
                                    .into_element()
                                } else {
                                    view().into_element()
                                }
                            })),
                    )
                    .child(m3_search_bar(
                        state,
                        move || state.vocab_search.get(),
                        move || state.t("vocab_search_placeholder").to_string(),
                        move |v: &str| state.vocab_search.set(v.to_string()),
                        None,
                    ))
                    .child(
                        scroll().horizontal().scrollbar(false).child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .child(m3_filter_chip(
                                    state,
                                    move || format!("{} {}", state.t("all"), summary.get().0),
                                    move || state.vocab_filter.get() == VocabFilter::All,
                                    move || state.vocab_filter.set(VocabFilter::All),
                                ))
                                .child(m3_filter_chip(
                                    state,
                                    move || {
                                        format!("{} {}", state.t("due_for_review"), summary.get().1)
                                    },
                                    move || state.vocab_filter.get() == VocabFilter::Due,
                                    move || state.vocab_filter.set(VocabFilter::Due),
                                ))
                                .child(m3_filter_chip(
                                    state,
                                    move || format!("{} {}", state.t("learning"), summary.get().2),
                                    move || state.vocab_filter.get() == VocabFilter::Learning,
                                    move || state.vocab_filter.set(VocabFilter::Learning),
                                ))
                                .child(m3_filter_chip(
                                    state,
                                    move || format!("{} {}", state.t("mastered"), summary.get().3),
                                    move || state.vocab_filter.get() == VocabFilter::Mastered,
                                    move || state.vocab_filter.set(VocabFilter::Mastered),
                                )),
                        ),
                    )
                    .into_element()
            } else {
                view()
                    .px(px(28.0))
                    .pt(px(22.0))
                    .pb(px(14.0))
                    .gap(px(14.0))
                    .border_b_1()
                    .border_color(move || state.palette().border_subtle)
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .child(
                                view()
                                    .gap(px(4.0))
                                    .child(
                                        text(move || state.t("vocabulary"))
                                            .text_size(px(24.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(move || state.palette().text),
                                    )
                                    .child(
                                        text(move || {
                                            let (total, due, _, mastered) = summary.get();
                                            if state.is_english() {
                                                format!("{total} words · {due} due · {mastered} mastered")
                                            } else {
                                                format!("{total} 个单词 · 今日待复习 {due} · 已掌握 {mastered}")
                                            }
                                        })
                                        .text_size(px(13.0))
                                        .text_color(move || state.palette().text_muted),
                                    ),
                            )
                            .child(dynamic(move || {
                                let (_, due, learning, _) = summary.get();
                                if due > 0 {
                                    primary_btn(
                                        state,
                                        move || format!("{} ({due})", state.t("start_review")),
                                        move || state.start_vocab_review(None),
                                    )
                                    .into_element()
                                } else if learning > 0 {
                                    secondary_btn(
                                        state,
                                        move || format!("{} ({learning})", state.t("practice_early")),
                                        move || state.start_vocab_review(None),
                                    )
                                    .into_element()
                                } else {
                                    view().into_element()
                                }
                            })),
                    )
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .flex_wrap()
                            .justify_between()
                            .gap(px(10.0))
                            .child(
                                view()
                                    .flex_row()
                                    .gap(px(6.0))
                                    .child(pill_chip(
                                        state,
                                        move || format!("{} {}", state.t("all"), summary.get().0),
                                        move || state.vocab_filter.get() == VocabFilter::All,
                                        move || state.vocab_filter.set(VocabFilter::All),
                                    ))
                                    .child(pill_chip(
                                        state,
                                        move || {
                                            format!(
                                                "{} {}",
                                                state.t("due_for_review"),
                                                summary.get().1
                                            )
                                        },
                                        move || state.vocab_filter.get() == VocabFilter::Due,
                                        move || state.vocab_filter.set(VocabFilter::Due),
                                    ))
                                    .child(pill_chip(
                                        state,
                                        move || {
                                            format!("{} {}", state.t("learning"), summary.get().2)
                                        },
                                        move || state.vocab_filter.get() == VocabFilter::Learning,
                                        move || state.vocab_filter.set(VocabFilter::Learning),
                                    ))
                                    .child(pill_chip(
                                        state,
                                        move || {
                                            format!("{} {}", state.t("mastered"), summary.get().3)
                                        },
                                        move || state.vocab_filter.get() == VocabFilter::Mastered,
                                        move || state.vocab_filter.set(VocabFilter::Mastered),
                                    )),
                            )
                            .child(
                                view()
                                    .w(px(260.0))
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.0))
                                    .px(px(10.0))
                                    .py(px(6.0))
                                    .rounded(px(9.0))
                                    .bg(move || state.palette().field)
                                    .border_1()
                                    .border_color(move || state.palette().border_subtle)
                                    .child(icon(icons::SEARCH, 14.0, move || {
                                        AdaptiveColor::from(state.palette().text_subtle)
                                    }))
                                    .child(
                                        input()
                                            .flex_1()
                                            .value(move || state.vocab_search.get())
                                            .placeholder(move || {
                                                state.t("vocab_search_placeholder").to_string()
                                            })
                                            .placeholder_color(move || state.palette().text_subtle)
                                            .text_size(px(13.0))
                                            .text_color(move || state.palette().text)
                                            .on_change(move |v: &str| {
                                                state.vocab_search.set(v.to_string())
                                            }),
                                    ),
                            ),
                    )
                    .into_element()
            }
        }))
        // Word list
        .child(
            view().flex_1().child(dynamic(move || {
                let items = visible();
                let is_mobile = m3.get();
                if items.is_empty() {
                    return view()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .p(px(if is_mobile { 28.0 } else { 48.0 }))
                        .gap(px(10.0))
                        .child(
                            text(move || state.t("vocab_empty"))
                                .text_size(px(17.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || state.palette().text),
                        )
                        .child(
                            text(move || state.t("vocab_empty_hint"))
                                .text_size(px(13.5))
                                .text_color(move || state.palette().text_muted)
                                .text_center(),
                        )
                        .into_element();
                }

                let now = now_epoch_ms();
                let english = state.is_english();
                scroll()
                    .flex_1()
                    .child(
                        view()
                            .px(px(if is_mobile { 16.0 } else { 28.0 }))
                            .py(px(if is_mobile { 10.0 } else { 18.0 }))
                            .gap(px(if is_mobile { 10.0 } else { 8.0 }))
                            .children(items.into_iter().take(300).map(|entry| {
                                vocab_row_card(state, entry, now, english)
                            })),
                    )
                    .into_element()
            })),
        )
        .child(when(
            move || state.vocab_menu_lemma.get().is_some(),
            move || vocab_detail_modal(state),
        ))
        .into_element()
}

fn vocab_row_card(
    state: AppState,
    entry: VocabBookEntry,
    now: i64,
    english: bool,
) -> View {
    let phonetic = lookup(&entry.word, &entry.lemma)
        .filter(|d| !d.phonetic.is_empty())
        .map(|d| format!("/{}/", d.phonetic))
        .unwrap_or_default();
    let gloss = entry
        .gloss
        .clone()
        .filter(|g| !g.trim().is_empty())
        .or_else(|| lookup(&entry.word, &entry.lemma).map(|d| d.translation.lines().next().unwrap_or("").to_string()))
        .unwrap_or_default();
    let due = is_due(&entry, now);
    let mastered = entry.status == "mastered";
    let (status_text, _due_dot) = format_compact_status(&entry, now, english);

    let speak_w = entry.word.clone();
    let toggle_lemma = entry.lemma.clone();
    let next_status = if mastered { "learning" } else { "mastered" };
    let menu_lemma = entry.lemma.clone();
    let row_lemma = entry.lemma.clone();

    card_box(state)
        .w_full()
        .flex_row()
        .items_center()
        .justify_between()
        .px(px(16.0))
        .py(px(12.0))
        .gap(px(14.0))
        .overflow_hidden()
        .hover(|s| s.opacity(0.94))
        .cursor(Cursor::Pointer)
        .on_press(move || state.vocab_menu_lemma.set(Some(row_lemma.clone())))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .gap(px(3.0))
                .child(
                    view()
                        .flex_row()
                        .items_baseline()
                        .gap(px(8.0))
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .child(
                            text(entry.word.clone())
                                .text_size(px(15.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(move || state.palette().text),
                        )
                        .when(!entry.lemma.eq_ignore_ascii_case(&entry.word), |v| {
                            v.child(
                                text(entry.lemma.clone())
                                    .text_size(px(12.0))
                                    .text_color(move || state.palette().text_subtle),
                            )
                        })
                        .when(!phonetic.is_empty(), |v| {
                            v.child(
                                text(phonetic)
                                    .text_size(px(12.0))
                                    .text_color(move || state.palette().text_muted),
                            )
                        }),
                )
                .child(
                    text(gloss)
                        .min_w(px(0.0))
                        .text_size(px(13.0))
                        .text_color(move || state.palette().text_muted)
                        .truncate(),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                // Status pill
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(5.0))
                        .px(px(9.0))
                        .py(px(4.0))
                        .rounded(px(999.0))
                        .bg(move || {
                            let p = state.palette();
                            if mastered {
                                p.jade_soft
                            } else if due {
                                p.amber_soft
                            } else {
                                p.field
                            }
                        })
                        .child(
                            view()
                                .w(px(6.0))
                                .h(px(6.0))
                                .rounded(px(999.0))
                                .bg(move || {
                                    let p = state.palette();
                                    if mastered {
                                        p.jade
                                    } else if due {
                                        p.amber
                                    } else {
                                        p.text_subtle
                                    }
                                }),
                        )
                        .child(
                            text(status_text)
                                .text_size(px(11.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || {
                                    let p = state.palette();
                                    if mastered {
                                        p.jade
                                    } else if due {
                                        p.amber
                                    } else {
                                        p.text_muted
                                    }
                                }),
                        ),
                )
                .child(icon_btn(state, icons::VOLUME, 15.0, false, move || {
                    speak_text(speak_w.clone(), state.accent_pref.get_untracked());
                }))
                .child(icon_btn(state, icons::CHECK, 15.0, mastered, move || {
                    state.set_vocab_status(toggle_lemma.clone(), next_status);
                }))
                .child(icon_btn(state, icons::MORE, 15.0, false, move || {
                    state.vocab_menu_lemma.set(Some(menu_lemma.clone()));
                })),
        )
}

fn vocab_detail_modal(state: AppState) -> Overlay {
    let entry_opt = state
        .vocab_menu_lemma
        .get_untracked()
        .and_then(|l| state.vocab_entries.get_untracked().into_iter().find(|e| e.lemma == l));
    let Some(entry) = entry_opt else {
        return overlay();
    };
    let mastered = entry.status == "mastered";
    let level_badge = match entry.level {
        Some(l) if (1..=6).contains(&l) => format!("L{l}"),
        _ => if state.is_english() { "Off-list" } else { "词表外" }.into(),
    };
    let source_book = entry
        .book_id
        .as_deref()
        .and_then(|bid| state.shelf.get_untracked().into_iter().find(|b| b.id == bid));

    let word_speak = entry.word.clone();
    let word_speak_ipa = entry.word.clone();
    let word_accent = entry.word.clone();
    let word_copy = entry.word.clone();
    let phonetic = lookup(&entry.word, &entry.lemma)
        .filter(|d| !d.phonetic.is_empty())
        .map(|d| {
            if d.headword.eq_ignore_ascii_case(&entry.word) {
                format!("/{}/", d.phonetic)
            } else {
                format!("{}  /{}/", d.headword, d.phonetic)
            }
        })
        .unwrap_or_default();
    let review_lemma = entry.lemma.clone();
    let status_lemma = entry.lemma.clone();
    let next_status = if mastered { "learning" } else { "mastered" };
    let remove_lemma = entry.lemma.clone();

    let m3 = is_m3_mobile();
    let body = scroll().child(
        view()
            .p(px(if m3 { 20.0 } else { 22.0 }))
            .gap(px(14.0))
            .child(
                view()
                    .gap(px(4.0))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                view()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .flex_row()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(
                                        text(entry.word.clone())
                                            .text_size(px(if m3 { 24.0 } else { 22.0 }))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(move || state.palette().text),
                                    ),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        view()
                                            .test_id("vocab-detail-accent-btn")
                                            .px(px(8.0))
                                            .py(px(3.5))
                                            .rounded(px(999.0))
                                            .bg(move || {
                                                let p = state.palette();
                                                if m3 { p.m3.surface_container_high } else { p.field }
                                            })
                                            .border_1()
                                            .border_color(move || state.palette().border_subtle)
                                            .hover(|s| s.opacity(0.84))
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
                                    .child(if m3 {
                                        m3_tonal_icon_circle(state, icons::COPY, 16.0, move || {
                                            copy_to_clipboard(word_copy.clone());
                                            state.show_toast(state.t("copied"), false);
                                        })
                                        .test_id("vocab-detail-copy-btn")
                                    } else {
                                        icon_btn(state, icons::COPY, 15.0, false, move || {
                                            copy_to_clipboard(word_copy.clone());
                                            state.show_toast(state.t("copied"), false);
                                        })
                                        .test_id("vocab-detail-copy-btn")
                                    })
                                    .child(if m3 {
                                        m3_tonal_icon_circle(state, icons::VOLUME, 17.0, move || {
                                            speak_text(
                                                word_speak.clone(),
                                                state.accent_pref.get_untracked(),
                                            );
                                        })
                                    } else {
                                        icon_btn(state, icons::VOLUME, 16.0, false, move || {
                                            speak_text(
                                                word_speak.clone(),
                                                state.accent_pref.get_untracked(),
                                            );
                                        })
                                    })
                                    .when(!m3, |v| {
                                        v.child(icon_btn(state, icons::CLOSE, 15.0, false, move || {
                                            state.vocab_menu_lemma.set(None);
                                        }))
                                    }),
                            ),
                    )
                    .when(!phonetic.is_empty(), |v| {
                        v.child(
                            view()
                                .flex_row()
                                .items_center()
                                .cursor(Cursor::Pointer)
                                .hover(|s| s.opacity(0.78))
                                .on_press(move || {
                                    speak_text(
                                        word_speak_ipa.clone(),
                                        state.accent_pref.get_untracked(),
                                    );
                                })
                                .child(
                                    text(phonetic)
                                        .test_id("vocab-detail-phonetic")
                                        .text_size(px(13.5))
                                        .text_color(move || state.palette().text_muted),
                                ),
                        )
                    }),
            )
            .child(
                view()
                    .flex_row()
                    .gap(px(8.0))
                    .child(
                        view()
                            .px(px(9.0))
                            .py(px(3.5))
                            .rounded(px(999.0))
                            .bg(move || {
                                let p = state.palette();
                                if m3 { p.m3.primary_container } else { p.accent_soft }
                            })
                            .child(
                                text(level_badge)
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(move || {
                                        let p = state.palette();
                                        if m3 {
                                            p.m3.on_primary_container
                                        } else {
                                            p.accent
                                        }
                                    }),
                            ),
                    )
                    .child(
                        view()
                            .px(px(9.0))
                            .py(px(3.5))
                            .rounded(px(999.0))
                            .bg(move || {
                                let p = state.palette();
                                if m3 { p.m3.surface_container_high } else { p.field }
                            })
                            .child(
                                text(format!(
                                    "{}: {}",
                                    state.t("total_reviews"),
                                    entry.review_count
                                ))
                                .text_size(px(11.5))
                                .text_color(move || state.palette().text_muted),
                            ),
                    ),
            )
            .when_some(
                entry
                    .gloss
                    .as_deref()
                    .map(crate::services::word_card::sanitize_gloss)
                    .filter(|g| !g.is_empty())
                    .map(str::to_string),
                |v, g| v.child(render_pos_gloss_rows(state, &g, 14.5, 8.0, None, true)),
            )
            .when_some(
                entry.context_sentence.clone().filter(|s| !s.trim().is_empty()),
                |v, ctx| {
                    v.child(
                        view()
                            .p(px(13.0))
                            .rounded(px(14.0))
                            .bg(move || {
                                let p = state.palette();
                                if m3 { p.m3.surface_container_high } else { p.field }
                            })
                            .gap(px(4.0))
                            .when_some(entry.book_title.clone(), |inner, bt| {
                                inner.child(
                                    text(format!("《{bt}》"))
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(move || state.palette().accent)
                                        .number_of_lines(2)
                                        .text_overflow(nsh_core::EllipsizeMode::Tail),
                                )
                            })
                            .child(
                                text(ctx)
                                    .text_size(px(13.0))
                                    .line_height(LineHeight::Multiple(1.48))
                                    .text_color(move || state.palette().text_muted)
                                    .number_of_lines(3),
                            ),
                    )
                },
            )
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(8.0))
                    .pt(px(8.0))
                    .border_t_1()
                    .border_color(move || state.palette().border_subtle)
                    .child(primary_btn(
                        state,
                        move || state.t("vocab_review_single"),
                        move || state.start_vocab_review(Some(review_lemma.clone())),
                    ))
                    .child(secondary_btn(
                        state,
                        move || {
                            if mastered {
                                state.t("keep_learning")
                            } else {
                                state.t("mark_mastered")
                            }
                        },
                        move || {
                            state.set_vocab_status(status_lemma.clone(), next_status);
                            state.vocab_menu_lemma.set(None);
                        },
                    ))
                    .when_some(source_book, |v, book| {
                        v.child(secondary_btn(
                            state,
                            move || state.t("open_source_book"),
                            move || {
                                state.vocab_menu_lemma.set(None);
                                state.open_book(book.clone());
                            },
                        ))
                    })
                    .child(danger_btn(state, move || state.t("remove"), move || {
                        state.remove_vocab(remove_lemma.clone());
                    })),
            ),
    );

    if m3 {
        m3_bottom_sheet(state, 0.76, move || state.vocab_menu_lemma.set(None), body)
    } else {
        modal_shell(state, 440.0, move || state.vocab_menu_lemma.set(None), body)
    }
}

/// Full-window Zen Paper FSRS-5 Flashcard Review Overlay.
pub fn review_stage_overlay(state: AppState) -> Overlay {
    overlay()
        .inset_0()
        .pt(move || safe_area().top)
        .pb(move || safe_area().bottom)
        .bg(move || state.palette().surface_bg(is_m3_mobile()))
        .child(dynamic(move || {
                let Some(sess) = state.review_session.get() else {
                    return view().into_element();
                };

                let total = sess.queue.len().max(1);
                let step = (sess.cursor + 1).min(total);
                let progress_ratio = if sess.finished {
                    1.0
                } else {
                    (sess.cursor as f32) / (total as f32)
                };

                // Top Zen progress header
                let header = view()
                    .px(px(28.0))
                    .py(px(16.0))
                    .gap(px(10.0))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                ghost_btn(
                                    state,
                                    move || format!("← {}", state.t("back_to_vocab")),
                                    move || state.review_session.set(None),
                                ),
                            )
                            .child(
                                text(if state.is_english() {
                                    format!("Round {step} / {total}")
                                } else {
                                    format!("本组复习 {step} / {total}")
                                })
                                .text_size(px(13.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || state.palette().text_muted),
                            )
                            .child(icon_btn(state, icons::CLOSE, 16.0, false, move || {
                                state.review_session.set(None);
                            })),
                    )
                    .child(
                        view()
                            .h(px(4.0))
                            .w_full()
                            .rounded(px(999.0))
                            .bg(move || state.palette().field)
                            .overflow_hidden()
                            .child(
                                view()
                                    .h_full()
                                    .w(percentage(progress_ratio))
                                    .rounded(px(999.0))
                                    .bg(move || state.palette().accent),
                            ),
                    );

                if sess.finished {
                    let now = now_epoch_ms();
                    let remaining_due = build_due_queue(&state.vocab_entries.get(), now).len();
                    return view()
                        .flex_1()
                        .w_full()
                        .h_full()
                        .child(header)
                        .child(
                            view()
                                .flex_1()
                                .items_center()
                                .justify_center()
                                .p(px(28.0))
                                .child(
                                    card_box(state)
                                        .max_w(px(460.0))
                                        .w_full()
                                        .p(px(32.0))
                                        .items_center()
                                        .gap(px(16.0))
                                        .child(
                                            view()
                                                .w(px(56.0))
                                                .h(px(56.0))
                                                .rounded(px(999.0))
                                                .bg(move || state.palette().jade_soft)
                                                .items_center()
                                                .justify_center()
                                                .child(icon(icons::CHECK, 26.0, move || {
                                                    AdaptiveColor::from(state.palette().jade)
                                                })),
                                        )
                                        .child(
                                            text(move || state.t("review_done_title"))
                                                .text_size(px(22.0))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(move || state.palette().text),
                                        )
                                        .child(
                                            text(if state.is_english() {
                                                format!(
                                                    "Reviewed {} · Newly mastered {} · Remaining due {}",
                                                    sess.reviewed_count,
                                                    sess.newly_mastered,
                                                    remaining_due
                                                )
                                            } else {
                                                format!(
                                                    "本次复习 {} 次 · 新掌握 {} 词 · 剩余待复习 {}",
                                                    sess.reviewed_count,
                                                    sess.newly_mastered,
                                                    remaining_due
                                                )
                                            })
                                            .text_size(px(13.5))
                                            .text_color(move || state.palette().text_muted)
                                            .text_center(),
                                        )
                                        .child(
                                            view()
                                                .flex_row()
                                                .gap(px(10.0))
                                                .mt(px(8.0))
                                                .when(remaining_due > 0, |v| {
                                                    v.child(primary_btn(
                                                        state,
                                                        move || {
                                                            format!(
                                                                "{} ({remaining_due})",
                                                                state.t("next_group")
                                                            )
                                                        },
                                                        move || state.start_vocab_review(None),
                                                    ))
                                                })
                                                .child(secondary_btn(
                                                    state,
                                                    move || state.t("back_to_vocab"),
                                                    move || state.review_session.set(None),
                                                )),
                                        ),
                                ),
                        )
                        .into_element();
                }

                let lemma = sess.queue.get(sess.cursor).cloned().unwrap_or_default();
                let Some(entry) = state
                    .vocab_entries
                    .get()
                    .into_iter()
                    .find(|e| e.lemma == lemma)
                else {
                    return view().flex_1().child(header).into_element();
                };

                let dict_entry = lookup(&entry.word, &entry.lemma);
                let phonetic = dict_entry
                    .as_ref()
                    .filter(|d| !d.phonetic.is_empty())
                    .map(|d| format!("/{}/", d.phonetic))
                    .unwrap_or_default();
                let full_gloss = dict_entry
                    .as_ref()
                    .map(|d| d.translation.to_string())
                    .or_else(|| {
                        entry
                            .gloss
                            .as_deref()
                            .map(crate::services::word_card::sanitize_gloss)
                            .map(str::to_string)
                    })
                    .unwrap_or_default();
                let full_gloss_for_box = full_gloss.clone();
                let now = now_epoch_ms();
                let english = state.is_english();
                let card = FsrsCard::from_entry(&entry);
                let previews = preview_intervals(&card, now, english);
                let source_book = entry
                    .book_id
                    .as_deref()
                    .and_then(|bid| state.shelf.get().into_iter().find(|b| b.id == bid));

                let word_speak = entry.word.clone();
                let word_accent = entry.word.clone();
                let ctx_opt = entry
                    .context_sentence
                    .clone()
                    .filter(|s| !s.trim().is_empty());

                // Diagonal hatch canvas veil before reveal
                let veil_box = if !sess.revealed {
                    let p = state.palette();
                    let hatch_color = p.border;
                    let fill_color = p.field;
                    view()
                        .h(px(176.0))
                        .w_full()
                        .rounded(px(12.0))
                        .overflow_hidden()
                        .relative()
                        .border_1()
                        .border_color(move || state.palette().border_subtle)
                        .cursor(Cursor::Pointer)
                        .on_press(move || {
                            state.review_session.update(|s| {
                                if let Some(s) = s {
                                    s.revealed = true;
                                }
                            });
                        })
                        .child(
                            canvas(move || {
                                let mut painter = Painter::new()
                                    .fill_color(fill_color)
                                    .fill_rect(0.0_f32, 0.0_f32, 900.0_f32, 220.0_f32)
                                    .stroke_color(hatch_color.opacity(0.45))
                                    .line_width(1.0_f32);
                                let mut x = -220.0f32;
                                while x < 920.0 {
                                    painter = painter
                                        .begin_path()
                                        .move_to(x, 220.0_f32)
                                        .line_to(x + 220.0, 0.0_f32)
                                        .stroke();
                                    x += 14.0;
                                }
                                painter
                            })
                            .absolute()
                            .inset_0(),
                        )
                        .child(
                            view()
                                .flex_1()
                                .items_center()
                                .justify_center()
                                .child(
                                    view()
                                        .px(px(16.0))
                                        .py(px(8.0))
                                        .rounded(px(999.0))
                                        .bg(move || state.palette().card.opacity(0.92))
                                        .border_1()
                                        .border_color(move || state.palette().border)
                                        .child(
                                            text(move || state.t("tap_to_reveal"))
                                                .text_size(px(13.0))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(move || state.palette().text_muted),
                                        ),
                                ),
                        )
                } else {
                    view()
                        .h(px(176.0))
                        .w_full()
                        .rounded(px(12.0))
                        .bg(move || state.palette().field.opacity(0.6))
                        .border_1()
                        .border_color(move || state.palette().border_subtle)
                        .child(
                            scroll().flex_1().child(
                                view().p(px(16.0)).child(render_pos_gloss_rows(
                                    state,
                                    &full_gloss_for_box,
                                    14.5,
                                    6.0,
                                    Some(8),
                                    false,
                                )),
                            ),
                        )
                };

                view()
                    .flex_1()
                    .w_full()
                    .h_full()
                    .child(header)
                    .child(
                        view()
                            .flex_1()
                            .items_center()
                            .justify_center()
                            .px(px(24.0))
                            .child(
                                card_box(state)
                                    .max_w(px(600.0))
                                    .w_full()
                                    .p(px(28.0))
                                    .gap(px(18.0))
                                    // Word + Phonetic + TTS + Accent
                                    .child(
                                        view()
                                            .items_center()
                                            .gap(px(8.0))
                                            .child(
                                                text(entry.word.clone())
                                                    .text_size(px(32.0))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(move || state.palette().text),
                                            )
                                            .child(
                                                view()
                                                    .flex_row()
                                                    .items_center()
                                                    .gap(px(10.0))
                                                    .when(!phonetic.is_empty(), |v| {
                                                        v.child(
                                                            text(phonetic)
                                                                .text_size(px(14.5))
                                                                .text_color(move || {
                                                                    state.palette().text_muted
                                                                }),
                                                        )
                                                    })
                                                    .child(icon_btn(
                                                        state,
                                                        icons::VOLUME,
                                                        16.0,
                                                        false,
                                                        move || {
                                                            speak_text(
                                                                word_speak.clone(),
                                                                state.accent_pref.get_untracked(),
                                                            );
                                                        },
                                                    ))
                                                    .child(
                                                        view()
                                                            .px(px(8.0))
                                                            .py(px(3.0))
                                                            .rounded(px(999.0))
                                                            .bg(move || state.palette().field)
                                                            .cursor(Cursor::Pointer)
                                                            .on_press(move || {
                                                                let next = state
                                                                    .accent_pref
                                                                    .get_untracked()
                                                                    .toggle();
                                                                state.set_pronunciation_accent(
                                                                    next,
                                                                );
                                                                speak_text(
                                                                    word_accent.clone(),
                                                                    next,
                                                                );
                                                            })
                                                            .child(
                                                                text(move || {
                                                                    state
                                                                        .accent_pref
                                                                        .get()
                                                                        .short_label(
                                                                            state.is_english(),
                                                                        )
                                                                })
                                                                .text_size(px(11.5))
                                                                .font_weight(FontWeight::SEMIBOLD)
                                                                .text_color(move || {
                                                                    state.palette().accent
                                                                }),
                                                            ),
                                                    ),
                                            ),
                                    )
                                    // Source book + Context sentence
                                    .when_some(ctx_opt, |v, ctx| {
                                        let highlighted = highlight_word_in_sentence(
                                            &ctx,
                                            &entry.word,
                                            &entry.lemma,
                                        );
                                        let speak_ctx = ctx.clone();
                                        v.child(
                                            view()
                                                .p(px(14.0))
                                                .rounded(px(11.0))
                                                .bg(move || state.palette().field.opacity(0.65))
                                                .gap(px(6.0))
                                                .child(
                                                    view()
                                                        .flex_row()
                                                        .items_center()
                                                        .justify_between()
                                                        .child(
                                                            text(
                                                                entry
                                                                    .book_title
                                                                    .clone()
                                                                    .map(|t| format!("《{t}》"))
                                                                    .unwrap_or_else(|| {
                                                                        state
                                                                            .t("book_context")
                                                                            .into()
                                                                    }),
                                                            )
                                                            .text_size(px(11.5))
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(move || {
                                                                state.palette().accent
                                                            }),
                                                        )
                                                        .child(
                                                            view()
                                                                .flex_row()
                                                                .gap(px(6.0))
                                                                .child(ghost_btn(
                                                                    state,
                                                                    move || {
                                                                        state.t("speak_sentence")
                                                                    },
                                                                    move || {
                                                                        speak_text(
                                                                            speak_ctx.clone(),
                                                                            state
                                                                                .accent_pref
                                                                                .get_untracked(),
                                                                        );
                                                                    },
                                                                ))
                                                                .when_some(
                                                                    source_book.clone(),
                                                                    |inner, book| {
                                                                        inner.child(ghost_btn(
                                                                            state,
                                                                            move || {
                                                                                state.t(
                                                                                    "open_source_book",
                                                                                )
                                                                            },
                                                                            move || {
                                                                                state
                                                                                    .review_session
                                                                                    .set(None);
                                                                                state.open_book(
                                                                                    book.clone(),
                                                                                );
                                                                            },
                                                                        ))
                                                                    },
                                                                ),
                                                        ),
                                                )
                                                .child(
                                                    text(highlighted)
                                                        .text_size(px(14.0))
                                                        .line_height(LineHeight::Multiple(1.55))
                                                        .text_color(move || {
                                                            state.palette().text_muted
                                                        }),
                                                ),
                                        )
                                    })
                                    // Fixed-height veiled/revealed definition box
                                    .child(veil_box)
                                    // Reveal CTA or 4-Grade FSRS Rating Bar
                                    .child(if !sess.revealed {
                                        view().items_center().child(primary_btn(
                                            state,
                                            move || state.t("show_definition"),
                                            move || {
                                                state.review_session.update(|s| {
                                                    if let Some(s) = s {
                                                        s.revealed = true;
                                                    }
                                                });
                                            },
                                        ))
                                    } else {
                                        view().flex_row().gap(px(8.0)).children(
                                            FsrsRating::ALL.into_iter().enumerate().map(
                                                |(idx, rating)| {
                                                    let interval_str = previews
                                                        .iter()
                                                        .find(|(r, _)| *r == rating)
                                                        .map(|(_, s)| s.clone())
                                                        .unwrap_or_default();
                                                    let label = rating.label(english);
                                                    let selected = sess.selected_rating == idx;
                                                    view()
                                                        .flex_1()
                                                        .py(px(11.0))
                                                        .px(px(8.0))
                                                        .rounded(px(11.0))
                                                        .items_center()
                                                        .gap(px(3.0))
                                                        .bg(move || {
                                                            let p = state.palette();
                                                            if selected {
                                                                p.accent
                                                            } else {
                                                                p.field
                                                            }
                                                        })
                                                        .border_1()
                                                        .border_color(move || {
                                                            let p = state.palette();
                                                            if selected {
                                                                p.accent
                                                            } else {
                                                                p.border
                                                            }
                                                        })
                                                        .hover(|s| s.opacity(0.9))
                                                        .cursor(Cursor::Pointer)
                                                        .on_press(move || {
                                                            state.submit_fsrs_rating(rating);
                                                        })
                                                        .child(
                                                            text(format!("{} · {label}", idx + 1))
                                                                .text_size(px(13.5))
                                                                .font_weight(FontWeight::SEMIBOLD)
                                                                .text_color(move || {
                                                                    let p = state.palette();
                                                                    if selected {
                                                                        p.accent_fg
                                                                    } else {
                                                                        p.text
                                                                    }
                                                                }),
                                                        )
                                                        .child(
                                                            text(interval_str)
                                                                .text_size(px(11.5))
                                                                .text_color(move || {
                                                                    let p = state.palette();
                                                                    if selected {
                                                                        p.accent_fg.opacity(0.85)
                                                                    } else {
                                                                        p.text_subtle
                                                                    }
                                                                }),
                                                        )
                                                },
                                            ),
                                        )
                                    }),
                            ),
                    )
                    // Keyboard shortcut hint footer
                    .child(
                        view().py(px(14.0)).items_center().child(
                            text(move || state.t("review_shortcut_hint"))
                                .text_size(px(11.5))
                                .text_color(move || state.palette().text_subtle),
                        ),
                    )
                    .into_element()
            }))
}
