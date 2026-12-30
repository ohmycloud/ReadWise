//! Top-level responsive application shell:
//! - Desktop: Editorial left navigation rail (216px) with Continue Reading card, due badge,
//!   light/dark switcher, and drag-and-drop EPUB/PDF import.
//! - Compact / Mobile (< 760pt): Bottom 4-tab navigation bar + Profile detail back bar.
//! - Full-screen modes: Reader and FSRS Vocabulary Review hide navigation chrome cleanly.

use std::path::PathBuf;

use nsh_core::prelude::*;
use readwise_core::vocab::fsrs::{FsrsRating, is_due, now_epoch_ms};

use crate::icons::{self, icon};
use crate::palette::is_m3_mobile;
use crate::services::tts::speak_text;
use crate::state::{AppPage, AppState, ReaderPopover};
use crate::ui::components::{book_cover, toast_overlay};

fn parse_file_uri(uri: &str) -> Option<PathBuf> {
    let raw = uri.strip_prefix("file://").unwrap_or(uri);
    let mut bytes = Vec::with_capacity(raw.len());
    let mut iter = raw.as_bytes().iter().copied();
    while let Some(b) = iter.next() {
        if b == b'%' {
            let hi = iter.next().and_then(|c| (c as char).to_digit(16));
            let lo = iter.next().and_then(|c| (c as char).to_digit(16));
            if let (Some(h), Some(l)) = (hi, lo) {
                bytes.push((h * 16 + l) as u8);
            }
        } else {
            bytes.push(b);
        }
    }
    let decoded = String::from_utf8(bytes).ok()?;
    let path = PathBuf::from(decoded);
    path.is_file().then_some(path)
}

pub fn app_shell(state: AppState) -> View {
    register_global_shortcuts(state);

    let is_compact = computed(move || window().width < px(760.0));
    let show_sidebar = computed(move || {
        !is_compact.get()
            && state.page.get() != AppPage::Reader
            && state.review_session.get().is_none()
    });
    let show_bottom_nav = computed(move || {
        is_compact.get()
            && state.page.get() != AppPage::Reader
            && state.review_session.get().is_none()
    });
    let show_profile_back = computed(move || {
        is_compact.get()
            && state.back_to_profile.get()
            && matches!(
                state.page.get(),
                AppPage::Notes
                    | AppPage::Statistics
                    | AppPage::Chat
                    | AppPage::Skills
                    | AppPage::Themes
                    | AppPage::Settings
            )
    });

    view()
        .flex_1()
        .w_full()
        .h_full()
        .pt(move || safe_area().top)
        .pb(move || {
            if show_bottom_nav.get() {
                px(0.0)
            } else {
                safe_area().bottom
            }
        })
        .pl(move || safe_area().left)
        .pr(move || safe_area().right)
        .bg(move || state.palette().surface_bg(is_m3_mobile()))
        .text_color(move || state.palette().text)
        .on_file_drop(move |ev: &FileDropEvent| {
            let paths: Vec<PathBuf> = ev
                .uris
                .iter()
                .filter_map(|u| parse_file_uri(u))
                .collect();
            if !paths.is_empty() {
                state.import_book_paths(paths);
            }
        })
        .child(
            view()
                .flex_1()
                .flex_row()
                .w_full()
                .h_full()
                .child(when(show_sidebar, move || desktop_sidebar(state)))
                .child(
                    view()
                        .flex_1()
                        .h_full()
                        .overflow_hidden()
                        .child(when(show_profile_back, move || profile_back_bar(state)))
                        .child(dynamic(move || match state.page.get() {
                            AppPage::Library => crate::ui::library::library_page(state),
                            AppPage::Reader => crate::ui::reader::reader_page(state),
                            AppPage::Notes => crate::ui::notes::notes_page(state),
                            AppPage::Vocab => crate::ui::vocab::vocab_page(state),
                            AppPage::Statistics => crate::ui::statistics::statistics_page(state),
                            AppPage::Chat => crate::ui::chat::chat_page(state),
                            AppPage::Skills => crate::ui::skills::skills_page(state),
                            AppPage::Themes => crate::ui::themes::themes_page(state),
                            AppPage::Settings => {
                                crate::ui::settings::settings_page(state).into_element()
                            }
                            AppPage::ReadingHome => crate::ui::library::reading_home_page(state),
                            AppPage::Profile => crate::ui::library::profile_page(state),
                        }))
                        .child(when(show_bottom_nav, move || mobile_bottom_nav(state))),
                ),
        )
        // Full-window FSRS Zen Review overlay
        .child(when(
            move || state.review_session.get().is_some(),
            move || crate::ui::vocab::review_stage_overlay(state),
        ))
        // Floating toast notification
        .child(toast_overlay(state))
}

