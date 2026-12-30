//! Shared editorial UI primitives styled reactively from `AppState::palette()`.

use nsh_base::{SliderValue, slider};
use nsh_core::LineHeight;
use nsh_core::element::input;
use nsh_core::prelude::*;
use readwise_core::settings::{PronunciationAccent, ReaderFont};

use crate::icons::{self, icon};
use crate::palette::{
    DEFAULT_READER_FONT_SIZE, hex_to_hsla, hex_to_hsla_alpha, is_m3_mobile,
    monogram_cover_palette, reader_font_family,
};
use crate::services::tts::speak_text;
use crate::state::AppState;

/// Copy text to the native OS clipboard, properly awaiting the NSH Answer.
pub fn copy_to_clipboard(text: impl Into<String>) {
    let text = text.into();
    Owner::detached().run(move || {
        spawn(async move {
            let _ = set_clipboard_text(text).await;
        });
    });
}

/// Subtle circular copy-word icon button positioned immediately beside a word headword.
pub fn inline_word_copy_btn(state: AppState, word: String, test_id: Option<&str>) -> View {
    let mut btn = view()
        .w(px(28.0))
        .h(px(28.0))
        .flex_shrink(0.0)
        .rounded(px(999.0))
        .items_center()
        .justify_center()
        .hover(move |s| s.bg(state.palette().accent_soft))
        .active(|s| s.opacity(0.72))
        .cursor(Cursor::Pointer)
        .on_press(move || {
            copy_to_clipboard(word.clone());
            state.show_toast(state.t("copied"), false);
        })
        .child(icon(icons::COPY, 14.5, move || {
            AdaptiveColor::from(state.palette().text_subtle)
        }));
    if let Some(tid) = test_id {
        btn = btn.test_id(tid);
    }
    btn
}

/// Option A Dictionary Pronunciation Row: optional IPA phonetic + independent one-tap
/// US (`🔊 美` / `🔊 US`) and UK (`🔊 英` / `🔊 UK`) speaker capsules.
/// Eliminates duplicate speaker buttons while making both accents immediately playable.
pub fn dual_accent_pronunciation_row(
    state: AppState,
    word: String,
    phonetic: String,
    centered: bool,
    test_id_prefix: Option<&str>,
) -> View {
    let m3 = is_m3_mobile();
    let accent_pill = |accent: PronunciationAccent, suffix: &str| {
        let w = word.clone();
        let is_active = move || state.accent_pref.get() == accent;
        let label = move || match (accent, state.is_english()) {
            (PronunciationAccent::Us, true) => "US",
            (PronunciationAccent::Us, false) => "美",
            (PronunciationAccent::Uk, true) => "UK",
            (PronunciationAccent::Uk, false) => "英",
        };
        let mut pill = view()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(4.0))
            .h(px(26.0))
            .pl(px(8.0))
            .pr(px(10.0))
            .rounded(px(999.0))
            .bg(move || {
                let p = state.palette();
                if is_active() {
                    if m3 { p.m3.primary_container } else { p.accent_soft }
                } else if m3 {
                    p.m3.surface_container_high
                } else {
                    p.field
                }
            })
            .border_1()
            .border_color(move || {
                let p = state.palette();
                if is_active() {
                    if m3 { p.m3.primary.opacity(0.35) } else { p.accent.opacity(0.35) }
                } else if m3 {
                    p.m3.outline_variant
                } else {
                    p.border
                }
            })
            .hover(|s| s.opacity(0.86))
            .active(|s| s.opacity(0.72))
            .cursor(Cursor::Pointer)
            .on_press(move || {
                state.set_pronunciation_accent(accent);
                speak_text(w.clone(), accent);
            })
            .child(icon(icons::VOLUME, 13.0, move || {
                let p = state.palette();
                AdaptiveColor::from(if is_active() {
                    if m3 { p.m3.on_primary_container } else { p.accent }
                } else if m3 {
                    p.m3.on_surface_variant
                } else {
                    p.text_muted
                })
            }))
            .child(
                text(label)
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || {
                        let p = state.palette();
                        if is_active() {
                            if m3 { p.m3.on_primary_container } else { p.accent }
                        } else if m3 {
                            p.m3.on_surface_variant
                        } else {
                            p.text_muted
                        }
                    }),
            );
        if let Some(prefix) = test_id_prefix {
            pill = pill.test_id(&format!("{prefix}-{suffix}"));
        }
        pill
    };

    let ipa_word = word.clone();
    let mut row = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .when(centered, |v| v.justify_center())
        .gap(px(8.0));

    if !phonetic.is_empty() {
        let mut ipa_text = text(phonetic)
            .text_size(px(13.5))
            .text_color(move || {
                let p = state.palette();
                if m3 { p.m3.on_surface_variant } else { p.text_muted }
            });
        if let Some(prefix) = test_id_prefix {
            ipa_text = ipa_text.test_id(&format!("{prefix}-phonetic"));
        }
        row = row.child(
            view()
                .cursor(Cursor::Pointer)
                .hover(|s| s.opacity(0.78))
                .on_press(move || {
                    speak_text(ipa_word.clone(), state.accent_pref.get_untracked());
                })
                .child(ipa_text),
        );
    }

    row.child(accent_pill(PronunciationAccent::Us, "speak-us"))
        .child(accent_pill(PronunciationAccent::Uk, "speak-uk"))
}

/// Open an external URL in the system browser, properly awaiting the NSH Answer.
pub fn open_external_url(url: impl Into<String>) {
    let url = url.into();
    Owner::detached().run(move || {
        spawn(async move {
            let _ = open_url(url).await;
        });
    });
}

