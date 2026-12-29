//! Comprehensive Settings view 100% synchronized in real time with the Reader `aA` popover,
//! covering reading typography, theme/highlight/selection colors, ruby glosses, pronunciation,
//! OpenAI-compatible remote AI, and local desktop `llama.cpp` server lifecycle.

use nsh_core::prelude::*;
use readwise_core::ai::AiSettings;
use readwise_core::local_ai::{LOCAL_AI_SUPPORTED, LocalAiSettings};
use readwise_core::settings::{
    AppLanguage, EnglishLevel, PronunciationAccent, ReaderColumns, ReaderSpacing, ReaderTextWidth,
    ReaderTurnMode,
};

use crate::i18n::english_level_label;
use crate::icons;
use crate::palette::{DEFAULT_READER_FONT_SIZE, hex_to_hsla, is_m3_mobile};
use crate::state::{AppPage, AppState};
use crate::ui::components::{
    card_box, danger_btn, editorial_slider, font_picker_dropdown, ghost_btn, gloss_bg_row,
    gloss_color_row, gloss_live_preview, highlight_color_row, note_dash_thickness_control,
    pen_color_row, pill_chip,
    primary_btn, secondary_btn, segmented_option, segmented_strip, text_field, word_bg_row,
    word_color_row,
};

pub fn settings_page(state: AppState) -> View {
    // Local form buffers hydrated from persisted state (and updated whenever DB finishes loading).
    let init_ai = state.ai_settings.get_untracked();
    let ai_endpoint = signal(init_ai.endpoint);
    let ai_model = signal(init_ai.model);
    let ai_key = signal(init_ai.api_key);

    let init_local = state.local_ai_settings.get_untracked();
    let local_bin = signal(init_local.binary_path);
    let local_model = signal(init_local.model_path);
    let local_port = signal(init_local.port.to_string());
    let local_ctx = signal(init_local.context_size.to_string());
    let local_threads = signal(init_local.threads.to_string());
    let local_gpu = signal(init_local.gpu_layers.to_string());
    let local_auto = signal(init_local.auto_start);

    // Hydrate once when `state.ready` flips from false -> true.
    let hydrated = signal(false);
    effect(move || {
        if state.ready.get() && !hydrated.get_untracked() {
            hydrated.set(true);
            let ai = state.ai_settings.get_untracked();
            ai_endpoint.set(ai.endpoint);
            ai_model.set(ai.model);
            ai_key.set(ai.api_key);

            let loc = state.local_ai_settings.get_untracked();
            local_bin.set(loc.binary_path);
            local_model.set(loc.model_path);
            local_port.set(loc.port.to_string());
            local_ctx.set(loc.context_size.to_string());
            local_threads.set(loc.threads.to_string());
            local_gpu.set(loc.gpu_layers.to_string());
            local_auto.set(loc.auto_start);
        }
    });

    let build_local_settings = move || {
        let cur = state.local_ai_settings.get_untracked();
        LocalAiSettings {
            binary_path: local_bin.get_untracked().trim().to_string(),
            model_path: local_model.get_untracked().trim().to_string(),
            port: local_port.get_untracked().trim().parse().unwrap_or(cur.port),
            context_size: local_ctx
                .get_untracked()
                .trim()
                .parse()
                .unwrap_or(cur.context_size),
            threads: local_threads
                .get_untracked()
                .trim()
                .parse()
                .unwrap_or(cur.threads),
            gpu_layers: local_gpu
                .get_untracked()
                .trim()
                .parse()
                .unwrap_or(cur.gpu_layers),
            auto_start: local_auto.get_untracked(),
        }
    };

    let m3 = computed(is_m3_mobile);

    view()
        .flex_1()
        .h_full()
        .bg(move || state.palette().surface_bg(m3.get()))
        .child(
            scroll().flex_1().h_full().child(
                view()
                    .w_full()
                    .max_w(px(820.0))
                    .mx(auto())
                    .px(move || px(if m3.get() { 16.0 } else { 28.0 }))
                    .py(move || px(if m3.get() { 18.0 } else { 26.0 }))
                    .gap(move || px(if m3.get() { 16.0 } else { 20.0 }))
                    // Page header
                    .child(
                        view()
                            .gap(px(4.0))
                            .child(
                                text(move || state.t("settings").to_string())
                                    .text_size(px(24.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(move || state.palette().text),
                            )
                            .child(
                                text(move || state.t("reader_settings_saved").to_string())
                                    .text_size(px(12.5))
                                    .text_color(move || state.palette().text_muted),
                            ),
                    )
                // Section 1: Reading & Typography (fully synced with aA Theme + Text tabs)
                .child(reading_section_card(state))
                // Section 2: Word Glosses (fully synced with aA Glosses tab)
                .child(gloss_section_card(state))
                // Section 3: Pronunciation & Vocabulary
                .child(vocab_audio_section_card(state))
                // Section 4: Remote OpenAI-compatible AI
                .child(remote_ai_section_card(state, ai_endpoint, ai_model, ai_key))
                // Section 5: Local Desktop llama.cpp
                .when(LOCAL_AI_SUPPORTED, |v| {
                    v.child(local_ai_section_card(
                        state,
                        local_bin,
                        local_model,
                        local_port,
                        local_ctx,
                        local_threads,
                        local_gpu,
                        local_auto,
                        build_local_settings,
                    ))
                }),
        ),
    )
}

fn section_heading(state: AppState, key: &'static str) -> View {
    view().pb(px(2.0)).child(
        text(move || state.t(key).to_string())
            .text_size(px(15.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(move || state.palette().text),
    )
}

fn row_label(state: AppState, key: &'static str) -> Text {
    text(move || state.t(key).to_string())
        .text_size(px(13.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(move || state.palette().text_muted)
}

fn divider(state: AppState) -> View {
    view()
        .w_full()
        .h(px(1.0))
        .bg(move || state.palette().border_subtle)
}

/// Responsive control width: preserves exact desktop width, fits comfortably inside mobile M3 cards.
fn ctrl_w(desktop_px: f32) -> impl Fn() -> Points + Copy + 'static {
    move || {
        if is_m3_mobile() {
            px((window().width.0 - 68.0).clamp(220.0, 380.0))
        } else {
            px(desktop_px)
        }
    }
}

fn reading_section_card(state: AppState) -> View {
    card_box(state)
        .p(move || px(if is_m3_mobile() { 16.0 } else { 20.0 }))
        .gap(px(15.0))
        .child(section_heading(state, "reading_section"))
        // Interface Language
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(row_label(state, "language"))
                .child(
                    segmented_strip(state)
                        .w(ctrl_w(200.0))
                        .child(segmented_option(
                            state,
                            move || state.t("chinese").to_string(),
                            move || state.settings.get().language == AppLanguage::Chinese,
                            move || {
                                state.update_settings(|s| s.language = AppLanguage::Chinese);
                            },
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("english").to_string(),
                            move || state.settings.get().language == AppLanguage::English,
                            move || {
                                state.update_settings(|s| s.language = AppLanguage::English);
                            },
                        )),
                ),
        )
        .child(divider(state))
        // English Level (CEFR A1..C2 + C3 Custom)
        .child(
            view()
                .gap(px(8.0))
                .child(row_label(state, "english_level"))
                .child(
                    view().flex_row().flex_wrap().gap(px(7.0)).children(
                        EnglishLevel::ALL.into_iter().map(move |lvl| {
                            pill_chip(
                                state,
                                move || english_level_label(state.lang(), lvl).to_string(),
                                move || state.settings.get().english_level == lvl,
                                move || {
                                    state.update_settings(|s| s.english_level = lvl);
                                },
                            )
                        }),
                    ),
                ),
        )
        .child(divider(state))
        // Appearance (Light / Dark) + Active Theme Link + Selection/Highlight Colors
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(row_label(state, "appearance_theme"))
                .child(
                    segmented_strip(state)
                        .w(ctrl_w(200.0))
                        .child(segmented_option(
                            state,
                            move || state.t("light").to_string(),
                            move || !state.active_theme.get().dark,
                            move || {
                                if state.active_theme.get_untracked().dark {
                                    state.toggle_light_dark();
                                }
                            },
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("dark").to_string(),
                            move || state.active_theme.get().dark,
                            move || {
                                if !state.active_theme.get_untracked().dark {
                                    state.toggle_light_dark();
                                }
                            },
                        )),
                ),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(10.0))
                        .child(row_label(state, "theme_and_colors"))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .px(px(10.0))
                                .py(px(4.0))
                                .rounded(px(999.0))
                                .bg(move || state.palette().field)
                                .border_1()
                                .border_color(move || state.palette().border_subtle)
                                .child(
                                    view()
                                        .w(px(12.0))
                                        .h(px(12.0))
                                        .rounded(px(6.0))
                                        .bg(move || {
                                            hex_to_hsla(&state.active_theme.get().surface)
                                        })
                                        .border_1()
                                        .border_color(move || state.palette().border),
                                )
                                .child(
                                    view()
                                        .w(px(12.0))
                                        .h(px(12.0))
                                        .rounded(px(6.0))
                                        .bg(move || {
                                            hex_to_hsla(&state.active_theme.get().accent)
                                        }),
                                )
                                .child(
                                    text(move || state.active_theme.get().name.clone())
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(move || state.palette().text),
                                ),
                        ),
                )
                .child(secondary_btn(
                    state,
                    move || state.t("open_theme_studio").to_string(),
                    move || state.navigate(AppPage::Themes),
                )),
        )
        // Selection & Highlight colors (synced 1:1 with aA -> Theme)
        .child(pen_color_row(state))
        .child(highlight_color_row(state))
        .child(divider(state))
        // Page Turn Mode
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(row_label(state, "page_turn_mode"))
                .child(
                    segmented_strip(state)
                        .w(ctrl_w(300.0))
                        .child(segmented_option(
                            state,
                            move || state.t("turn_curl").to_string(),
                            move || state.settings.get().turn_mode == ReaderTurnMode::Curl,
                            move || state.update_settings(|s| s.turn_mode = ReaderTurnMode::Curl),
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("turn_slide").to_string(),
                            move || state.settings.get().turn_mode == ReaderTurnMode::Slide,
                            move || state.update_settings(|s| s.turn_mode = ReaderTurnMode::Slide),
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("turn_scroll").to_string(),
                            move || state.settings.get().turn_mode == ReaderTurnMode::Scroll,
                            move || state.update_settings(|s| s.turn_mode = ReaderTurnMode::Scroll),
                        )),
                ),
        )
        // Columns (visible only in paged mode; synced 1:1 with aA -> Text)
        .child(when(
            move || state.settings.get().turn_mode.is_paged(),
            move || {
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .child(row_label(state, "reader_columns"))
                    .child(
                        segmented_strip(state)
                            .w(ctrl_w(260.0))
                            .child(segmented_option(
                                state,
                                move || state.t("reader_columns_one").to_string(),
                                move || state.settings.get().columns == ReaderColumns::One,
                                move || {
                                    state.update_settings(|s| s.columns = ReaderColumns::One);
                                },
                            ))
                            .child(segmented_option(
                                state,
                                move || state.t("reader_columns_two").to_string(),
                                move || state.settings.get().columns == ReaderColumns::Two,
                                move || {
                                    state.update_settings(|s| s.columns = ReaderColumns::Two);
                                },
                            ))
                            .child(segmented_option(
                                state,
                                move || state.t("reader_columns_auto").to_string(),
                                move || state.settings.get().columns == ReaderColumns::Auto,
                                move || {
                                    state.update_settings(|s| s.columns = ReaderColumns::Auto);
                                },
                            )),
                    )
            },
        ))
        .child(divider(state))
        // Body Font floating dropdown (all 14 fonts; synced 1:1 with aA -> Text)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(row_label(state, "body_font"))
                .child(view().w(ctrl_w(260.0)).child(font_picker_dropdown(state))),
        )
        // Font Size slider + steppers (8..=20; synced 1:1 with aA -> Text)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(row_label(state, "font_size"))
                .child(
                    view()
                        .w(ctrl_w(300.0))
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            view()
                                .w(px(28.0))
                                .h(px(28.0))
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
                                        let cur = s.font_size.unwrap_or(DEFAULT_READER_FONT_SIZE);
                                        s.font_size = Some((cur - 1.0).clamp(8.0, 20.0));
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
                                .w(px(28.0))
                                .h(px(28.0))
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
                                        let cur = s.font_size.unwrap_or(DEFAULT_READER_FONT_SIZE);
                                        s.font_size = Some((cur + 1.0).clamp(8.0, 20.0));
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
                                let sz = state
                                    .settings
                                    .get()
                                    .font_size
                                    .unwrap_or(DEFAULT_READER_FONT_SIZE);
                                format!("{sz:.0} pt")
                            })
                            .w(px(42.0))
                            .text_right()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(move || state.palette().text),
                        ),
                ),
        )
        // Line Spacing (synced with both aA Snug/Even/Airy and Settings Default/Comfortable/Relaxed)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(row_label(state, "line_spacing"))
                .child(
                    segmented_strip(state)
                        .w(ctrl_w(320.0))
                        .child(segmented_option(
                            state,
                            move || state.t("reader_spacing_snug").to_string(),
                            move || state.settings.get().spacing.plain_line_spacing() <= 1.42,
                            move || {
                                state.update_settings(|s| s.spacing = ReaderSpacing::Custom(1.3));
                            },
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("default").to_string(),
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
                            move || state.t("comfortable").to_string(),
                            move || {
                                let sp = state.settings.get().spacing.plain_line_spacing();
                                (1.72..2.02).contains(&sp)
                            },
                            move || {
                                state.update_settings(|s| s.spacing = ReaderSpacing::Comfortable);
                            },
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("relaxed").to_string(),
                            move || state.settings.get().spacing.plain_line_spacing() >= 2.02,
                            move || {
                                state.update_settings(|s| s.spacing = ReaderSpacing::Relaxed);
                            },
                        )),
                ),
        )
        // Text Width (synced 1:1 with aA -> Text)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(row_label(state, "reader_text_width"))
                .child(
                    segmented_strip(state)
                        .w(ctrl_w(260.0))
                        .child(segmented_option(
                            state,
                            move || state.t("reader_width_narrow").to_string(),
                            move || state.settings.get().text_width == ReaderTextWidth::Narrow,
                            move || {
                                state.update_settings(|s| s.text_width = ReaderTextWidth::Narrow);
                            },
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("reader_text_even").to_string(),
                            move || state.settings.get().text_width == ReaderTextWidth::Even,
                            move || {
                                state.update_settings(|s| s.text_width = ReaderTextWidth::Even);
                            },
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("reader_width_wide").to_string(),
                            move || state.settings.get().text_width == ReaderTextWidth::Wide,
                            move || {
                                state.update_settings(|s| s.text_width = ReaderTextWidth::Wide);
                            },
                        )),
                ),
        )
        // Text Alignment (synced 1:1 with aA -> Text)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(row_label(state, "reader_text_align"))
                .child(
                    segmented_strip(state)
                        .w(ctrl_w(240.0))
                        .child(segmented_option(
                            state,
                            move || state.t("reader_align_left").to_string(),
                            move || !state.settings.get().justify_text,
                            move || state.update_settings(|s| s.justify_text = false),
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("reader_align_justified").to_string(),
                            move || state.settings.get().justify_text,
                            move || state.update_settings(|s| s.justify_text = true),
                        )),
                ),
        )
        // Paragraphs (synced 1:1 with aA -> Text)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(row_label(state, "reader_text_paragraphs"))
                .child(
                    segmented_strip(state)
                        .w(ctrl_w(240.0))
                        .child(segmented_option(
                            state,
                            move || state.t("reader_paragraph_spaced").to_string(),
                            move || !state.settings.get().indent_paragraphs,
                            move || state.update_settings(|s| s.indent_paragraphs = false),
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("reader_paragraph_indented").to_string(),
                            move || state.settings.get().indent_paragraphs,
                            move || state.update_settings(|s| s.indent_paragraphs = true),
                        )),
                ),
        )
        // Bold text toggle (synced 1:1 with aA -> Text)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(row_label(state, "bold_text"))
                .child(
                    segmented_strip(state)
                        .w(ctrl_w(200.0))
                        .child(segmented_option(
                            state,
                            move || state.t("disabled_off").to_string(),
                            move || !state.settings.get().bold_text,
                            move || state.update_settings(|s| s.bold_text = false),
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("enabled_on").to_string(),
                            move || state.settings.get().bold_text,
                            move || state.update_settings(|s| s.bold_text = true),
                        )),
                ),
        )
        // Publishing Typography Polish (English Hyphenation + CJK Squeeze & Spacing; synced 1:1 with aA -> Text)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(row_label(state, "typography_polish_label"))
                .child(
                    segmented_strip(state)
                        .w(ctrl_w(200.0))
                        .child(segmented_option(
                            state,
                            move || state.t("disabled_off").to_string(),
                            move || !state.typography_polish.get(),
                            move || state.set_typography_polish(false),
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("enabled_on").to_string(),
                            move || state.typography_polish.get(),
                            move || state.set_typography_polish(true),
                        )),
                ),
        )
        // Note Dash Thickness (1.5..=8.0 px; synced 1:1 with aA -> Text)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(row_label(state, "note_dash_thickness_long"))
                .child(
                    view()
                        .w(ctrl_w(300.0))
                        .child(note_dash_thickness_control(state, false)),
                ),
        )
        .child(
            view().flex_row().justify_end().child(ghost_btn(
                state,
                move || format!("↺  {}", state.t("reader_text_reset")),
                move || state.update_settings(|s| s.reset_text()),
            )),
        )
}

