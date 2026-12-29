//! Chinese Traditional Color Themes Gallery (12 curated themes) & Custom Theme Studio
//! with 8 editable semantic color slots, 96 curated traditional swatches, RGB & Hex editors,
//! and live whole-app preview.

use nsh_core::LineHeight;
use nsh_core::prelude::*;
use readwise_core::themes::{ColorTheme, ThemeColorSlot, swatches_for_slot};

use crate::icons::{self, icon};
use crate::palette::{MONO_FONT_FAMILY, hex_to_hsla, hex_to_hsla_alpha, is_m3_mobile};
use crate::state::AppState;
use crate::ui::components::{
    card_box, danger_btn, ghost_btn, icon_btn, pill_chip, primary_btn, secondary_btn, text_field,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ThemeTab {
    All,
    Builtin,
    Favorites,
    Custom,
}

fn slot_hex(theme: &ColorTheme, slot: ThemeColorSlot) -> String {
    match slot {
        ThemeColorSlot::Surface => theme.surface.clone(),
        ThemeColorSlot::Text => theme.text.clone(),
        ThemeColorSlot::Accent => theme.accent.clone(),
        ThemeColorSlot::Gloss => theme.gloss.clone(),
        ThemeColorSlot::GlossBg => theme.gloss_bg.clone(),
        ThemeColorSlot::WordColor => theme.word_color.clone(),
        ThemeColorSlot::Highlight => theme.highlight.clone(),
        ThemeColorSlot::Selection => theme.selection.clone(),
    }
}

fn set_slot_hex(theme: &mut ColorTheme, slot: ThemeColorSlot, hex: String) {
    match slot {
        ThemeColorSlot::Surface => {
            theme.surface = hex;
            theme.dark = ColorTheme::is_dark_hex(&theme.surface);
            theme.card = None;
            theme.field = None;
            theme.border = None;
            theme.muted = None;
        }
        ThemeColorSlot::Text => theme.text = hex,
        ThemeColorSlot::Accent => theme.accent = hex,
        ThemeColorSlot::Gloss => theme.gloss = hex,
        ThemeColorSlot::GlossBg => theme.gloss_bg = hex,
        ThemeColorSlot::WordColor => theme.word_color = hex,
        ThemeColorSlot::Highlight => theme.highlight = hex,
        ThemeColorSlot::Selection => theme.selection = hex,
    }
}

pub fn themes_page(state: AppState) -> AnyElement {
    let tab = signal(ThemeTab::All);
    let draft = signal({
        let mut base = state.active_theme.get_untracked();
        base.id = String::new();
        base.builtin = false;
        base.favorite = true;
        base.name = String::new();
        base.name_en = String::new();
        base
    });
    let active_slot = signal(ThemeColorSlot::Surface);
    let hex_input = signal(draft.get_untracked().surface.clone());

    let select_slot = move |slot: ThemeColorSlot| {
        active_slot.set(slot);
        hex_input.set(slot_hex(&draft.get_untracked(), slot));
    };

    let apply_hex_to_slot = move |raw: &str| {
        let slot = active_slot.get_untracked();
        if let Some(norm) = ColorTheme::normalize_hex(raw) {
            draft.update(|d| set_slot_hex(d, slot, norm.clone()));
            hex_input.set(norm);
            if state.preview_theme.get_untracked().is_some() {
                state.preview_theme.set(Some(draft.get_untracked().normalized()));
            }
        }
    };

    let m3 = computed(is_m3_mobile);

    view()
        .flex_1()
        .h_full()
        .bg(move || state.palette().surface_bg(m3.get()))
        // Header + filter tabs
        .child(
            view()
                .px(move || px(if m3.get() { 16.0 } else { 28.0 }))
                .pt(move || px(if m3.get() { 14.0 } else { 22.0 }))
                .pb(px(12.0))
                .gap(px(12.0))
                .border_b_1()
                .border_color(move || state.palette().border_subtle)
                .child(
                    view()
                        .gap(px(4.0))
                        .child(
                            text(move || state.t("themes_gallery_heading"))
                                .text_size(move || px(if m3.get() { 20.0 } else { 24.0 }))
                                .font_weight(FontWeight::BOLD)
                                .text_color(move || state.palette().text),
                        )
                        .child(
                            text(move || state.t("themes_gallery_hint"))
                                .text_size(px(13.0))
                                .text_color(move || state.palette().text_muted),
                        ),
                )
                .child(
                    scroll().horizontal().scrollbar(false).child(
                        view()
                            .flex_row()
                            .gap(px(8.0))
                            .child(pill_chip(
                                state,
                                move || state.t("theme_filter_all"),
                                move || tab.get() == ThemeTab::All,
                                move || tab.set(ThemeTab::All),
                            ))
                            .child(pill_chip(
                                state,
                                move || state.t("theme_filter_builtin"),
                                move || tab.get() == ThemeTab::Builtin,
                                move || tab.set(ThemeTab::Builtin),
                            ))
                            .child(pill_chip(
                                state,
                                move || state.t("theme_filter_fav"),
                                move || tab.get() == ThemeTab::Favorites,
                                move || tab.set(ThemeTab::Favorites),
                            ))
                            .child(pill_chip(
                                state,
                                move || state.t("theme_filter_custom"),
                                move || tab.get() == ThemeTab::Custom,
                                move || tab.set(ThemeTab::Custom),
                            )),
                    ),
                ),
        )
        .child(
            scroll().flex_1().child(
                view()
                    .p(move || px(if m3.get() { 16.0 } else { 28.0 }))
                    .gap(px(20.0))
                    // Gallery cards grid
                    .child(dynamic(move || {
                        let cur_tab = tab.get();
                        let active_id = state.active_theme.get().id;
                        let themes: Vec<ColorTheme> = state
                            .all_themes
                            .get()
                            .into_iter()
                            .filter(|t| match cur_tab {
                                ThemeTab::All => true,
                                ThemeTab::Builtin => t.builtin,
                                ThemeTab::Favorites => t.favorite,
                                ThemeTab::Custom => !t.builtin,
                            })
                            .collect();

                        if themes.is_empty() {
                            return view()
                                .py(px(20.0))
                                .child(
                                    text(move || {
                                        if state.is_english() {
                                            "No themes in this tab yet. Craft one below!"
                                        } else {
                                            "当前分组暂无主题，可在下方自定义工坊中调色并收藏。"
                                        }
                                    })
                                    .text_size(px(13.5))
                                    .text_color(move || state.palette().text_muted),
                                )
                                .into_element();
                        }

                        view()
                            .flex_row()
                            .flex_wrap()
                            .gap(px(14.0))
                            .children(themes.into_iter().map(|t| {
                                theme_specimen_card(
                                    state,
                                    t,
                                    &active_id,
                                    cur_tab == ThemeTab::Custom,
                                    draft,
                                    active_slot,
                                    hex_input,
                                )
                            }))
                            .into_element()
                    }))
                    // Custom Theme Studio (shown under Custom tab)
                    .child(when(
                        move || tab.get() == ThemeTab::Custom,
                        move || {
                            custom_theme_studio(
                                state,
                                draft,
                                active_slot,
                                hex_input,
                                select_slot,
                                apply_hex_to_slot,
                            )
                        },
                    )),
            ),
        )
        .into_element()
}

fn theme_specimen_card(
    state: AppState,
    theme: ColorTheme,
    active_id: &str,
    show_edit: bool,
    draft: Signal<ColorTheme>,
    active_slot: Signal<ThemeColorSlot>,
    hex_input: Signal<String>,
) -> View {
    let is_active = theme.id == active_id;
    let surface = hex_to_hsla(&theme.surface);
    let ink = hex_to_hsla(&theme.text);
    let accent = hex_to_hsla(&theme.accent);
    let gloss = hex_to_hsla(&theme.gloss);
    let hl = hex_to_hsla_alpha(&theme.highlight, 0.38);

    let title = theme.display_name(state.is_english()).to_string();
    let pinyin = theme.pinyin.clone();
    let fav = theme.favorite;
    let fav_id = theme.id.clone();
    let apply_t = theme.clone();
    let edit_t = theme.clone();

    view()
        .w(move || {
            if is_m3_mobile() {
                let avail = (window().width.0 - 32.0 - 14.0).max(260.0);
                px((avail * 0.5).floor().clamp(150.0, 230.0))
            } else {
                px(230.0)
            }
        })
        .p(px(15.0))
        .rounded(move || px(if is_m3_mobile() { 18.0 } else { 14.0 }))
        .bg(surface)
        .border(px(if is_active { 2.5 } else { 1.0 }))
        .border_color(if is_active {
            accent
        } else {
            ink.opacity(0.18)
        })
        .shadow_sm()
        .gap(px(10.0))
        .cursor(Cursor::Pointer)
        .hover(|s| s.opacity(0.95))
        .on_press(move || state.apply_theme(apply_t.clone()))
        // Top row: Name + Favorite star
        .child(
            view()
                .flex_row()
                .items_start()
                .justify_between()
                .child(
                    view()
                        .gap(px(2.0))
                        .child(
                            text(title)
                                .text_size(px(14.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(ink),
                        )
                        .child(
                            text(pinyin)
                                .text_size(px(11.0))
                                .text_color(ink.opacity(0.62)),
                        ),
                )
                .child(
                    view()
                        .w(px(26.0))
                        .h(px(26.0))
                        .rounded(px(7.0))
                        .items_center()
                        .justify_center()
                        .cursor(Cursor::Pointer)
                        .on_press(move || state.toggle_theme_favorite(fav_id.clone(), !fav))
                        .child(icon(
                            if fav { icons::STAR_FILLED } else { icons::STAR },
                            14.0,
                            if fav { accent } else { ink.opacity(0.45) },
                        )),
                ),
        )
        // Mini reading specimen with baseline-aligned ruby gloss + highlight
        .child(
            view()
                .p(px(10.0))
                .rounded(px(9.0))
                .bg(ink.opacity(if theme.dark { 0.08 } else { 0.04 }))
                .gap(px(4.0))
                .child(
                    text("A quiet ")
                        .text_size(px(13.0))
                        .line_height(LineHeight::Multiple(1.4))
                        .text_color(ink)
                        .child(
                            view()
                                .align_text_bottom()
                                .items_center()
                                .px(px(1.5))
                                .child(
                                    text("孤独")
                                        .mb(px(1.0))
                                        .text_size(px(8.5))
                                        .line_height(LineHeight::Multiple(1.1))
                                        .text_color(gloss),
                                )
                                .child(
                                    text("solitude")
                                        .text_size(px(13.0))
                                        .bg(hl)
                                        .text_color(ink),
                                ),
                        ),
                ),
        )
        // 4 color dots + optional Edit button
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    view()
                        .flex_row()
                        .gap(px(6.0))
                        .children([surface, ink, accent, gloss].into_iter().map(|c| {
                            view()
                                .w(px(14.0))
                                .h(px(14.0))
                                .rounded(px(999.0))
                                .bg(c)
                                .border_1()
                                .border_color(ink.opacity(0.25))
                        })),
                )
                .when(show_edit && !theme.builtin, |v| {
                    v.child(
                        view()
                            .px(px(8.0))
                            .py(px(3.0))
                            .rounded(px(6.0))
                            .bg(accent.opacity(0.16))
                            .cursor(Cursor::Pointer)
                            .on_press(move || {
                                let slot = active_slot.get_untracked();
                                hex_input.set(slot_hex(&edit_t, slot));
                                draft.set(edit_t.clone());
                            })
                            .child(
                                text(move || state.t("edit"))
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(accent),
                            ),
                    )
                }),
        )
}

fn custom_theme_studio(
    state: AppState,
    draft: Signal<ColorTheme>,
    active_slot: Signal<ThemeColorSlot>,
    hex_input: Signal<String>,
    select_slot: impl Fn(ThemeColorSlot) + Copy + 'static,
    apply_hex: impl Fn(&str) + Copy + 'static,
) -> View {
    let slots: &[(ThemeColorSlot, &'static str)] = &[
        (ThemeColorSlot::Surface, "theme_target_surface"),
        (ThemeColorSlot::Text, "theme_target_text"),
        (ThemeColorSlot::Accent, "theme_target_accent"),
        (ThemeColorSlot::Gloss, "theme_target_gloss"),
        (ThemeColorSlot::GlossBg, "theme_target_gloss_bg"),
        (ThemeColorSlot::WordColor, "theme_target_word_color"),
        (ThemeColorSlot::Highlight, "theme_target_hl"),
        (ThemeColorSlot::Selection, "theme_target_sel"),
    ];

    card_box(state)
        .p(px(22.0))
        .gap(px(18.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(move || state.t("themes_customizer_heading"))
                        .text_size(px(18.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(move || state.palette().text),
                )
                .child(secondary_btn(
                    state,
                    move || {
                        if state.preview_theme.get().is_some() {
                            state.t("theme_cancel_preview_btn")
                        } else {
                            state.t("theme_live_preview_btn")
                        }
                    },
                    move || {
                        if state.preview_theme.get_untracked().is_some() {
                            state.preview_theme.set(None);
                        } else {
                            state.preview_theme.set(Some(draft.get_untracked().normalized()));
                        }
                    },
                )),
        )
        // Live reading preview card
        .child(dynamic(move || {
            let d = draft.get();
            let surf = hex_to_hsla(&d.surface);
            let ink = hex_to_hsla(&d.text);
            let acc = hex_to_hsla(&d.accent);
            let gloss = hex_to_hsla(&d.gloss);
            let gloss_bg = d
                .gloss_bg_rgba()
                .map(|(r, g, b, a)| crate::palette::rgba_f32(r, g, b, a))
                .unwrap_or(transparent_black());
            let word_fg = d
                .word_color_rgb()
                .map(|(r, g, b)| crate::palette::rgba_f32(r, g, b, 1.0))
                .unwrap_or(ink);
            let hl = hex_to_hsla_alpha(&d.highlight, 0.36);
            let sel = hex_to_hsla_alpha(&d.selection, 0.28);

            let ruby_word = |w: &'static str, g: &'static str| {
                view()
                    .align_text_bottom()
                    .items_center()
                    .px(px(1.5))
                    .child(
                        view()
                            .px(px(3.0))
                            .mb(px(1.0))
                            .rounded(px(3.0))
                            .bg(gloss_bg)
                            .child(
                                text(g)
                                    .text_size(px(9.5))
                                    .line_height(LineHeight::Multiple(1.1))
                                    .text_color(gloss),
                            ),
                    )
                    .child(text(w).text_size(px(16.0)).text_color(word_fg))
            };

            view()
                .p(px(20.0))
                .rounded(px(12.0))
                .bg(surf)
                .border_1()
                .border_color(ink.opacity(0.18))
                .gap(px(10.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            text(move || state.t("theme_preview_meta"))
                                .text_size(px(11.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(acc),
                        )
                        .child(
                            text(format!("{} · {} · {}", d.surface, d.text, d.accent))
                                .text_size(px(11.0))
                                .font_family(MONO_FONT_FAMILY)
                                .text_color(ink.opacity(0.6)),
                        ),
                )
                .child(
                    text("The ")
                        .text_size(px(16.0))
                        .line_height(LineHeight::Multiple(1.7))
                        .text_color(ink)
                        .child(ruby_word("taciturn", "沉默寡言的"))
                        .child(" keeper gazed at the ")
                        .child(text("luminous horizon").bg(hl))
                        .child(" with quiet ")
                        .child(ruby_word("resilience", "韧性"))
                        .child(" and ")
                        .child(text("calm selection").bg(sel))
                        .child("."),
                )
        }))
        // 8 Slot Selector Pills
        .child(
            view()
                .gap(px(8.0))
                .child(
                    text(move || state.t("theme_target_label"))
                        .text_size(px(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || state.palette().text_muted),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap(px(6.0))
                        .children(slots.iter().map(|&(slot, key)| {
                            pill_chip(
                                state,
                                move || state.t(key),
                                move || active_slot.get() == slot,
                                move || select_slot(slot),
                            )
                        })),
                ),
        )
        // 12 Curated Traditional Swatches for the active slot
        .child(
            view()
                .gap(px(8.0))
                .child(
                    text(move || state.t("theme_palette_label"))
                        .text_size(px(12.5))
                        .text_color(move || state.palette().text_muted),
                )
                .child(dynamic(move || {
                    let slot = active_slot.get();
                    let cur_hex = slot_hex(&draft.get(), slot);
                    let en = state.is_english();
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap(px(8.0))
                        .children(swatches_for_slot(slot).iter().map(|&(zh, en_name, hex)| {
                            let c = hex_to_hsla(hex);
                            let selected = cur_hex.eq_ignore_ascii_case(hex);
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .px(px(9.0))
                                .py(px(6.0))
                                .rounded(px(9.0))
                                .bg(move || state.palette().field)
                                .border(px(if selected { 2.0 } else { 1.0 }))
                                .border_color(move || {
                                    if selected {
                                        state.palette().accent
                                    } else {
                                        state.palette().border_subtle
                                    }
                                })
                                .cursor(Cursor::Pointer)
                                .on_press(move || apply_hex(hex))
                                .child(
                                    view()
                                        .w(px(16.0))
                                        .h(px(16.0))
                                        .rounded(px(999.0))
                                        .bg(c)
                                        .border_1()
                                        .border_color(move || state.palette().border),
                                )
                                .child(
                                    text(if en { en_name } else { zh })
                                        .text_size(px(12.0))
                                        .text_color(move || state.palette().text),
                                )
                        }))
                })),
        )
        // Hex Input + RGB quick steppers + Clear optional slot
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(10.0))
                .child(
                    text_field(
                        state,
                        move || hex_input.get(),
                        "#F7F4EA".to_string(),
                        move |v| hex_input.set(v.to_string()),
                    )
                    .w(px(130.0))
                    .font_family(MONO_FONT_FAMILY)
                    .on_submit(move |v: &str| apply_hex(v)),
                )
                .child(secondary_btn(
                    state,
                    move || state.t("theme_hex_apply"),
                    move || apply_hex(&hex_input.get_untracked()),
                ))
                .child(when(
                    move || {
                        matches!(
                            active_slot.get(),
                            ThemeColorSlot::GlossBg | ThemeColorSlot::WordColor
                        )
                    },
                    move || {
                        ghost_btn(
                            state,
                            move || state.t("theme_clear_color_btn"),
                            move || {
                                let slot = active_slot.get_untracked();
                                draft.update(|d| set_slot_hex(d, slot, String::new()));
                                hex_input.set(String::new());
                            },
                        )
                    },
                ))
                .child(rgb_channel_controls(state, draft, active_slot, hex_input)),
        )
        // Theme Name + Save & Favorite + Reset + Delete
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .pt(px(10.0))
                .border_t_1()
                .border_color(move || state.palette().border_subtle)
                .child(
                    text_field(
                        state,
                        move || draft.get().name,
                        move || state.t("theme_name_placeholder").to_string(),
                        move |v| {
                            draft.update(|d| {
                                d.name = v.to_string();
                                d.name_en = v.to_string();
                            });
                        },
                    )
                    .w(px(260.0)),
                )
                .child(
                    view()
                        .flex_row()
                        .gap(px(8.0))
                        .child(when(
                            move || !draft.get().id.is_empty(),
                            move || {
                                danger_btn(state, move || state.t("delete"), move || {
                                    let id = draft.get_untracked().id;
                                    state.delete_custom_theme(id);
                                    draft.update(|d| d.id.clear());
                                })
                            },
                        ))
                        .child(ghost_btn(state, move || state.t("reset"), move || {
                            let mut base = ColorTheme::builtin_themes()[0].clone();
                            base.id.clear();
                            base.builtin = false;
                            base.name.clear();
                            base.name_en.clear();
                            draft.set(base.clone());
                            hex_input.set(slot_hex(&base, active_slot.get_untracked()));
                            state.preview_theme.set(None);
                        }))
                        .child(primary_btn(
                            state,
                            move || state.t("theme_save_btn"),
                            move || {
                                let mut theme = draft.get_untracked().normalized();
                                theme.favorite = true;
                                state.save_custom_theme(theme);
                            },
                        )),
                ),
        )
}

fn rgb_channel_controls(
    state: AppState,
    draft: Signal<ColorTheme>,
    active_slot: Signal<ThemeColorSlot>,
    hex_input: Signal<String>,
) -> View {
    let channel = |label: &'static str, idx: usize| {
        let adjust = move |delta: i16| {
            let slot = active_slot.get_untracked();
            let cur = slot_hex(&draft.get_untracked(), slot);
            let (mut r, mut g, mut b) = ColorTheme::parse_rgb(&cur);
            match idx {
                0 => r = (r as i16 + delta).clamp(0, 255) as u8,
                1 => g = (g as i16 + delta).clamp(0, 255) as u8,
                _ => b = (b as i16 + delta).clamp(0, 255) as u8,
            }
            let next = ColorTheme::rgb_to_hex(r, g, b);
            draft.update(|d| set_slot_hex(d, slot, next.clone()));
            hex_input.set(next);
            if state.preview_theme.get_untracked().is_some() {
                state.preview_theme.set(Some(draft.get_untracked().normalized()));
            }
        };
        view()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .px(px(6.0))
            .py(px(4.0))
            .rounded(px(8.0))
            .bg(move || state.palette().field)
            .child(
                text(label)
                    .text_size(px(11.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(move || state.palette().text_muted),
            )
            .child(icon_btn(state, icons::CHEVRON_LEFT, 12.0, false, move || {
                adjust(-12)
            }))
            .child(
                text(move || {
                    let cur = slot_hex(&draft.get(), active_slot.get());
                    let (r, g, b) = ColorTheme::parse_rgb(&cur);
                    let v = match idx {
                        0 => r,
                        1 => g,
                        _ => b,
                    };
                    format!("{v:3}")
                })
                .w(px(26.0))
                .text_center()
                .font_family(MONO_FONT_FAMILY)
                .text_size(px(11.5))
                .text_color(move || state.palette().text),
            )
            .child(icon_btn(
                state,
                icons::CHEVRON_RIGHT,
                12.0,
                false,
                move || adjust(12),
            ))
    };

    view()
        .flex_row()
        .gap(px(6.0))
        .child(channel("R", 0))
        .child(channel("G", 1))
        .child(channel("B", 2))
}