/// Primary filled accent CTA button (full-pill M3 Filled Button on Android/mobile).
pub fn primary_btn(
    state: AppState,
    label: impl IntoReactive<SharedString>,
    on_click: impl Fn() + 'static,
) -> View {
    view()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .px(move || px(if is_m3_mobile() { 18.0 } else { 14.0 }))
        .py(move || px(if is_m3_mobile() { 10.5 } else { 8.0 }))
        .rounded(move || px(if is_m3_mobile() { 999.0 } else { 9.0 }))
        .bg(move || {
            let p = state.palette();
            if is_m3_mobile() { p.m3.primary } else { p.accent }
        })
        .hover(|s| s.opacity(0.92))
        .active(|s| s.opacity(0.82))
        .cursor(Cursor::Pointer)
        .on_press(on_click)
        .child(
            text(label)
                .text_size(px(13.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    let p = state.palette();
                    if is_m3_mobile() {
                        p.m3.on_primary
                    } else {
                        p.accent_fg
                    }
                }),
        )
}

/// Secondary outlined button (M3 Outlined Pill Button on Android/mobile).
pub fn secondary_btn(
    state: AppState,
    label: impl IntoReactive<SharedString>,
    on_click: impl Fn() + 'static,
) -> View {
    view()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .px(move || px(if is_m3_mobile() { 16.0 } else { 13.0 }))
        .py(move || px(if is_m3_mobile() { 10.0 } else { 7.5 }))
        .rounded(move || px(if is_m3_mobile() { 999.0 } else { 9.0 }))
        .bg(move || {
            let p = state.palette();
            if is_m3_mobile() {
                transparent_black()
            } else {
                p.card
            }
        })
        .border_1()
        .border_color(move || {
            let p = state.palette();
            if is_m3_mobile() { p.m3.outline } else { p.border }
        })
        .hover(|s| s.opacity(0.88))
        .active(|s| s.opacity(0.76))
        .cursor(Cursor::Pointer)
        .on_press(on_click)
        .child(
            text(label)
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    let p = state.palette();
                    if is_m3_mobile() { p.m3.primary } else { p.text }
                }),
        )
}

/// Subtle ghost / flat button.
pub fn ghost_btn(
    state: AppState,
    label: impl IntoReactive<SharedString>,
    on_click: impl Fn() + 'static,
) -> View {
    view()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(5.0))
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .hover(|s| s.opacity(0.82))
        .active(|s| s.opacity(0.68))
        .cursor(Cursor::Pointer)
        .on_press(on_click)
        .child(
            text(label)
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || state.palette().text_muted),
        )
}