fn gloss_section_card(state: AppState) -> View {
    card_box(state)
        .p(move || px(if is_m3_mobile() { 16.0 } else { 20.0 }))
        .gap(px(14.0))
        .child(section_heading(state, "gloss_section"))
        // Live baseline-aligned Ruby Preview (identical to aA -> Glosses)
        .child(gloss_live_preview(state))
        // Enable toggle
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(row_label(state, "gloss_enabled"))
                .child(
                    segmented_strip(state)
                        .w(ctrl_w(200.0))
                        .child(segmented_option(
                            state,
                            move || state.t("enabled_on").to_string(),
                            move || state.settings.get().gloss_enabled,
                            move || state.update_settings(|s| s.gloss_enabled = true),
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("disabled_off").to_string(),
                            move || !state.settings.get().gloss_enabled,
                            move || state.update_settings(|s| s.gloss_enabled = false),
                        )),
                ),
        )
        // Detailed gloss controls (1:1 synced with aA -> Glosses)
        .child(when(
            move || state.settings.get().gloss_enabled,
            move || {
                view()
                    .gap(px(14.0))
                    .child(divider(state))
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0))
                            .child(row_label(state, "gloss_size"))
                            .child(
                                view()
                                    .w(ctrl_w(280.0))
                                    .flex_row()
                                    .items_center()
                                    .gap(px(10.0))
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
                                            format!("{:.1} pt", state.settings.get().gloss_font_size)
                                        })
                                        .w(px(46.0))
                                        .text_right()
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(move || state.palette().text),
                                    ),
                            ),
                    )
                    .child(gloss_color_row(state))
                    .child(gloss_bg_row(state))
                    .child(word_color_row(state))
                    .child(word_bg_row(state))
                    .child(
                        view().flex_row().justify_end().child(ghost_btn(
                            state,
                            move || format!("↺  {}", state.t("reader_annotations_reset")),
                            move || state.update_settings(|s| s.reset_annotations()),
                        )),
                    )
            },
        ))
}