fn desktop_sidebar(state: AppState) -> View {
    let due_count = computed(move || {
        let now = now_epoch_ms();
        state
            .vocab_entries
            .get()
            .iter()
            .filter(|e| is_due(e, now))
            .count()
    });

    let nav_item = |svg_icon: &'static str,
                    label_key: &'static str,
                    target: AppPage,
                    badge: Option<Box<dyn Fn() -> Option<String>>>| {
        let is_active = computed(move || {
            let cur = state.page.get();
            cur == target || (target == AppPage::Reader && cur == AppPage::ReadingHome)
        });
        view()
            .flex_row()
            .items_center()
            .justify_between()
            .px(px(12.0))
            .py(px(9.0))
            .rounded(px(10.0))
            .bg(move || {
                if is_active.get() {
                    state.palette().accent_soft
                } else {
                    transparent_black()
                }
            })
            .hover(|s| s.opacity(0.86))
            .active(|s| s.opacity(0.72))
            .cursor(Cursor::Pointer)
            .on_press(move || {
                state.back_to_profile.set(false);
                state.navigate(target);
            })
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(icon(svg_icon, 16.5, move || {
                        let p = state.palette();
                        if is_active.get() {
                            AdaptiveColor::from(p.accent)
                        } else {
                            AdaptiveColor::from(p.text_muted)
                        }
                    }))
                    .child(
                        text(move || state.t(label_key))
                            .text_size(px(13.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(move || {
                                let p = state.palette();
                                if is_active.get() { p.accent } else { p.text }
                            }),
                    ),
            )
            .when(badge.is_some(), move |v| {
                let badge = badge.unwrap();
                v.child(dynamic(move || {
                    badge().map(|val| {
                        view()
                            .px(px(7.0))
                            .py(px(2.0))
                            .rounded(px(999.0))
                            .bg(move || state.palette().amber_soft)
                            .child(
                                text(val)
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(move || state.palette().amber),
                            )
                    })
                }))
            })
    };

    view()
        .w(px(220.0))
        .h_full()
        .bg(move || state.palette().sidebar)
        .border_r_1()
        .border_color(move || state.palette().border_subtle)
        .px(px(14.0))
        .py(px(18.0))
        .justify_between()
        .child(
            view()
                .gap(px(16.0))
                // Brand mark
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .px(px(6.0))
                        .py(px(4.0))
                        .child(
                            view()
                                .w(px(32.0))
                                .h(px(32.0))
                                .rounded(px(9.0))
                                .bg(move || state.palette().accent)
                                .items_center()
                                .justify_center()
                                .child(icon(icons::BRAND_SEAL, 17.0, move || {
                                    AdaptiveColor::from(state.palette().accent_fg)
                                })),
                        )
                        .child(
                            view()
                                .gap(px(1.0))
                                .child(
                                    text("ReadWise")
                                        .text_size(px(15.5))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(move || state.palette().text),
                                )
                                .child(
                                    text(move || state.t("app_tagline"))
                                        .text_size(px(10.5))
                                        .text_color(move || state.palette().text_subtle),
                                ),
                        ),
                )
                // Primary nav list
                .child(
                    view()
                        .gap(px(3.0))
                        .child(nav_item(icons::LIBRARY, "library", AppPage::Library, None))
                        .child(nav_item(icons::BOOK_OPEN, "reader", AppPage::Reader, None))
                        .child(nav_item(icons::NOTES, "notes", AppPage::Notes, None))
                        .child(nav_item(
                            icons::VOCAB,
                            "vocabulary",
                            AppPage::Vocab,
                            Some(Box::new(move || {
                                let n = due_count.get();
                                (n > 0).then(|| n.to_string())
                            })),
                        ))
                        .child(nav_item(
                            icons::STATS,
                            "statistics",
                            AppPage::Statistics,
                            None,
                        ))
                        .child(nav_item(icons::CHAT, "chat", AppPage::Chat, None))
                        .child(nav_item(icons::SPARKLES, "skills", AppPage::Skills, None))
                        .child(nav_item(icons::PALETTE, "themes", AppPage::Themes, None)),
                )
                // Continue Reading mini card
                .child(dynamic(move || {
                    let book = state.most_recent_book()?;
                    let open_book = book.clone();
                    let pct = if book.status == "completed" {
                        100
                    } else if book.progress_total > 0 {
                        ((book.progress_current * 100) / book.progress_total).clamp(0, 100)
                    } else {
                        0
                    };
                    Some(
                        view()
                            .p(px(10.0))
                            .rounded(px(12.0))
                            .bg(move || state.palette().card)
                            .border_1()
                            .border_color(move || state.palette().border_subtle)
                            .gap(px(8.0))
                            .cursor(Cursor::Pointer)
                            .hover(|s| s.opacity(0.92))
                            .on_press(move || state.open_book(open_book.clone()))
                            .child(
                                text(move || state.t("continue_reading"))
                                    .text_size(px(10.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(move || state.palette().accent),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(book_cover(
                                        &book.title,
                                        &book.author,
                                        book.cover_abs_path.as_deref(),
                                        32.0,
                                        44.0,
                                    ))
                                    .child(
                                        view()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .overflow_hidden()
                                            .gap(px(4.0))
                                            .child(
                                                text(book.title.clone())
                                                    .text_size(px(12.0))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(move || state.palette().text)
                                                    .number_of_lines(2)
                                                    .text_overflow(nsh_core::EllipsizeMode::Tail),
                                            )
                                            .child(
                                                view()
                                                    .h(px(3.0))
                                                    .w_full()
                                                    .rounded(px(999.0))
                                                    .bg(move || state.palette().field)
                                                    .overflow_hidden()
                                                    .child(
                                                        view()
                                                            .h_full()
                                                            .w(percentage(pct as f32 / 100.0))
                                                            .bg(move || state.palette().accent),
                                                    ),
                                            ),
                                    ),
                            ),
                    )
                })),
        )
        // Bottom footer: Settings
        .child(
            view()
                .pt(px(12.0))
                .border_t_1()
                .border_color(move || state.palette().border_subtle)
                .gap(px(4.0))
                .child(when(
                    move || state.db_error.get().is_some(),
                    move || {
                        text(move || state.db_error.get().unwrap_or_default())
                            .text_size(px(11.0))
                            .text_color(move || state.palette().danger)
                            .px(px(8.0))
                    },
                ))
                .child(nav_item(
                    icons::SETTINGS,
                    "settings",
                    AppPage::Settings,
                    None,
                )),
        )
}

/// Standard full-width Material Design 3 Navigation Bar (`80dp` + edge-to-edge bottom safe area)
/// with Warm Editorial terracotta Active Indicator Pill (`#FFDBD0`) and live due-vocab badge.
fn mobile_bottom_nav(state: AppState) -> View {
    let due_count = computed(move || {
        let now = now_epoch_ms();
        state
            .vocab_entries
            .get()
            .iter()
            .filter(|e| is_due(e, now))
            .count()
    });

    let tab_btn = |svg_icon: &'static str,
                   label_key: &'static str,
                   target: AppPage,
                   test_id: &'static str,
                   show_due_badge: bool| {
        let active = computed(move || {
            let cur = state.page.get();
            cur == target
                || (target == AppPage::Profile
                    && state.back_to_profile.get()
                    && matches!(
                        cur,
                        AppPage::Notes
                            | AppPage::Chat
                            | AppPage::Skills
                            | AppPage::Themes
                            | AppPage::Settings
                    ))
        });
        view()
            .test_id(test_id)
            .flex_1()
            .pt(px(10.0))
            .pb(px(10.0))
            .items_center()
            .justify_center()
            .gap(px(4.0))
            .cursor(Cursor::Pointer)
            .on_press(move || {
                state.back_to_profile.set(false);
                state.navigate(target);
            })
            // M3 Active Indicator Pill (`54dp × 32dp`, full pill)
            .child(
                view()
                    .relative()
                    .w(px(54.0))
                    .h(px(32.0))
                    .rounded(px(16.0))
                    .items_center()
                    .justify_center()
                    .bg(move || {
                        if active.get() {
                            state.palette().m3.primary_container
                        } else {
                            transparent_black()
                        }
                    })
                    .child(icon(svg_icon, 20.0, move || {
                        let m3 = state.palette().m3;
                        if active.get() {
                            AdaptiveColor::from(m3.primary)
                        } else {
                            AdaptiveColor::from(m3.on_surface_variant)
                        }
                    }))
                    .when(show_due_badge, |v| {
                        v.child(dynamic(move || {
                            let n = due_count.get();
                            (n > 0).then(|| {
                                let label = if n > 99 {
                                    "99+".to_string()
                                } else {
                                    n.to_string()
                                };
                                view()
                                    .absolute()
                                    .top(px(1.0))
                                    .right(px(5.0))
                                    .min_w(px(16.0))
                                    .h(px(16.0))
                                    .px(px(4.0))
                                    .rounded(px(999.0))
                                    .bg(move || state.palette().m3.primary)
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        text(label)
                                            .text_size(px(9.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(move || state.palette().m3.on_primary),
                                    )
                            })
                        }))
                    }),
            )
            .child(
                text(move || state.t(label_key))
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || {
                        let m3 = state.palette().m3;
                        if active.get() {
                            m3.primary
                        } else {
                            m3.on_surface_variant
                        }
                    })
                    .number_of_lines(1),
            )
    };

    view()
        .test_id("m3-nav-bar")
        .flex_row()
        .w_full()
        .px(px(4.0))
        .pb(move || safe_area().bottom)
        .bg(move || state.palette().m3.nav_bar)
        .border_t_1()
        .border_color(move || state.palette().m3.outline_variant.opacity(0.45))
        .child(tab_btn(
            icons::BOOK_OPEN,
            "reader_short",
            AppPage::ReadingHome,
            "m3-nav-reader",
            false,
        ))
        .child(tab_btn(
            icons::LIBRARY,
            "library_short",
            AppPage::Library,
            "m3-nav-library",
            false,
        ))
        .child(tab_btn(
            icons::VOCAB,
            "vocab_short",
            AppPage::Vocab,
            "m3-nav-vocab",
            true,
        ))
        .child(tab_btn(
            icons::STATS,
            "stats_short",
            AppPage::Statistics,
            "m3-nav-stats",
            false,
        ))
        .child(tab_btn(
            icons::USER,
            "me_short",
            AppPage::Profile,
            "m3-nav-profile",
            false,
        ))
}

fn profile_back_bar(state: AppState) -> View {
    view()
        .flex_row()
        .items_center()
        .h(px(52.0))
        .px(px(10.0))
        .gap(px(8.0))
        .bg(move || state.palette().m3.surface)
        .border_b_1()
        .border_color(move || state.palette().m3.outline_variant.opacity(0.35))
        .child(
            view()
                .w(px(40.0))
                .h(px(40.0))
                .rounded(px(999.0))
                .items_center()
                .justify_center()
                .hover(|s| s.opacity(0.8))
                .active(|s| s.opacity(0.65))
                .cursor(Cursor::Pointer)
                .on_press(move || {
                    state.back_to_profile.set(false);
                    state.navigate(AppPage::Profile);
                })
                .child(icon(icons::ARROW_LEFT, 20.0, move || {
                    AdaptiveColor::from(state.palette().m3.on_surface)
                })),
        )
        .child(
            text(move || match state.page.get() {
                AppPage::Notes => state.t("notes"),
                AppPage::Statistics => state.t("reading_statistics"),
                AppPage::Chat => state.t("chat"),
                AppPage::Skills => state.t("skills"),
                AppPage::Themes => state.t("themes"),
                AppPage::Settings => state.t("settings"),
                _ => state.t("me"),
            })
            .text_size(px(17.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(move || state.palette().m3.on_surface),
        )
}

fn register_global_shortcuts(state: AppState) {
    // Escape closes overlays step by step (review -> lightbox -> word card -> selection -> popovers -> modals).
    on_key("escape", move |_| {
        if state.review_session.get_untracked().is_some() {
            state.review_session.set(None);
            return;
        }
        if state.lightbox_image.get_untracked().is_some() {
            state.lightbox_image.set(None);
            return;
        }
        if state.table_preview.get_untracked().is_some() {
            state.table_preview.set(None);
            return;
        }
        if state.footnote_preview.get_untracked().is_some() {
            state.footnote_preview.set(None);
            return;
        }
        if state.word_card.get_untracked().is_some() {
            state.word_card.set(None);
            return;
        }
        if state.selection.get_untracked().is_some() {
            state.selection.set(None);
            return;
        }
        if state.reader_popover.get_untracked() != ReaderPopover::None {
            state.reader_popover.set(ReaderPopover::None);
            return;
        }
        if state.import_modal_open.get_untracked() {
            state.import_modal_open.set(false);
            return;
        }
        if state.note_composer.get_untracked().is_some() {
            state.note_composer.set(None);
            return;
        }
        if state.active_note_id.get_untracked().is_some() {
            state.active_note_id.set(None);
            return;
        }
        if state.book_menu_id.get_untracked().is_some() {
            state.book_menu_id.set(None);
            return;
        }
        if state.rename_modal.get_untracked().is_some() {
            state.rename_modal.set(None);
            return;
        }
        if state.tags_modal.get_untracked().is_some() {
            state.tags_modal.set(None);
            return;
        }
        if state.delete_modal.get_untracked().is_some() {
            state.delete_modal.set(None);
            return;
        }
        if state.vocab_menu_lemma.get_untracked().is_some() {
            state.vocab_menu_lemma.set(None);
            return;
        }
        if state.chat_is_streaming.get_untracked() {
            state.stop_chat_stream();
            return;
        }
        if state.page.get_untracked() == AppPage::Reader && state.reader_ai_open.get_untracked() {
            state.reader_ai_open.set(false);
            return;
        }
        if state.page.get_untracked() == AppPage::Reader && state.focus_mode.get_untracked() {
            state.toggle_focus_mode();
        }
    });

    // Helper predicate: true when Reader has keyboard focus with zero text inputs / overlays active.
    let reader_keys_free = move || {
        state.page.get_untracked() == AppPage::Reader
            && state.review_session.get_untracked().is_none()
            && state.reader_popover.get_untracked() == ReaderPopover::None
            && !state.reader_ai_open.get_untracked()
            && state.word_card.get_untracked().is_none()
            && state.selection.get_untracked().is_none()
            && state.note_composer.get_untracked().is_none()
            && state.active_note_id.get_untracked().is_none()
            && state.footnote_preview.get_untracked().is_none()
            && state.table_preview.get_untracked().is_none()
            && state.lightbox_image.get_untracked().is_none()
    };

    // Cmd/Ctrl+F: In-book search when reading (Torto-style desktop muscle memory).
    for key in ["cmd+f", "ctrl+f"] {
        on_key(key, move |_| {
            if state.page.get_untracked() == AppPage::Reader
                && state.review_session.get_untracked().is_none()
            {
                state.word_card.set(None);
                state.selection.set(None);
                state.reader_popover.set(ReaderPopover::Search);
            }
        });
    }

    // Cmd/Ctrl+,: Open Preferences / Settings.
    for key in ["cmd+,", "ctrl+,"] {
        on_key(key, move |_| {
            if state.review_session.get_untracked().is_none() {
                state.reader_popover.set(ReaderPopover::None);
                state.navigate(AppPage::Settings);
            }
        });
    }

    // F: Toggle Focus Mode in Reader.
    on_key("f", move |_| {
        if reader_keys_free() {
            state.toggle_focus_mode();
        }
    });

    // Up / Down: Step active note when inspecting, or focused paragraph in Focus Mode.
    on_key("up", move |_| {
        if state.page.get_untracked() == AppPage::Reader
            && state.active_note_id.get_untracked().is_some()
            && !state.active_note_editing.get_untracked()
        {
            state.step_active_note(-1);
            return;
        }
        if reader_keys_free() && state.focus_mode.get_untracked() {
            state.step_focus_block(-1);
        }
    });
    on_key("down", move |_| {
        if state.page.get_untracked() == AppPage::Reader
            && state.active_note_id.get_untracked().is_some()
            && !state.active_note_editing.get_untracked()
        {
            state.step_active_note(1);
            return;
        }
        if reader_keys_free() && state.focus_mode.get_untracked() {
            state.step_focus_block(1);
        }
    });

    // 0: Preview referenced figure or table in Focus Mode.
    on_key("0", move |_| {
        if reader_keys_free() && state.focus_mode.get_untracked() {
            state.focus_preview_reference();
        }
    });

    // Space: reveal definition in Vocab Review, step paragraph in Focus Mode, or next page in Reader.
    on_key("space", move |_| {
        if let Some(mut sess) = state.review_session.get_untracked() {
            if sess.finished {
                state.review_session.set(None);
            } else if !sess.revealed {
                sess.revealed = true;
                state.review_session.set(Some(sess));
            }
            return;
        }
        if reader_keys_free() {
            if state.focus_mode.get_untracked() {
                state.step_focus_block(1);
            } else {
                crate::ui::reader::turn_page_next(state);
            }
        }
    });

    // Enter: reveal or submit highlighted FSRS rating in Vocab Review.
    on_key("enter", move |_| {
        if let Some(mut sess) = state.review_session.get_untracked() {
            if sess.finished {
                state.start_vocab_review(None);
            } else if !sess.revealed {
                sess.revealed = true;
                state.review_session.set(Some(sess));
            } else {
                let rating = FsrsRating::ALL[sess.selected_rating.min(3)];
                state.submit_fsrs_rating(rating);
            }
        }
    });

    // ArrowRight / PageDown
    for key in ["right", "pagedown"] {
        on_key(key, move |_| {
            if let Some(mut sess) = state.review_session.get_untracked() {
                if sess.revealed && !sess.finished {
                    sess.selected_rating = (sess.selected_rating + 1) % 4;
                    state.review_session.set(Some(sess));
                }
                return;
            }
            if state.page.get_untracked() == AppPage::Reader
                && state.active_note_id.get_untracked().is_some()
                && !state.active_note_editing.get_untracked()
            {
                state.step_active_note(1);
                return;
            }
            if reader_keys_free() {
                if state.focus_mode.get_untracked() {
                    state.step_focus_block(1);
                } else {
                    crate::ui::reader::turn_page_next(state);
                }
            }
        });
    }

    // ArrowLeft / PageUp
    for key in ["left", "pageup"] {
        on_key(key, move |_| {
            if let Some(mut sess) = state.review_session.get_untracked() {
                if sess.revealed && !sess.finished {
                    sess.selected_rating = (sess.selected_rating + 3) % 4;
                    state.review_session.set(Some(sess));
                }
                return;
            }
            if state.page.get_untracked() == AppPage::Reader
                && state.active_note_id.get_untracked().is_some()
                && !state.active_note_editing.get_untracked()
            {
                state.step_active_note(-1);
                return;
            }
            if reader_keys_free() {
                if state.focus_mode.get_untracked() {
                    state.step_focus_block(-1);
                } else {
                    crate::ui::reader::turn_page_prev(state);
                }
            }
        });
    }

    // Shift+Right / Shift+Left: jump chapters in Reader.
    on_key("shift+right", move |_| {
        if state.page.get_untracked() == AppPage::Reader {
            state.next_non_blank_chapter();
        }
    });
    on_key("shift+left", move |_| {
        if state.page.get_untracked() == AppPage::Reader {
            state.prev_non_blank_chapter();
        }
    });
    on_key("home", move |_| {
        if state.page.get_untracked() == AppPage::Reader {
            state.page_idx.set(0);
        }
    });

    // `]` / `[` in Reader: jump sequentially through anchored notes on the page / chapter
    // (works both to start a review flow from reading and while the note inspector card is open).
    on_key("]", move |_| {
        if state.page.get_untracked() == AppPage::Reader
            && !state.active_note_editing.get_untracked()
            && (state.active_note_id.get_untracked().is_some() || reader_keys_free())
        {
            state.step_active_note(1);
        }
    });
    on_key("[", move |_| {
        if state.page.get_untracked() == AppPage::Reader
            && !state.active_note_editing.get_untracked()
            && (state.active_note_id.get_untracked().is_some() || reader_keys_free())
        {
            state.step_active_note(-1);
        }
    });

    // Tab in Vocab Review (cycle rating) OR Focus Mode (Ask AI about active paragraph)
    on_key("tab", move |_| {
        if let Some(mut sess) = state.review_session.get_untracked()
            && sess.revealed
            && !sess.finished
        {
            sess.selected_rating = (sess.selected_rating + 1) % 4;
            state.review_session.set(Some(sess));
            return;
        }
        if reader_keys_free() && state.focus_mode.get_untracked() {
            state.focus_ask_ai();
        }
    });

    // 1-4: Direct FSRS ratings in Vocab Review OR Torto Focus Mode close-reading actions:
    // 1 = Highlight paragraph, 2 = Add Note, 3 = Sentence Split, 4 = Table Bar Chart.
    for (idx, (k, rating)) in [
        ("1", FsrsRating::Again),
        ("2", FsrsRating::Hard),
        ("3", FsrsRating::Good),
        ("4", FsrsRating::Easy),
    ]
    .into_iter()
    .enumerate()
    {
        on_key(k, move |_| {
            if let Some(sess) = state.review_session.get_untracked()
                && sess.revealed
                && !sess.finished
            {
                state.submit_fsrs_rating(rating);
                return;
            }
            if reader_keys_free() && state.focus_mode.get_untracked() {
                match idx {
                    0 => state.focus_toggle_highlight(),
                    1 => state.focus_open_note(),
                    2 => state.focus_toggle_sentence_split(),
                    3 => state.focus_toggle_table_chart(),
                    _ => {}
                }
            }
        });
    }

    // P / S speak word, E speak sentence in Vocab Review
    for k in ["p", "s"] {
        on_key(k, move |_| {
            if let Some(sess) = state.review_session.get_untracked()
                && !sess.finished
                && let Some(lemma) = sess.queue.get(sess.cursor)
                && let Some(entry) = state
                    .vocab_entries
                    .get_untracked()
                    .into_iter()
                    .find(|e| &e.lemma == lemma)
            {
                speak_text(entry.word, state.accent_pref.get_untracked());
            }
        });
    }
    on_key("e", move |_| {
        if let Some(sess) = state.review_session.get_untracked()
            && !sess.finished
            && let Some(lemma) = sess.queue.get(sess.cursor)
            && let Some(entry) = state
                .vocab_entries
                .get_untracked()
                .into_iter()
                .find(|e| &e.lemma == lemma)
            && let Some(ctx) = entry.context_sentence
        {
            speak_text(ctx, state.accent_pref.get_untracked());
        }
    });
}