/// Danger / destructive action button (full-pill on Android/mobile M3).
pub fn danger_btn(
    state: AppState,
    label: impl IntoReactive<SharedString>,
    on_click: impl Fn() + 'static,
) -> View {
    view()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .px(move || px(if is_m3_mobile() { 18.0 } else { 14.0 }))
        .py(move || px(if is_m3_mobile() { 10.5 } else { 8.0 }))
        .rounded(move || px(if is_m3_mobile() { 999.0 } else { 9.0 }))
        .bg(move || state.palette().danger)
        .hover(|s| s.opacity(0.9))
        .active(|s| s.opacity(0.78))
        .cursor(Cursor::Pointer)
        .on_press(on_click)
        .child(
            text(label)
                .text_size(px(13.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(0xFFFFFF)),
        )
}

/// Square icon button with subtle hover surface.
pub fn icon_btn(
    state: AppState,
    svg_markup: &'static str,
    icon_size: f32,
    active: impl IntoReactive<bool>,
    on_click: impl Fn() + 'static,
) -> View {
    let active = active.into_reactive();
    let active_for_bg = active.clone();
    let active_for_fg = active;
    view()
        .w(px(32.0))
        .h(px(32.0))
        .rounded(px(8.0))
        .items_center()
        .justify_center()
        .bg(move || {
            let p = state.palette();
            if active_for_bg.get() {
                p.accent_soft
            } else {
                transparent_black()
            }
        })
        .hover(|s| s.opacity(0.8))
        .active(|s| s.opacity(0.62))
        .cursor(Cursor::Pointer)
        .on_press(on_click)
        .child(icon(svg_markup, icon_size, move || {
            let p = state.palette();
            if active_for_fg.get() {
                AdaptiveColor::from(p.accent)
            } else {
                AdaptiveColor::from(p.text_muted)
            }
        }))
}

/// Pill filter / segmented option chip (adapts to M3 tonal container pill on Android/mobile).
pub fn pill_chip(
    state: AppState,
    label: impl IntoReactive<SharedString>,
    selected: impl IntoReactive<bool>,
    on_click: impl Fn() + 'static,
) -> View {
    let selected = selected.into_reactive();
    let sel_bg = selected.clone();
    let sel_bd = selected.clone();
    let sel_fg = selected;
    view()
        .px(move || px(if is_m3_mobile() { 14.0 } else { 12.0 }))
        .py(move || px(if is_m3_mobile() { 7.0 } else { 6.0 }))
        .rounded(px(999.0))
        .border_1()
        .bg(move || {
            let p = state.palette();
            if is_m3_mobile() {
                if sel_bg.get() {
                    p.m3.primary_container
                } else {
                    transparent_black()
                }
            } else if sel_bg.get() {
                p.accent
            } else {
                p.card
            }
        })
        .border_color(move || {
            let p = state.palette();
            if is_m3_mobile() {
                if sel_bd.get() {
                    transparent_black()
                } else {
                    p.m3.outline_variant
                }
            } else if sel_bd.get() {
                p.accent
            } else {
                p.border_subtle
            }
        })
        .hover(|s| s.opacity(0.9))
        .active(|s| s.opacity(0.78))
        .cursor(Cursor::Pointer)
        .on_press(on_click)
        .child(
            text(label)
                .text_size(px(12.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    let p = state.palette();
                    if is_m3_mobile() {
                        if sel_fg.get() {
                            p.m3.on_primary_container
                        } else {
                            p.m3.on_surface_variant
                        }
                    } else if sel_fg.get() {
                        p.accent_fg
                    } else {
                        p.text_muted
                    }
                }),
        )
}

/// Authentic Material Design 3 Filter Chip with leading `✓` check icon when selected
/// (matching Option A Warm Editorial M3: `#FFDBD0` active pill, outlined unselected pill).
pub fn m3_filter_chip(
    state: AppState,
    label: impl IntoReactive<SharedString>,
    selected: impl IntoReactive<bool>,
    on_click: impl Fn() + 'static,
) -> View {
    let selected = selected.into_reactive();
    let sel_bg = selected.clone();
    let sel_bd = selected.clone();
    let sel_icon = selected.clone();
    let sel_fg = selected;
    view()
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .h(px(34.0))
        .px(px(13.0))
        .rounded(px(999.0))
        .border_1()
        .bg(move || {
            if sel_bg.get() {
                state.palette().m3.primary_container
            } else {
                transparent_black()
            }
        })
        .border_color(move || {
            if sel_bd.get() {
                transparent_black()
            } else {
                state.palette().m3.outline_variant
            }
        })
        .hover(|s| s.opacity(0.92))
        .active(|s| s.opacity(0.78))
        .cursor(Cursor::Pointer)
        .on_press(on_click)
        .child(when(
            move || sel_icon.get(),
            move || {
                icon(icons::CHECK, 13.0, move || {
                    AdaptiveColor::from(state.palette().m3.on_primary_container)
                })
            },
        ))
        .child(
            text(label)
                .text_size(px(12.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    let p = state.palette();
                    if sel_fg.get() {
                        p.m3.on_primary_container
                    } else {
                        p.m3.on_surface_variant
                    }
                })
                .number_of_lines(1),
        )
}

/// Material Design 3 Docked Pill Search Bar (`48dp` tall, tonal surface container, optional trailing widget).
pub fn m3_search_bar(
    state: AppState,
    value: impl IntoReactive<String>,
    placeholder: impl IntoReactive<String>,
    on_change: impl Fn(&str) + 'static,
    trailing: Option<AnyElement>,
) -> View {
    view()
        .flex_row()
        .items_center()
        .h(px(48.0))
        .w_full()
        .pl(px(16.0))
        .pr(px(8.0))
        .gap(px(10.0))
        .rounded(px(999.0))
        .bg(move || state.palette().m3.surface_container)
        .child(icon(icons::SEARCH, 18.0, move || {
            AdaptiveColor::from(state.palette().m3.on_surface_variant)
        }))
        .child(
            input()
                .flex_1()
                .min_w(px(0.0))
                .value(value)
                .placeholder(placeholder)
                .placeholder_color(move || state.palette().m3.on_surface_variant.opacity(0.72))
                .text_size(px(14.5))
                .text_color(move || state.palette().m3.on_surface)
                .on_change(on_change),
        )
        .when_some(trailing, |v, el| v.child(el))
}

/// Material Design 3 Modal Bottom Sheet (`28dp` top radius, centered `36×4dp` drag handle,
/// tonal `surface_container` background, safe-area bottom inset, backdrop tap-to-dismiss).
pub fn m3_bottom_sheet(
    state: AppState,
    max_height_ratio: f32,
    on_close: impl Fn() + 'static,
    body: impl IntoElement,
) -> Overlay {
    let ratio = max_height_ratio.clamp(0.32, 0.92);
    overlay()
        .inset_0()
        .child(
            view()
                .absolute()
                .inset_0()
                .bg(move || state.palette().scrim.opacity(0.42))
                .on_press(on_close),
        )
        .child(
            view()
                .absolute()
                .bottom(px(0.0))
                .left(px(0.0))
                .right(px(0.0))
                .max_h(move || px((window().height.0 * ratio).max(260.0)))
                .rounded_t(px(28.0))
                .bg(move || state.palette().m3.surface_container)
                .pb(move || safe_area().bottom)
                .shadow_lg()
                .overflow_hidden()
                // M3 Drag Handle
                .child(
                    view()
                        .w_full()
                        .pt(px(12.0))
                        .pb(px(6.0))
                        .items_center()
                        .justify_center()
                        .child(
                            view()
                                .w(px(36.0))
                                .h(px(4.0))
                                .rounded(px(999.0))
                                .bg(move || state.palette().m3.sheet_handle),
                        ),
                )
                .child(body),
        )
}

/// Circular M3 Tonal Icon Button (`40×40dp`, `#FFDBD0` fill + `#9A452B` icon — e.g. Word Card speaker).
pub fn m3_tonal_icon_circle(
    state: AppState,
    svg_markup: &'static str,
    icon_size: f32,
    on_click: impl Fn() + 'static,
) -> View {
    view()
        .w(px(40.0))
        .h(px(40.0))
        .rounded(px(999.0))
        .bg(move || state.palette().m3.primary_container)
        .items_center()
        .justify_center()
        .hover(|s| s.opacity(0.9))
        .active(|s| s.opacity(0.76))
        .cursor(Cursor::Pointer)
        .on_press(on_click)
        .child(icon(svg_markup, icon_size, move || {
            AdaptiveColor::from(state.palette().m3.primary)
        }))
}

/// Material Design 3 Outlined Segmented Button Container (Option A: `主题 | 文本 | 注音`, `紧凑 | 适中 | 宽松`).
pub fn m3_segmented_bar(state: AppState) -> View {
    view()
        .flex_row()
        .items_center()
        .h(px(40.0))
        .rounded(px(999.0))
        .border_1()
        .border_color(move || state.palette().m3.outline_variant)
        .bg(move || state.palette().m3.surface_container_low)
        .overflow_hidden()
}

/// Single button inside an `m3_segmented_bar`, with `m3.secondary_container` selected wash.
pub fn m3_segmented_item(
    state: AppState,
    label: impl IntoReactive<SharedString>,
    selected: impl IntoReactive<bool>,
    with_right_divider: bool,
    on_click: impl Fn() + 'static,
) -> View {
    let selected = selected.into_reactive();
    let sel_bg = selected.clone();
    let sel_fg = selected;
    view()
        .flex_1()
        .h_full()
        .px(px(8.0))
        .items_center()
        .justify_center()
        .bg(move || {
            if sel_bg.get() {
                state.palette().m3.primary_container
            } else {
                transparent_black()
            }
        })
        .when(with_right_divider, |v| {
            v.border_r_1()
                .border_color(move || state.palette().m3.outline_variant)
        })
        .hover(|s| s.opacity(0.88))
        .active(|s| s.opacity(0.76))
        .cursor(Cursor::Pointer)
        .on_press(on_click)
        .child(
            text(label)
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    let p = state.palette();
                    if sel_fg.get() {
                        p.m3.on_primary_container
                    } else {
                        p.m3.on_surface_variant
                    }
                })
                .number_of_lines(1),
        )
}