fn vocab_audio_section_card(state: AppState) -> View {
    card_box(state)
        .p(move || px(if is_m3_mobile() { 16.0 } else { 20.0 }))
        .gap(px(14.0))
        .child(section_heading(state, "settings_vocab_section"))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(row_label(state, "pronunciation_accent"))
                .child(
                    segmented_strip(state)
                        .w(ctrl_w(220.0))
                        .child(segmented_option(
                            state,
                            move || state.t("accent_us").to_string(),
                            move || state.accent_pref.get() == PronunciationAccent::Us,
                            move || state.set_pronunciation_accent(PronunciationAccent::Us),
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("accent_uk").to_string(),
                            move || state.accent_pref.get() == PronunciationAccent::Uk,
                            move || state.set_pronunciation_accent(PronunciationAccent::Uk),
                        )),
                ),
        )
        .child(divider(state))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(row_label(state, "vocab_auto_speak"))
                .child(
                    segmented_strip(state)
                        .w(ctrl_w(200.0))
                        .child(segmented_option(
                            state,
                            move || state.t("enabled_on").to_string(),
                            move || state.vocab_auto_speak.get(),
                            move || state.set_vocab_auto_speak(true),
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("disabled_off").to_string(),
                            move || !state.vocab_auto_speak.get(),
                            move || state.set_vocab_auto_speak(false),
                        )),
                ),
        )
}