/// Tactile single-line text input styled with recessed field surface.
pub fn text_field(
    state: AppState,
    value: impl IntoReactive<String>,
    placeholder: impl IntoReactive<String>,
    on_change: impl Fn(&str) + 'static,
) -> Input {
    input()
        .value(value)
        .placeholder(placeholder)
        .placeholder_color(move || state.palette().text_subtle)
        .px(px(12.0))
        .py(px(8.0))
        .rounded(px(9.0))
        .bg(move || state.palette().field)
        .border_1()
        .border_color(move || state.palette().border)
        .text_size(px(13.5))
        .text_color(move || state.palette().text)
        .on_change(on_change)
}

/// Elevated editorial card container (borderless M3 Tonal Surface Card on Android/mobile).
pub fn card_box(state: AppState) -> View {
    view()
        .rounded(move || px(if is_m3_mobile() { 18.0 } else { 14.0 }))
        .bg(move || {
            let p = state.palette();
            if is_m3_mobile() {
                p.m3.surface_container
            } else {
                p.card
            }
        })
        .border_1()
        .border_color(move || {
            let p = state.palette();
            if is_m3_mobile() {
                transparent_black()
            } else {
                p.border_subtle
            }
        })
}

/// Crisp book cover thumbnail with graceful typographic monogram fallback.
pub fn book_cover(
    title: &str,
    author: &str,
    cover_path: Option<&str>,
    width: f32,
    height: f32,
) -> View {
    let has_cover = cover_path.is_some_and(|p| !p.is_empty() && std::path::Path::new(p).is_file());
    if has_cover {
        let path = crate::services::reading_aids::normalize_image_uri(cover_path.unwrap());
        view()
            .w(px(width))
            .h(px(height))
            .rounded(px(7.0))
            .overflow_hidden()
            .bg(rgb(0x22201E))
            .child(
                image(path)
                    .w(px(width))
                    .h(px(height))
                    .object_fit(ResizeMode::Cover),
            )
    } else {
        let (bg, accent, ink) = monogram_cover_palette(title);
        let first_char: String = title
            .trim()
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "B".into());
        let short_title: String = title.chars().take(18).collect();
        let short_author: String = author.chars().take(14).collect();
        view()
            .w(px(width))
            .h(px(height))
            .rounded(px(7.0))
            .overflow_hidden()
            .bg(bg)
            .flex_row()
            .child(view().w(px((width * 0.08).clamp(4.0, 9.0))).h_full().bg(accent.opacity(0.65)))
            .child(
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .h_full()
                    .overflow_hidden()
                    .p(px((width * 0.1).clamp(6.0, 12.0)))
                    .justify_between()
                    .child(
                        text(first_char)
                            .text_size(px((width * 0.34).clamp(16.0, 34.0)))
                            .font_weight(FontWeight::BOLD)
                            .text_color(accent),
                    )
                    .child(
                        view()
                            .min_w(px(0.0))
                            .gap(px(2.0))
                            .child(
                                text(short_title)
                                    .text_size(px((width * 0.11).clamp(9.0, 12.5)))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(ink)
                                    .number_of_lines(2)
                                    .text_overflow(nsh_core::EllipsizeMode::Tail),
                            )
                            .when(!short_author.is_empty() && height >= 90.0, |v| {
                                v.child(
                                    text(short_author)
                                        .text_size(px((width * 0.09).clamp(8.5, 10.5)))
                                        .text_color(ink.opacity(0.72))
                                        .truncate(),
                                )
                            }),
                    ),
            )
    }
}

/// Centered modal overlay with translucent scrim and dismiss-on-backdrop-click
/// (uses M3 28dp dialog container on Android/mobile).
pub fn modal_shell(
    state: AppState,
    max_width: f32,
    on_close: impl Fn() + 'static,
    body: impl IntoElement,
) -> Overlay {
    overlay()
        .inset_0()
        .items_center()
        .justify_center()
        .p(px(20.0))
        .child(
            view()
                .absolute()
                .inset_0()
                .bg(move || state.palette().scrim)
                .on_press(on_close),
        )
        .child(
            view()
                .w_full()
                .max_w(px(max_width))
                .rounded(move || px(if is_m3_mobile() { 28.0 } else { 16.0 }))
                .bg(move || {
                    let p = state.palette();
                    if is_m3_mobile() {
                        p.m3.surface_container
                    } else {
                        p.popover
                    }
                })
                .border_1()
                .border_color(move || {
                    let p = state.palette();
                    if is_m3_mobile() {
                        transparent_black()
                    } else {
                        p.border
                    }
                })
                .shadow_lg()
                .overflow_hidden()
                .child(body),
        )
}

/// Bottom-center floating toast notification banner (lifted above the 80dp M3 Nav Bar on mobile).
pub fn toast_overlay(state: AppState) -> AnyElement {
    dynamic(move || {
        state.toast.get().map(|msg| {
            let is_error = msg.is_error;
            let text_val = msg.text;
            overlay()
                .bottom(move || {
                    if is_m3_mobile() {
                        px(96.0 + safe_area().bottom.0)
                    } else {
                        px(24.0)
                    }
                })
                .left_0()
                .right_0()
                .items_center()
                .pointer_events(PointerEvents::None)
                .child(
                    view()
                        .px(px(18.0))
                        .py(px(11.0))
                        .rounded(px(999.0))
                        .bg(move || {
                            let p = state.palette();
                            if is_error {
                                p.danger
                            } else if p.dark {
                                p.popover
                            } else {
                                p.m3.on_surface
                            }
                        })
                        .border_1()
                        .border_color(move || state.palette().border_subtle)
                        .shadow_lg()
                        .child(
                            text(text_val)
                                .text_size(px(13.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || {
                                    let p = state.palette();
                                    if is_error {
                                        Hsla::from(rgb(0xFFFFFF))
                                    } else if p.dark {
                                        p.text
                                    } else {
                                        p.m3.surface
                                    }
                                }),
                        ),
                )
        })
    })
    .into_element()
}

/// Tactile horizontal slider powered by `nsh_base::slider` (adapts to M3 track & thumb on mobile).
pub fn editorial_slider(
    state: AppState,
    min: f64,
    max: f64,
    step: f64,
    value: impl Fn() -> f64 + 'static,
    on_change: impl Fn(f64) + 'static,
) -> AnyElement {
    slider()
        .flex_1()
        .min(min)
        .max(max)
        .step(step)
        .value(move || Some(SliderValue::Single(value())))
        .track_style(|s| {
            s.h(move || px(if is_m3_mobile() { 32.0 } else { 24.0 }))
                .justify_center()
                .cursor(Cursor::Pointer)
        })
        .indicator_style(move |s| {
            s.h(move || px(if is_m3_mobile() { 5.0 } else { 3.5 }))
                .rounded(px(999.0))
                .bg(move || {
                    let p = state.palette();
                    if is_m3_mobile() {
                        p.m3.surface_container_highest
                    } else {
                        p.border
                    }
                })
        })
        .range_style(move |s| {
            s.rounded(px(999.0)).bg(move || {
                let p = state.palette();
                if is_m3_mobile() { p.m3.primary } else { p.accent }
            })
        })
        .thumb_style(move |s| {
            s.w(move || px(if is_m3_mobile() { 18.0 } else { 14.0 }))
                .h(move || px(if is_m3_mobile() { 18.0 } else { 14.0 }))
                .rounded(px(999.0))
                .bg(move || {
                    let p = state.palette();
                    if is_m3_mobile() { p.m3.primary } else { p.accent }
                })
                .border_2()
                .border_color(move || {
                    let p = state.palette();
                    if is_m3_mobile() {
                        p.m3.surface_container
                    } else {
                        p.card
                    }
                })
                .shadow_sm()
        })
        .on_change(move |v: &SliderValue| on_change(v.end()))
        .into_element()
}

/// Recessed pill track holding equal-width segmented options (adapts to M3 segmented bar on mobile).
pub fn segmented_strip(state: AppState) -> View {
    view()
        .flex_row()
        .items_center()
        .p(px(3.0))
        .gap(px(2.0))
        .rounded(px(999.0))
        .bg(move || {
            let p = state.palette();
            if is_m3_mobile() {
                p.m3.surface_container_high
            } else {
                p.field
            }
        })
        .border_1()
        .border_color(move || {
            let p = state.palette();
            if is_m3_mobile() {
                p.m3.outline_variant.opacity(0.6)
            } else {
                p.border_subtle
            }
        })
}

/// Single option inside a `segmented_strip`.
pub fn segmented_option(
    state: AppState,
    label: impl IntoReactive<SharedString>,
    selected: impl IntoReactive<bool>,
    on_click: impl Fn() + 'static,
) -> View {
    let selected = selected.into_reactive();
    let sel_bg = selected.clone();
    let sel_bd = selected.clone();
    let sel_fg = selected;
    view()
        .flex_1()
        .px(px(10.0))
        .py(move || px(if is_m3_mobile() { 7.5 } else { 6.0 }))
        .rounded(px(999.0))
        .items_center()
        .justify_center()
        .border_1()
        .bg(move || {
            let p = state.palette();
            if sel_bg.get() {
                if is_m3_mobile() {
                    p.m3.primary_container
                } else {
                    p.card
                }
            } else {
                transparent_black()
            }
        })
        .border_color(move || {
            let p = state.palette();
            if sel_bd.get() {
                if is_m3_mobile() {
                    transparent_black()
                } else {
                    p.border
                }
            } else {
                transparent_black()
            }
        })
        .hover(|s| s.opacity(0.88))
        .active(|s| s.opacity(0.76))
        .cursor(Cursor::Pointer)
        .on_press(on_click)
        .child(
            text(label)
                .text_size(px(12.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    let p = state.palette();
                    if sel_fg.get() {
                        if is_m3_mobile() {
                            p.m3.on_primary_container
                        } else {
                            p.text
                        }
                    } else if is_m3_mobile() {
                        p.m3.on_surface_variant
                    } else {
                        p.text_muted
                    }
                })
                .number_of_lines(1),
        )
}

/// Floating anchored dropdown for choosing any of the 14 `ReaderFont`s (zero layout shift).
pub fn font_picker_dropdown(state: AppState) -> View {
    let open = signal(false);
    let trigger_ref = element_ref();
    let trigger_w = signal(220.0_f32);

    view()
        .flex_1()
        .child(
            view()
                .element_ref(&trigger_ref)
                .on_layout(move |frame: &Bounds<Points>| {
                    let w = frame.size.width.0;
                    if w > 0.0 && (trigger_w.get_untracked() - w).abs() > 0.5 {
                        trigger_w.set(w);
                    }
                })
                .flex_row()
                .items_center()
                .justify_between()
                .px(px(12.0))
                .py(px(7.5))
                .rounded(px(9.0))
                .bg(move || state.palette().field)
                .border_1()
                .border_color(move || {
                    let p = state.palette();
                    if open.get() { p.accent } else { p.border }
                })
                .hover(|s| s.opacity(0.9))
                .cursor(Cursor::Pointer)
                .on_press(move || open.update(|v| *v = !*v))
                .child(
                    text(move || state.settings.get().font.label().to_string())
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || state.palette().text)
                        .truncate(),
                )
                .child(icon(icons::CHEVRON_DOWN, 14.0, move || {
                    let p = state.palette();
                    AdaptiveColor::from(if open.get() { p.accent } else { p.text_muted })
                })),
        )
        .child(when(
            move || open.get(),
            move || {
                overlay()
                    .anchor(&trigger_ref)
                    .placement(Placement::Bottom)
                    .align(Align::Start)
                    .offset(px(6.0))
                    .margin(px(12.0))
                    .on_press_outside(move |_: &Point<Points>| open.set(false))
                    .on_cancel(move || open.set(false))
                    .child(
                        view()
                            .w(move || px(trigger_w.get().max(180.0)))
                            .h(move || px((window().height.0 - 48.0).clamp(120.0, 268.0)))
                            .rounded(px(11.0))
                            .bg(move || state.palette().popover)
                            .border_1()
                            .border_color(move || state.palette().border)
                            .shadow_lg()
                            .overflow_hidden()
                            .child(
                                scroll().flex_1().child(
                                    view().p(px(5.0)).gap(px(2.0)).children(
                                        ReaderFont::ALL.into_iter().map(move |font| {
                                            view()
                                                .flex_row()
                                                .items_center()
                                                .justify_between()
                                                .px(px(10.0))
                                                .py(px(7.0))
                                                .rounded(px(7.0))
                                                .bg(move || {
                                                    if state.settings.get().font == font {
                                                        state.palette().accent_soft
                                                    } else {
                                                        transparent_black()
                                                    }
                                                })
                                                .hover(|s| s.opacity(0.84))
                                                .cursor(Cursor::Pointer)
                                                .on_press(move || {
                                                    state.update_settings(|s| s.font = font);
                                                    open.set(false);
                                                })
                                                .child(
                                                    text(font.label())
                                                        .text_size(px(13.0))
                                                        .font_family(reader_font_family(font))
                                                        .text_color(move || {
                                                            let p = state.palette();
                                                            if state.settings.get().font == font {
                                                                p.accent
                                                            } else {
                                                                p.text
                                                            }
                                                        }),
                                                )
                                                .child(when(
                                                    move || state.settings.get().font == font,
                                                    move || {
                                                        icon(icons::CHECK, 13.0, move || {
                                                            AdaptiveColor::from(
                                                                state.palette().accent,
                                                            )
                                                        })
                                                    },
                                                ))
                                        }),
                                    ),
                                ),
                            ),
                    )
            },
        ))
}