fn remote_ai_section_card(
    state: AppState,
    ai_endpoint: Signal<String>,
    ai_model: Signal<String>,
    ai_key: Signal<String>,
) -> View {
    card_box(state)
        .p(px(20.0))
        .gap(px(12.0))
        .child(section_heading(state, "ai_settings"))
        .child(
            view()
                .gap(px(6.0))
                .child(
                    text("Endpoint URL")
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || state.palette().text_muted),
                )
                .child(
                    text_field(
                        state,
                        move || ai_endpoint.get(),
                        move || state.t("api_endpoint_placeholder").to_string(),
                        move |v| ai_endpoint.set(v.to_string()),
                    )
                    .w_full(),
                ),
        )
        .child(
            view()
                .flex_row()
                .gap(px(12.0))
                .child(
                    view()
                        .flex_1()
                        .gap(px(6.0))
                        .child(
                            text("Model")
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || state.palette().text_muted),
                        )
                        .child(
                            text_field(
                                state,
                                move || ai_model.get(),
                                move || state.t("model_placeholder").to_string(),
                                move |v| ai_model.set(v.to_string()),
                            )
                            .w_full(),
                        ),
                )
                .child(
                    view()
                        .flex_1()
                        .gap(px(6.0))
                        .child(
                            text("API Key")
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || state.palette().text_muted),
                        )
                        .child(
                            text_field(
                                state,
                                move || ai_key.get(),
                                move || state.t("api_key_placeholder").to_string(),
                                move |v| ai_key.set(v.to_string()),
                            )
                            .masked(true)
                            .w_full(),
                        ),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .pt(px(4.0))
                .child(primary_btn(
                    state,
                    move || state.t("save_ai_settings").to_string(),
                    move || {
                        state.save_ai_settings(AiSettings {
                            endpoint: ai_endpoint.get_untracked().trim().to_string(),
                            model: ai_model.get_untracked().trim().to_string(),
                            api_key: ai_key.get_untracked().trim().to_string(),
                        });
                    },
                ))
                .child(secondary_btn(
                    state,
                    move || state.t("reload_sample").to_string(),
                    move || state.open_sample_chapter(),
                )),
        )
}