#[derive(Clone, Copy)]
struct SwatchSpec {
    slot: usize,
    zh: &'static str,
    en: &'static str,
    is_none: bool,
    color_fn: fn(AppState) -> Hsla,
}

fn render_swatch_row(
    state: AppState,
    label_key: &'static str,
    specs: &'static [SwatchSpec],
    current_slot: impl Fn(AppState) -> usize + Copy + 'static,
    on_pick: impl Fn(AppState, usize) + Copy + 'static,
) -> View {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(10.0))
        .child(
            text(move || state.t(label_key).to_string())
                .w(px(66.0))
                .text_size(px(12.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || state.palette().text_muted),
        )
        .child(
            view()
                .flex_1()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .children(specs.iter().copied().map(move |spec| {
                    let slot = spec.slot;
                    let is_none = spec.is_none;
                    let color_fn = spec.color_fn;
                    view()
                        .w(px(28.0))
                        .h(px(20.0))
                        .rounded(px(999.0))
                        .items_center()
                        .justify_center()
                        .bg(move || {
                            if is_none {
                                state.palette().card
                            } else {
                                color_fn(state)
                            }
                        })
                        .border(move || {
                            px(if current_slot(state) == slot {
                                2.5
                            } else {
                                1.0
                            })
                        })
                        .border_color(move || {
                            let p = state.palette();
                            if current_slot(state) == slot {
                                p.text
                            } else {
                                p.border
                            }
                        })
                        .hover(|s| s.opacity(0.88))
                        .cursor(Cursor::Pointer)
                        .on_press(move || on_pick(state, slot))
                        .when(is_none, |v| {
                            v.child(
                                text("∅")
                                    .text_size(px(11.0))
                                    .text_color(move || state.palette().text_subtle),
                            )
                        })
                })),
        )
        .child(
            text(move || {
                let slot = current_slot(state);
                let en = state.is_english();
                specs
                    .iter()
                    .find(|s| s.slot == slot)
                    .or_else(|| specs.first())
                    .map(|s| if en { s.en } else { s.zh })
                    .unwrap_or("")
                    .to_string()
            })
            .w(px(40.0))
            .text_right()
            .text_size(px(12.0))
            .text_color(move || state.palette().text_muted),
        )
}

const PEN_SWATCHES: &[SwatchSpec] = &[
    SwatchSpec {
        slot: 0,
        zh: "朱红",
        en: "Red",
        is_none: false,
        color_fn: |_| hex_to_hsla("#B84C39"),
    },
    SwatchSpec {
        slot: 1,
        zh: "靛蓝",
        en: "Blue",
        is_none: false,
        color_fn: |_| hex_to_hsla("#2F669E"),
    },
    SwatchSpec {
        slot: 2,
        zh: "松绿",
        en: "Green",
        is_none: false,
        color_fn: |_| hex_to_hsla("#3D7352"),
    },
    SwatchSpec {
        slot: 3,
        zh: "墨灰",
        en: "Gray",
        is_none: false,
        color_fn: |_| hex_to_hsla("#5B6168"),
    },
];

const HIGHLIGHT_SWATCHES: &[SwatchSpec] = &[
    SwatchSpec {
        slot: 4,
        zh: "黄",
        en: "Yellow",
        is_none: false,
        color_fn: |_| hex_to_hsla("#F2C438"),
    },
    SwatchSpec {
        slot: 5,
        zh: "绿",
        en: "Green",
        is_none: false,
        color_fn: |_| hex_to_hsla("#7CC66F"),
    },
    SwatchSpec {
        slot: 6,
        zh: "蓝",
        en: "Blue",
        is_none: false,
        color_fn: |_| hex_to_hsla("#6AA8F0"),
    },
    SwatchSpec {
        slot: 7,
        zh: "粉",
        en: "Pink",
        is_none: false,
        color_fn: |_| hex_to_hsla("#F084AC"),
    },
];

const GLOSS_COLOR_SWATCHES: &[SwatchSpec] = &[
    SwatchSpec {
        slot: 0,
        zh: "青",
        en: "Teal",
        is_none: false,
        color_fn: |s| hex_to_hsla(&s.current_theme().gloss),
    },
    SwatchSpec {
        slot: 1,
        zh: "蓝",
        en: "Blue",
        is_none: false,
        color_fn: |s| hex_to_hsla(if s.palette().dark { "#75B2E6" } else { "#2E6A9E" }),
    },
    SwatchSpec {
        slot: 2,
        zh: "橙",
        en: "Orange",
        is_none: false,
        color_fn: |s| hex_to_hsla(if s.palette().dark { "#E5A763" } else { "#B86624" }),
    },
    SwatchSpec {
        slot: 3,
        zh: "灰",
        en: "Gray",
        is_none: false,
        color_fn: |s| hex_to_hsla(if s.palette().dark { "#9AA3AD" } else { "#6E7378" }),
    },
];

const SOFT_BG_SWATCHES: &[SwatchSpec] = &[
    SwatchSpec {
        slot: 0,
        zh: "无",
        en: "None",
        is_none: true,
        color_fn: |_| transparent_black(),
    },
    SwatchSpec {
        slot: 1,
        zh: "奶黄",
        en: "Amber",
        is_none: false,
        color_fn: |s| {
            hex_to_hsla_alpha(if s.palette().dark { "#7A6533" } else { "#F4E0A2" }, 0.9)
        },
    },
    SwatchSpec {
        slot: 2,
        zh: "薄荷",
        en: "Mint",
        is_none: false,
        color_fn: |s| {
            hex_to_hsla_alpha(if s.palette().dark { "#356655" } else { "#C8ECDC" }, 0.9)
        },
    },
    SwatchSpec {
        slot: 3,
        zh: "雾蓝",
        en: "Sky",
        is_none: false,
        color_fn: |s| {
            hex_to_hsla_alpha(if s.palette().dark { "#355978" } else { "#CCE3F8" }, 0.9)
        },
    },
];

const WORD_COLOR_SWATCHES: &[SwatchSpec] = &[
    SwatchSpec {
        slot: 0,
        zh: "默认",
        en: "Default",
        is_none: false,
        color_fn: |s| s.palette().text,
    },
    SwatchSpec {
        slot: 1,
        zh: "青",
        en: "Cyan",
        is_none: false,
        color_fn: |s| hex_to_hsla(if s.palette().dark { "#78C9BA" } else { "#2D7066" }),
    },
    SwatchSpec {
        slot: 2,
        zh: "蓝",
        en: "Blue",
        is_none: false,
        color_fn: |s| hex_to_hsla(if s.palette().dark { "#7DB3E6" } else { "#2B5F96" }),
    },
    SwatchSpec {
        slot: 3,
        zh: "橙",
        en: "Orange",
        is_none: false,
        color_fn: |s| hex_to_hsla(if s.palette().dark { "#E3A666" } else { "#A65A22" }),
    },
];

pub fn pen_color_row(state: AppState) -> View {
    render_swatch_row(
        state,
        "reader_pen",
        PEN_SWATCHES,
        |s| s.settings.get().selection_color_slot % 4,
        |s, slot| s.update_settings(|cfg| cfg.selection_color_slot = slot),
    )
}

pub fn highlight_color_row(state: AppState) -> View {
    render_swatch_row(
        state,
        "reader_highlighter",
        HIGHLIGHT_SWATCHES,
        |s| {
            let slot = s.settings.get().highlight_color_slot;
            if slot < 4 { slot + 4 } else { slot }
        },
        |s, slot| s.update_settings(|cfg| cfg.highlight_color_slot = slot),
    )
}

pub fn gloss_color_row(state: AppState) -> View {
    render_swatch_row(
        state,
        "reader_annotation_color",
        GLOSS_COLOR_SWATCHES,
        |s| s.settings.get().gloss_color_slot,
        |s, slot| s.update_settings(|cfg| cfg.gloss_color_slot = slot),
    )
}