#[allow(clippy::too_many_arguments)]
fn local_ai_section_card(
    state: AppState,
    local_bin: Signal<String>,
    local_model: Signal<String>,
    local_port: Signal<String>,
    local_ctx: Signal<String>,
    local_threads: Signal<String>,
    local_gpu: Signal<String>,
    local_auto: Signal<bool>,
    build_local_settings: impl Fn() -> LocalAiSettings + Copy + 'static,
) -> View {
    card_box(state)
        .p(px(20.0))
        .gap(px(12.0))
        .child(
            view()
                .gap(px(4.0))
                .child(section_heading(state, "local_ai"))
                .child(
                    text(move || state.t("local_ai_hint").to_string())
                        .text_size(px(12.5))
                        .text_color(move || state.palette().text_muted),
                ),
        )
        // Binary path + Browse
        .child(
            view()
                .gap(px(6.0))
                .child(
                    text("llama-server")
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || state.palette().text_muted),
                )
                .child(
                    view()
                        .flex_row()
                        .gap(px(8.0))
                        .child(
                            text_field(
                                state,
                                move || local_bin.get(),
                                move || state.t("local_binary_placeholder").to_string(),
                                move |v| local_bin.set(v.to_string()),
                            )
                            .flex_1(),
                        )
                        .child(secondary_btn(
                            state,
                            move || state.t("browse").to_string(),
                            move || {
                                state.spawn_task(async move {
                                    let dlg = nsh_core::file_dialog::OpenDialog::files()
                                        .multiple(false);
                                    if let Ok(Some(paths)) = pick_paths(dlg).await
                                        && let Some(first) = paths.into_iter().next()
                                    {
                                        local_bin.set(first.display().to_string());
                                    }
                                });
                            },
                        )),
                ),
        )
        // Model .gguf path + Browse
        .child(
            view()
                .gap(px(6.0))
                .child(
                    text("GGUF Model")
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || state.palette().text_muted),
                )
                .child(
                    view()
                        .flex_row()
                        .gap(px(8.0))
                        .child(
                            text_field(
                                state,
                                move || local_model.get(),
                                move || state.t("local_model_placeholder").to_string(),
                                move |v| local_model.set(v.to_string()),
                            )
                            .flex_1(),
                        )
                        .child(secondary_btn(
                            state,
                            move || state.t("browse").to_string(),
                            move || {
                                state.spawn_task(async move {
                                    let dlg = nsh_core::file_dialog::OpenDialog::files()
                                        .multiple(false)
                                        .filter(nsh_core::file_dialog::FileFilter::new(
                                            "GGUF Model",
                                            ["gguf"],
                                        ));
                                    if let Ok(Some(paths)) = pick_paths(dlg).await
                                        && let Some(first) = paths.into_iter().next()
                                    {
                                        local_model.set(first.display().to_string());
                                    }
                                });
                            },
                        )),
                ),
        )
        // Numeric tuning fields
        .child(
            view()
                .flex_row()
                .gap(px(10.0))
                .child(numeric_field(state, "port", local_port))
                .child(numeric_field(state, "context", local_ctx))
                .child(numeric_field(state, "threads_auto", local_threads))
                .child(numeric_field(state, "gpu_layers", local_gpu)),
        )
        // Auto-start toggle
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .pt(px(2.0))
                .child(row_label(state, "local_auto_start"))
                .child(
                    segmented_strip(state)
                        .w(px(200.0))
                        .child(segmented_option(
                            state,
                            move || state.t("enabled_on").to_string(),
                            move || local_auto.get(),
                            move || local_auto.set(true),
                        ))
                        .child(segmented_option(
                            state,
                            move || state.t("disabled_off").to_string(),
                            move || !local_auto.get(),
                            move || local_auto.set(false),
                        )),
                ),
        )
        // Action buttons
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(10.0))
                .pt(px(4.0))
                .child(primary_btn(
                    state,
                    move || {
                        if state.local_ai_busy.get() {
                            if state.is_english() {
                                "Starting…".to_string()
                            } else {
                                "启动中…".to_string()
                            }
                        } else {
                            state.t("start_local_ai").to_string()
                        }
                    },
                    move || {
                        state.start_local_ai(build_local_settings());
                    },
                ))
                .child(secondary_btn(
                    state,
                    move || state.t("save_local_ai").to_string(),
                    move || {
                        state.save_local_ai_settings(build_local_settings());
                    },
                ))
                .child(when(
                    move || state.local_ai_session.get().is_some(),
                    move || {
                        danger_btn(
                            state,
                            move || state.t("stop_local_ai").to_string(),
                            move || state.stop_local_ai(),
                        )
                    },
                )),
        )
        // Live status bar
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .px(px(12.0))
                .py(px(9.0))
                .rounded(px(9.0))
                .bg(move || state.palette().field)
                .border_1()
                .border_color(move || state.palette().border_subtle)
                .child(icons::icon(icons::SPARKLES, 14.0, move || {
                    let p = state.palette();
                    if state.local_ai_session.get().is_some() {
                        AdaptiveColor::from(p.jade)
                    } else {
                        AdaptiveColor::from(p.text_subtle)
                    }
                }))
                .child(
                    text(move || {
                        let status = state.local_ai_status.get();
                        if !status.is_empty() {
                            status
                        } else if let Some(sess) = state.local_ai_session.get() {
                            format!("http://127.0.0.1:{} · PID {}", sess.port, sess.pid)
                        } else {
                            state.t("local_not_running").to_string()
                        }
                    })
                    .flex_1()
                    .text_size(px(12.5))
                    .text_color(move || state.palette().text_muted),
                ),
        )
}

fn numeric_field(state: AppState, label_key: &'static str, sig: Signal<String>) -> View {
    view()
        .flex_1()
        .gap(px(5.0))
        .child(
            text(move || state.t(label_key).to_string())
                .text_size(px(11.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || state.palette().text_muted),
        )
        .child(
            text_field(
                state,
                move || sig.get(),
                "",
                move |v| sig.set(v.to_string()),
            )
            .w_full(),
        )
}