pub fn gloss_bg_row(state: AppState) -> View {
    render_swatch_row(
        state,
        "reader_annotation_background",
        SOFT_BG_SWATCHES,
        |s| s.settings.get().gloss_background_slot,
        |s, slot| s.update_settings(|cfg| cfg.gloss_background_slot = slot),
    )
}

pub fn word_color_row(state: AppState) -> View {
    render_swatch_row(
        state,
        "word_color",
        WORD_COLOR_SWATCHES,
        |s| s.settings.get().word_color_slot,
        |s, slot| s.update_settings(|cfg| cfg.word_color_slot = slot),
    )
}

pub fn word_bg_row(state: AppState) -> View {
    render_swatch_row(
        state,
        "word_background",
        SOFT_BG_SWATCHES,
        |s| s.settings.get().word_background_slot,
        |s, slot| s.update_settings(|cfg| cfg.word_background_slot = slot),
    )
}

/// Shared live Note Dash Thickness control (`1.5..=8.0 px`, step `0.5 px`), synced 1:1
/// between the Reader `aA -> Text` popover and the Settings screen with a live 2-color dash
/// specimen preview.
pub fn note_dash_thickness_control(state: AppState, compact: bool) -> View {
    let step_btn_sz = if compact { 26.0 } else { 28.0 };
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(
            view()
                .test_id("note-dash-thickness-dec")
                .w(px(step_btn_sz))
                .h(px(step_btn_sz))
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
                        let next = ((s.note_dash_thickness - 0.5) * 2.0).round() / 2.0;
                        s.note_dash_thickness = next.clamp(1.5, 8.0);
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
            1.5,
            8.0,
            0.5,
            move || state.settings.get().note_dash_thickness as f64,
            move |v| {
                state.update_settings(|s| {
                    let snapped = ((v as f32) * 2.0).round() / 2.0;
                    s.note_dash_thickness = snapped.clamp(1.5, 8.0);
                });
            },
        ))
        .child(
            view()
                .test_id("note-dash-thickness-inc")
                .w(px(step_btn_sz))
                .h(px(step_btn_sz))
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
                        let next = ((s.note_dash_thickness + 0.5) * 2.0).round() / 2.0;
                        s.note_dash_thickness = next.clamp(1.5, 8.0);
                    });
                })
                .child(
                    text("+")
                        .text_size(px(15.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || state.palette().text),
                ),
        )
        // Live miniature 2-color dash preview showing the exact selected stroke thickness
        .child(
            view()
                .w(px(28.0))
                .h(px(14.0))
                .flex_row()
                .items_center()
                .justify_end()
                .gap(px(0.0))
                .child(
                    view()
                        .w(px(15.0))
                        .h(move || px(state.settings.get().note_dash_thickness.clamp(1.5, 8.0)))
                        .rounded_l(px(999.0))
                        .bg(move || crate::palette::note_ink_color("jade", state.palette().dark)),
                )
                .child(
                    view()
                        .w(px(13.0))
                        .h(move || px(state.settings.get().note_dash_thickness.clamp(1.5, 8.0)))
                        .bg(move || {
                            crate::palette::note_ink_color("terracotta", state.palette().dark)
                        }),
                ),
        )
        .child(
            text(move || {
                let v = state.settings.get().note_dash_thickness;
                if (v - v.round()).abs() < 0.05 {
                    format!("{v:.0}px")
                } else {
                    format!("{v:.1}px")
                }
            })
            .w(px(if compact { 34.0 } else { 40.0 }))
            .text_right()
            .text_size(px(12.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(move || state.palette().text),
        )
}

/// Live baseline-aligned Ruby annotation preview (`Be taciturn.`) shared by `aA` & Settings.
pub fn gloss_live_preview(state: AppState) -> View {
    view()
        .p(px(14.0))
        .rounded(px(11.0))
        .bg(move || state.palette().canvas)
        .border_1()
        .border_color(move || state.palette().border_subtle)
        .gap(px(8.0))
        .child(
            text(move || state.t("reader_preview").to_string())
                .text_size(px(11.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || state.palette().text_subtle),
        )
        .child(dynamic(move || {
            let settings = state.settings.get();
            let gloss_on = settings.gloss_enabled;
            let body_size = settings.font_size.unwrap_or(DEFAULT_READER_FONT_SIZE);
            let gloss_size = settings.gloss_font_size;
            let font_fam = reader_font_family(settings.font);

            text("Be ")
                .text_size(px(body_size))
                .font_family(font_fam)
                .text_color(move || state.palette().text)
                .child(if gloss_on {
                    view()
                        .align_text_bottom()
                        .items_center()
                        .child(
                            view()
                                .px(px(3.0))
                                .mx(px(1.0))
                                .mb(px(1.0))
                                .rounded(px(3.0))
                                .bg(move || {
                                    state.palette().gloss_bg.unwrap_or(transparent_black())
                                })
                                .child(
                                    text("沉默寡言的")
                                        .text_size(px(gloss_size))
                                        .line_height(LineHeight::Multiple(1.1))
                                        .text_color(move || state.palette().gloss_fg),
                                ),
                        )
                        .child(
                            view()
                                .rounded(px(3.0))
                                .bg(move || {
                                    state.palette().word_bg.unwrap_or(transparent_black())
                                })
                                .child(
                                    text("taciturn")
                                        .text_size(px(body_size))
                                        .font_family(font_fam)
                                        .text_color(move || {
                                            let p = state.palette();
                                            p.word_fg.unwrap_or(p.text)
                                        }),
                                ),
                        )
                        .into_element()
                } else {
                    text("taciturn")
                        .text_size(px(body_size))
                        .font_family(font_fam)
                        .text_color(move || state.palette().text)
                        .into_element()
                })
                .child(".")
                .into_element()
        }))
}
