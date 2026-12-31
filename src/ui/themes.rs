//! Chinese Traditional Color Themes Gallery (12 curated themes) & Custom Theme Studio
//! ("Editorial Split Atelier" — Option A): interactive live book specimen on the left,
//! grouped 8-slot selector with live swatch dots, 6×2 Chinese traditional color specimen wall,
//! and native GPU-gradient HSL sliders with compact Hex input on the right.

use nsh_base::{SliderValue, slider};
use nsh_core::LineHeight;
use nsh_core::element::input;
use nsh_core::prelude::*;
use readwise_core::settings::ReaderFont;
use readwise_core::themes::{ColorTheme, ThemeColorSlot, swatches_for_slot};

use crate::icons::{self, icon};
use crate::palette::{
    MONO_FONT_FAMILY, hex_to_hsla, hex_to_hsla_alpha, is_m3_mobile, reader_font_family, rgba_f32,
};
use crate::state::AppState;
use crate::ui::components::{
    card_box, danger_btn, ghost_btn, pill_chip, primary_btn, text_field,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ThemeTab {
    All,
    Builtin,
    Favorites,
    Custom,
}

const ALL_SLOTS: [ThemeColorSlot; 8] = [
    ThemeColorSlot::Surface,
    ThemeColorSlot::Text,
    ThemeColorSlot::Accent,
    ThemeColorSlot::Gloss,
    ThemeColorSlot::GlossBg,
    ThemeColorSlot::WordColor,
    ThemeColorSlot::Highlight,
    ThemeColorSlot::Selection,
];

fn slot_slug(slot: ThemeColorSlot) -> &'static str {
    match slot {
        ThemeColorSlot::Surface => "surface",
        ThemeColorSlot::Text => "text",
        ThemeColorSlot::Accent => "accent",
        ThemeColorSlot::Gloss => "gloss",
        ThemeColorSlot::GlossBg => "gloss-bg",
        ThemeColorSlot::WordColor => "word-color",
        ThemeColorSlot::Highlight => "highlight",
        ThemeColorSlot::Selection => "selection",
    }
}

fn slot_i18n_key(slot: ThemeColorSlot) -> &'static str {
    match slot {
        ThemeColorSlot::Surface => "theme_target_surface",
        ThemeColorSlot::Text => "theme_target_text",
        ThemeColorSlot::Accent => "theme_target_accent",
        ThemeColorSlot::Gloss => "theme_target_gloss",
        ThemeColorSlot::GlossBg => "theme_target_gloss_bg",
        ThemeColorSlot::WordColor => "theme_target_word_color",
        ThemeColorSlot::Highlight => "theme_target_hl",
        ThemeColorSlot::Selection => "theme_target_sel",
    }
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

/// Effective visible color for any slot (optional slots fall back to paper/ink so swatches
/// and HSL sliders always start from a meaningful color).
pub(crate) fn effective_slot_hex(theme: &ColorTheme, slot: ThemeColorSlot) -> String {
    let raw = slot_hex(theme, slot);
    if !raw.is_empty() {
        return raw;
    }
    match slot {
        ThemeColorSlot::GlossBg => theme.surface.clone(),
        ThemeColorSlot::WordColor => theme.text.clone(),
        _ => raw,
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

/// Convert sRGB `[0..255]` into `(hue_deg 0..360, sat_pct 0..100, light_pct 0..100)`.
pub(crate) fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d <= 1e-6 {
        return (0.0, 0.0, l * 100.0);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let mut h = if (max - rf).abs() <= 1e-6 {
        (gf - bf) / d + if gf < bf { 6.0 } else { 0.0 }
    } else if (max - gf).abs() <= 1e-6 {
        (bf - rf) / d + 2.0
    } else {
        (rf - gf) / d + 4.0
    };
    h *= 60.0;
    if h >= 360.0 {
        h -= 360.0;
    }
    (h.clamp(0.0, 360.0), (s * 100.0).clamp(0.0, 100.0), (l * 100.0).clamp(0.0, 100.0))
}

/// Convert `(hue_deg 0..360, sat_pct 0..100, light_pct 0..100)` into sRGB `[0..255]`.
pub(crate) fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let h = ((h % 360.0) + 360.0) % 360.0;
    let s = (s / 100.0).clamp(0.0, 1.0);
    let l = (l / 100.0).clamp(0.0, 1.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
    let m = l - c * 0.5;
    let (r1, g1, b1) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let to_u8 = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    (to_u8(r1), to_u8(g1), to_u8(b1))
}

fn hsla_from_hsl(h: f32, s: f32, l: f32) -> Hsla {
    let (r, g, b) = hsl_to_rgb(h, s, l);
    rgba_f32(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0)
}

fn sync_hsl_memory(hex: &str, hue_mem: Signal<f32>, sat_mem: Signal<f32>) {
    let (r, g, b) = ColorTheme::parse_rgb(hex);
    let (h, s, l) = rgb_to_hsl(r, g, b);
    if l > 1.0 && l < 99.0 {
        sat_mem.set(s);
        if s > 0.5 {
            hue_mem.set(h);
        }
    }
}

pub fn themes_page(state: AppState) -> AnyElement {
    let tab = signal(ThemeTab::All);
    let initial_draft = {
        let mut base = state.active_theme.get_untracked();
        base.id = String::new();
        base.builtin = false;
        base.favorite = true;
        base.name = String::new();
        base.name_en = String::new();
        base
    };
    let (init_h, init_s, _) = {
        let (r, g, b) = ColorTheme::parse_rgb(&initial_draft.surface);
        rgb_to_hsl(r, g, b)
    };
    let draft = signal(initial_draft.clone());
    let active_slot = signal(ThemeColorSlot::Surface);
    let hex_input = signal(initial_draft.surface);
    let hue_mem = signal(init_h);
    let sat_mem = signal(init_s);

    let select_slot = move |slot: ThemeColorSlot| {
        active_slot.set(slot);
        let d = draft.get_untracked();
        hex_input.set(slot_hex(&d, slot));
        let eff = effective_slot_hex(&d, slot);
        sync_hsl_memory(&eff, hue_mem, sat_mem);
    };

    let apply_hex_to_slot = move |raw: &str| {
        let slot = active_slot.get_untracked();
        if let Some(norm) = ColorTheme::normalize_hex(raw) {
            draft.update(|d| set_slot_hex(d, slot, norm.clone()));
            hex_input.set(norm.clone());
            sync_hsl_memory(&norm, hue_mem, sat_mem);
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
                                move || {
                                    state.preview_theme.set(None);
                                    tab.set(ThemeTab::Custom);
                                },
                            )),
                    ),
                ),
        )
        .child(
            scroll().flex_1().child(
                view()
                    .p(move || px(if m3.get() { 16.0 } else { 28.0 }))
                    .gap(px(20.0))
                    // Gallery cards grid (omitted cleanly when Custom tab has no saved custom themes yet)
                    .child(when(
                        move || {
                            if tab.get() == ThemeTab::Custom {
                                state.all_themes.get().iter().any(|t| !t.builtin)
                            } else {
                                true
                            }
                        },
                        move || {
                            dynamic(move || {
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
                                        .py(px(16.0))
                                        .child(
                                            text(move || {
                                                if state.is_english() {
                                                    "No favorite themes yet. Tap the star icon on any theme card to pin it here."
                                                } else {
                                                    "暂未收藏主题，点击任意主题卡片右上角星标即可收藏。"
                                                }
                                            })
                                            .text_size(px(13.5))
                                            .text_color(move || state.palette().text_muted),
                                        )
                                        .into_element();
                                }

                                let cards_grid = view()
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
                                            hue_mem,
                                            sat_mem,
                                        )
                                    }));

                                if cur_tab == ThemeTab::Custom {
                                    view()
                                        .gap(px(10.0))
                                        .child(
                                            text(move || {
                                                if state.is_english() {
                                                    "My Custom Themes"
                                                } else {
                                                    "我的自定义主题"
                                                }
                                            })
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(move || state.palette().text_muted),
                                        )
                                        .child(cards_grid)
                                        .into_element()
                                } else {
                                    cards_grid.into_element()
                                }
                            })
                        },
                    ))
                    // Custom Theme Studio — Option A (Editorial Split Atelier)
                    .child(when(
                        move || tab.get() == ThemeTab::Custom,
                        move || {
                            custom_theme_studio(
                                state,
                                draft,
                                active_slot,
                                hex_input,
                                hue_mem,
                                sat_mem,
                                select_slot,
                                apply_hex_to_slot,
                            )
                        },
                    )),
            ),
        )
        .into_element()
}

#[allow(clippy::too_many_arguments)]
fn theme_specimen_card(
    state: AppState,
    theme: ColorTheme,
    active_id: &str,
    show_edit: bool,
    draft: Signal<ColorTheme>,
    active_slot: Signal<ThemeColorSlot>,
    hex_input: Signal<String>,
    hue_mem: Signal<f32>,
    sat_mem: Signal<f32>,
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
                                let eff = effective_slot_hex(&edit_t, slot);
                                sync_hsl_memory(&eff, hue_mem, sat_mem);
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

#[allow(clippy::too_many_arguments)]
fn custom_theme_studio(
    state: AppState,
    draft: Signal<ColorTheme>,
    active_slot: Signal<ThemeColorSlot>,
    hex_input: Signal<String>,
    hue_mem: Signal<f32>,
    sat_mem: Signal<f32>,
    select_slot: impl Fn(ThemeColorSlot) + Copy + 'static,
    apply_hex: impl Fn(&str) + Copy + 'static,
) -> View {
    let is_split = computed(|| window().width >= px(900.0) && !is_m3_mobile());
    let is_compact = computed(|| window().width < px(640.0) || is_m3_mobile());

    card_box(state)
        .test_id("custom-theme-studio")
        .p(move || px(if is_m3_mobile() { 16.0 } else { 24.0 }))
        .rounded(px(18.0))
        .shadow_sm()
        .gap(px(20.0))
        // Clean Studio Header (no redundant live-preview button)
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    view()
                        .gap(px(3.0))
                        .child(
                            text(move || state.t("themes_customizer_heading"))
                                .text_size(px(18.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(move || state.palette().text),
                        )
                        .child(
                            text(move || {
                                if state.is_english() {
                                    "Click any element in the specimen page to select its color slot."
                                } else {
                                    "点击左侧书页任意元素即可切换部位，右侧配色实时生效。"
                                }
                            })
                            .text_size(px(12.5))
                            .text_color(move || state.palette().text_muted),
                        ),
                )
                .child(when(
                    move || !draft.get().id.is_empty(),
                    move || {
                        view()
                            .px(px(10.0))
                            .py(px(4.0))
                            .rounded(px(999.0))
                            .bg(move || state.palette().accent_soft)
                            .child(
                                text(move || {
                                    let name = draft.get().name;
                                    if state.is_english() {
                                        format!("Editing: {name}")
                                    } else {
                                        format!("正在编辑：{name}")
                                    }
                                })
                                .text_size(px(11.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || state.palette().accent),
                            )
                    },
                )),
        )
        // Option A: Responsive 2-Column Split Atelier (left specimen / right palette controls)
        .child(dynamic(move || {
            let split = is_split.get();
            let preview_col = book_specimen_preview(state, draft, active_slot, select_slot);
            let controls_col = view()
                .gap(px(16.0))
                .child(slot_groups_panel(state, draft, active_slot, select_slot))
                .child(traditional_swatch_wall(
                    state,
                    draft,
                    active_slot,
                    is_compact,
                    apply_hex,
                ))
                .child(hsl_tuning_panel(
                    state,
                    draft,
                    active_slot,
                    hex_input,
                    hue_mem,
                    sat_mem,
                    apply_hex,
                ));

            if split {
                view()
                    .w_full()
                    .flex_row()
                    .items_start()
                    .gap(px(24.0))
                    .child(preview_col.flex_1().min_w(px(0.0)))
                    .child(controls_col.flex_1().flex_grow(1.14).min_w(px(0.0)))
                    .into_element()
            } else {
                view()
                    .w_full()
                    .gap(px(18.0))
                    .child(preview_col.w_full())
                    .child(controls_col.w_full())
                    .into_element()
            }
        }))
        // Bottom Save Bar
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .pt(px(16.0))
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
                    .w(move || {
                        if is_m3_mobile() {
                            px((window().width.0 - 64.0).max(200.0))
                        } else {
                            px(280.0)
                        }
                    }),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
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
                            base.favorite = true;
                            base.name.clear();
                            base.name_en.clear();
                            let slot = active_slot.get_untracked();
                            let eff = effective_slot_hex(&base, slot);
                            hex_input.set(slot_hex(&base, slot));
                            sync_hsl_memory(&eff, hue_mem, sat_mem);
                            draft.set(base);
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

/// Left Column: Interactive Book Page Specimen (fine-grained reactive — zero subtree teardown
/// while dragging HSL sliders; clicking any element directly targets its color slot).
fn book_specimen_preview(
    state: AppState,
    draft: Signal<ColorTheme>,
    active_slot: Signal<ThemeColorSlot>,
    select_slot: impl Fn(ThemeColorSlot) + Copy + 'static,
) -> View {
    let book_serif = reader_font_family(ReaderFont::Original);

    let ruby_pair = move |word: &'static str, gloss_label: &'static str, first: bool| {
        let gloss_box = view()
            .px(px(4.0))
            .py(px(1.0))
            .mb(px(2.0))
            .rounded(px(4.0))
            .bg(move || {
                draft
                    .get()
                    .gloss_bg_rgba()
                    .map(|(r, g, b, a)| rgba_f32(r, g, b, a))
                    .unwrap_or(transparent_black())
            })
            .border_1()
            .border_color(move || {
                if matches!(
                    active_slot.get(),
                    ThemeColorSlot::Gloss | ThemeColorSlot::GlossBg
                ) {
                    hex_to_hsla(&draft.get().accent).opacity(0.55)
                } else {
                    transparent_black()
                }
            })
            .cursor(Cursor::Pointer)
            .on_press(move || select_slot(ThemeColorSlot::Gloss))
            .child(
                text(gloss_label)
                    .text_size(px(10.0))
                    .line_height(LineHeight::Multiple(1.15))
                    .text_color(move || hex_to_hsla(&draft.get().gloss)),
            );

        let gloss_box = if first {
            gloss_box.test_id("preview-token-gloss")
        } else {
            gloss_box
        };

        let word_box = view()
            .px(px(2.0))
            .rounded(px(3.0))
            .border_b_1()
            .border_color(move || {
                if active_slot.get() == ThemeColorSlot::WordColor {
                    hex_to_hsla(&draft.get().accent).opacity(0.7)
                } else {
                    transparent_black()
                }
            })
            .cursor(Cursor::Pointer)
            .on_press(move || select_slot(ThemeColorSlot::WordColor))
            .child(
                text(word)
                    .font_family(book_serif)
                    .text_size(px(16.0))
                    .text_color(move || {
                        let d = draft.get();
                        d.word_color_rgb()
                            .map(|(r, g, b)| rgba_f32(r, g, b, 1.0))
                            .unwrap_or_else(|| hex_to_hsla(&d.text))
                    }),
            );

        let word_box = if first {
            word_box.test_id("preview-token-word")
        } else {
            word_box
        };

        view()
            .align_text_bottom()
            .items_center()
            .px(px(2.0))
            .child(gloss_box)
            .child(word_box)
    };

    view()
        .test_id("theme-studio-preview")
        .p(px(24.0))
        .rounded(px(16.0))
        .bg(move || hex_to_hsla(&draft.get().surface))
        .border(move || {
            px(if active_slot.get() == ThemeColorSlot::Surface {
                1.5
            } else {
                1.0
            })
        })
        .border_color(move || {
            let d = draft.get();
            if active_slot.get() == ThemeColorSlot::Surface {
                hex_to_hsla(&d.accent).opacity(0.6)
            } else {
                hex_to_hsla(&d.text).opacity(0.14)
            }
        })
        .shadow_sm()
        .gap(px(14.0))
        .cursor(Cursor::Pointer)
        .on_press(move || select_slot(ThemeColorSlot::Surface))
        // Chapter Eyebrow (Accent) + Click hint (NO raw hex codes!)
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    view()
                        .test_id("preview-token-accent")
                        .px(px(4.0))
                        .py(px(2.0))
                        .rounded(px(5.0))
                        .border_1()
                        .border_color(move || {
                            if active_slot.get() == ThemeColorSlot::Accent {
                                hex_to_hsla(&draft.get().accent).opacity(0.55)
                            } else {
                                transparent_black()
                            }
                        })
                        .cursor(Cursor::Pointer)
                        .on_press(move || select_slot(ThemeColorSlot::Accent))
                        .child(
                            text(move || {
                                if state.is_english() {
                                    "CHAPTER IV · LIVE SPECIMEN"
                                } else {
                                    "CHAPTER IV · 实时阅读样张"
                                }
                            })
                            .text_size(px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(move || hex_to_hsla(&draft.get().accent)),
                        ),
                )
                .child(
                    text(move || {
                        if state.is_english() {
                            "Click to pick slot"
                        } else {
                            "点选元素切部位"
                        }
                    })
                    .text_size(px(11.0))
                    .text_color(move || hex_to_hsla(&draft.get().text).opacity(0.52)),
                ),
        )
        // Chapter Title (Text)
        .child(
            view()
                .test_id("preview-token-text")
                .cursor(Cursor::Pointer)
                .on_press(move || select_slot(ThemeColorSlot::Text))
                .child(
                    text("The Quiet Architecture of Craft")
                        .font_family(book_serif)
                        .text_size(px(18.5))
                        .font_weight(FontWeight::BOLD)
                        .line_height(LineHeight::Multiple(1.35))
                        .text_color(move || hex_to_hsla(&draft.get().text)),
                ),
        )
        // Interactive Book Prose with baseline-aligned Ruby Glosses, Highlight & Selection
        .child(
            view()
                .gap(px(10.0))
                .cursor(Cursor::Pointer)
                .on_press(move || select_slot(ThemeColorSlot::Text))
                .child(
                    text("The ")
                        .font_family(book_serif)
                        .text_size(px(16.0))
                        .line_height(LineHeight::Multiple(2.05))
                        .text_color(move || hex_to_hsla(&draft.get().text))
                        .child(ruby_pair("taciturn", "沉默寡言的", true))
                        .child(" keeper gazed at the ")
                        .child(
                            view()
                                .test_id("preview-token-highlight")
                                .align_text_bottom()
                                .px(px(5.0))
                                .rounded(px(4.0))
                                .bg(move || hex_to_hsla_alpha(&draft.get().highlight, 0.45))
                                .border_b_1()
                                .border_color(move || {
                                    if active_slot.get() == ThemeColorSlot::Highlight {
                                        hex_to_hsla(&draft.get().accent).opacity(0.75)
                                    } else {
                                        transparent_black()
                                    }
                                })
                                .cursor(Cursor::Pointer)
                                .on_press(move || select_slot(ThemeColorSlot::Highlight))
                                .child(
                                    text("luminous horizon")
                                        .font_family(book_serif)
                                        .text_size(px(16.0))
                                        .text_color(move || hex_to_hsla(&draft.get().text)),
                                ),
                        )
                        .child(" with quiet ")
                        .child(ruby_pair("resilience", "韧性", false))
                        .child(" and ")
                        .child(
                            view()
                                .test_id("preview-token-selection")
                                .align_text_bottom()
                                .px(px(5.0))
                                .rounded(px(4.0))
                                .bg(move || hex_to_hsla_alpha(&draft.get().selection, 0.34))
                                .border_b_1()
                                .border_color(move || {
                                    if active_slot.get() == ThemeColorSlot::Selection {
                                        hex_to_hsla(&draft.get().accent).opacity(0.75)
                                    } else {
                                        transparent_black()
                                    }
                                })
                                .cursor(Cursor::Pointer)
                                .on_press(move || select_slot(ThemeColorSlot::Selection))
                                .child(
                                    text("calm selection")
                                        .font_family(book_serif)
                                        .text_size(px(16.0))
                                        .text_color(move || hex_to_hsla(&draft.get().text)),
                                ),
                        )
                        .child("."),
                )
                .child(
                    text("Good typography disappears when paper, ink, and marginalia rest in quiet proportion.")
                        .font_family(book_serif)
                        .text_size(px(15.0))
                        .line_height(LineHeight::Multiple(1.75))
                        .text_color(move || hex_to_hsla(&draft.get().text).opacity(0.84)),
                ),
        )
        // Bottom Hairline Harmony Bar: 8 clickable swatch squares + Accent pill badge
        .child(
            view()
                .mt(px(4.0))
                .pt(px(12.0))
                .border_t_1()
                .border_color(move || hex_to_hsla(&draft.get().text).opacity(0.14))
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .children(ALL_SLOTS.into_iter().map(move |slot| {
                            let tid = format!("harmony-dot-{}", slot_slug(slot));
                            view()
                                .test_id(&tid)
                                .p(px(2.0))
                                .rounded(px(7.0))
                                .border(move || {
                                    px(if active_slot.get() == slot { 1.5 } else { 0.0 })
                                })
                                .border_color(move || hex_to_hsla(&draft.get().accent))
                                .cursor(Cursor::Pointer)
                                .on_press(move || select_slot(slot))
                                .child(
                                    view()
                                        .w(px(18.0))
                                        .h(px(18.0))
                                        .rounded(px(5.0))
                                        .bg(move || {
                                            hex_to_hsla(&effective_slot_hex(&draft.get(), slot))
                                        })
                                        .border_1()
                                        .border_color(move || {
                                            hex_to_hsla(&draft.get().text).opacity(0.18)
                                        }),
                                )
                        })),
                )
                .child(
                    view()
                        .test_id("preview-accent-pill")
                        .px(px(11.0))
                        .py(px(4.0))
                        .rounded(px(999.0))
                        .bg(move || hex_to_hsla(&draft.get().accent))
                        .cursor(Cursor::Pointer)
                        .on_press(move || select_slot(ThemeColorSlot::Accent))
                        .child(
                            text(move || {
                                if state.is_english() {
                                    "Accent"
                                } else {
                                    "当前强调主色"
                                }
                            })
                            .text_size(px(11.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(move || {
                                if ColorTheme::is_dark_hex(&draft.get().accent) {
                                    rgb(0xFFFFFF)
                                } else {
                                    rgb(0x1E1815)
                                }
                            }),
                        ),
                ),
        )
}

/// Right Column · Section 1: Grouped 8-Slot Selector with Live Swatch Dots.
fn slot_groups_panel(
    state: AppState,
    draft: Signal<ColorTheme>,
    active_slot: Signal<ThemeColorSlot>,
    select_slot: impl Fn(ThemeColorSlot) + Copy + 'static,
) -> View {
    let groups: &[(&'static str, &'static str, &[ThemeColorSlot])] = &[
        (
            "基础",
            "Base",
            &[
                ThemeColorSlot::Surface,
                ThemeColorSlot::Text,
                ThemeColorSlot::Accent,
            ],
        ),
        (
            "注音",
            "Gloss",
            &[
                ThemeColorSlot::Gloss,
                ThemeColorSlot::GlossBg,
                ThemeColorSlot::WordColor,
            ],
        ),
        (
            "标记",
            "Marks",
            &[ThemeColorSlot::Highlight, ThemeColorSlot::Selection],
        ),
    ];

    view()
        .gap(px(9.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(move || {
                        if state.is_english() {
                            "Color Slot"
                        } else {
                            "选择调色部位"
                        }
                    })
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || state.palette().text_muted),
                )
                .child(
                    text(move || {
                        let key = slot_i18n_key(active_slot.get());
                        let label = state.t(key);
                        if state.is_english() {
                            format!("Active: {label}")
                        } else {
                            format!("当前：{label}")
                        }
                    })
                    .text_size(px(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(move || state.palette().accent),
                ),
        )
        .children(groups.iter().map(move |&(zh_group, en_group, slots)| {
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    text(move || if state.is_english() { en_group } else { zh_group })
                        .w(px(34.0))
                        .flex_shrink_0()
                        .text_size(px(11.0))
                        .text_color(move || state.palette().text_subtle),
                )
                .child(
                    view()
                        .flex_1()
                        .flex_row()
                        .flex_wrap()
                        .gap(px(7.0))
                        .children(slots.iter().copied().map(move |slot| {
                            let tid = format!("theme-slot-{}", slot_slug(slot));
                            let key = slot_i18n_key(slot);
                            view()
                                .test_id(&tid)
                                .flex_row()
                                .items_center()
                                .gap(px(7.0))
                                .h(px(30.0))
                                .pl(px(8.0))
                                .pr(px(11.0))
                                .rounded(px(999.0))
                                .bg(move || {
                                    let p = state.palette();
                                    if active_slot.get() == slot {
                                        p.accent_soft
                                    } else {
                                        p.card
                                    }
                                })
                                .border_1()
                                .border_color(move || {
                                    let p = state.palette();
                                    if active_slot.get() == slot {
                                        p.accent
                                    } else {
                                        p.border
                                    }
                                })
                                .cursor(Cursor::Pointer)
                                .on_press(move || select_slot(slot))
                                .child(
                                    view()
                                        .w(px(14.0))
                                        .h(px(14.0))
                                        .rounded(px(999.0))
                                        .bg(move || {
                                            hex_to_hsla(&effective_slot_hex(&draft.get(), slot))
                                        })
                                        .border_1()
                                        .border_color(move || {
                                            state.palette().text.opacity(0.22)
                                        }),
                                )
                                .child(
                                    text(move || state.t(key))
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(move || {
                                            let p = state.palette();
                                            if active_slot.get() == slot {
                                                p.accent
                                            } else {
                                                p.text
                                            }
                                        }),
                                )
                        })),
                )
        }))
}

/// Right Column · Section 2: 6×2 (desktop) / 4×3 (mobile) Chinese Traditional Color Specimen Wall.
fn traditional_swatch_wall(
    state: AppState,
    draft: Signal<ColorTheme>,
    active_slot: Signal<ThemeColorSlot>,
    is_compact: Memo<bool>,
    apply_hex: impl Fn(&str) + Copy + 'static,
) -> View {
    view()
        .gap(px(8.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(move || {
                        if state.is_english() {
                            "Traditional Chinese Swatches"
                        } else {
                            "中国传统色票"
                        }
                    })
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || state.palette().text_muted),
                )
                .child(
                    text(move || {
                        if state.is_english() {
                            "Tap to apply"
                        } else {
                            "点选即上色"
                        }
                    })
                    .text_size(px(11.0))
                    .text_color(move || state.palette().text_subtle),
                ),
        )
        // Only rebuilds when active_slot or compact breakpoint changes (NOT during slider drags)
        .child(dynamic(move || {
            let slot = active_slot.get();
            let cols = if is_compact.get() { 4 } else { 6 };
            let en = state.is_english();
            let swatches = swatches_for_slot(slot);

            view().gap(px(8.0)).children(
                swatches
                    .chunks(cols)
                    .enumerate()
                    .map(move |(row_idx, row)| {
                        view().w_full().flex_row().gap(px(8.0)).children(
                            row.iter()
                                .enumerate()
                                .map(move |(col_idx, &(zh, en_name, hex))| {
                                    let idx = row_idx * cols + col_idx;
                                    let tid = format!("trad-swatch-{idx}");
                                    let c = hex_to_hsla(hex);
                                    view()
                                        .test_id(&tid)
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .p(px(4.0))
                                        .pb(px(6.0))
                                        .rounded(px(10.0))
                                        .bg(move || state.palette().card)
                                        .border(move || {
                                            let cur = effective_slot_hex(&draft.get(), slot);
                                            px(if cur.eq_ignore_ascii_case(hex) {
                                                1.5
                                            } else {
                                                1.0
                                            })
                                        })
                                        .border_color(move || {
                                            let cur = effective_slot_hex(&draft.get(), slot);
                                            if cur.eq_ignore_ascii_case(hex) {
                                                state.palette().accent
                                            } else {
                                                state.palette().border_subtle
                                            }
                                        })
                                        .items_center()
                                        .gap(px(5.0))
                                        .cursor(Cursor::Pointer)
                                        .hover(|s| s.opacity(0.92))
                                        .on_press(move || apply_hex(hex))
                                        .child(
                                            view()
                                                .w_full()
                                                .h(px(24.0))
                                                .rounded(px(7.0))
                                                .bg(c)
                                                .border_1()
                                                .border_color(black().opacity(0.08)),
                                        )
                                        .child(
                                            text(if en { en_name } else { zh })
                                                .text_size(px(11.0))
                                                .text_center()
                                                .text_color(move || state.palette().text_muted),
                                        )
                                }),
                        )
                    }),
            )
        }))
}

/// Right Column · Section 3: Intuitive Native GPU-Gradient HSL Sliders + Compact Hex Input Pill.
#[allow(clippy::too_many_arguments)]
fn hsl_tuning_panel(
    state: AppState,
    draft: Signal<ColorTheme>,
    active_slot: Signal<ThemeColorSlot>,
    hex_input: Signal<String>,
    hue_mem: Signal<f32>,
    sat_mem: Signal<f32>,
    apply_hex: impl Fn(&str) + Copy + 'static,
) -> View {
    let read_hsl = move || -> (f32, f32, f32) {
        let eff = effective_slot_hex(&draft.get(), active_slot.get());
        let (r, g, b) = ColorTheme::parse_rgb(&eff);
        let (h_raw, s_raw, l) = rgb_to_hsl(r, g, b);
        let s = if l <= 1.0 || l >= 99.0 {
            sat_mem.get()
        } else {
            s_raw
        };
        let h = if s <= 0.5 || l <= 1.0 || l >= 99.0 {
            hue_mem.get()
        } else {
            h_raw
        };
        (h, s, l)
    };

    let apply_hsl = move |h: f32, s: f32, l: f32| {
        let slot = active_slot.get_untracked();
        let (r, g, b) = hsl_to_rgb(h, s, l);
        let next = ColorTheme::rgb_to_hex(r, g, b);
        draft.update(|d| set_slot_hex(d, slot, next.clone()));
        hex_input.set(next);
    };

    // Rainbow 6-segment Hue gradient track
    let hue_track = {
        let stops: [(u32, u32); 6] = [
            (0xFF0000, 0xFFFF00),
            (0xFFFF00, 0x00FF00),
            (0x00FF00, 0x00FFFF),
            (0x00FFFF, 0x0000FF),
            (0x0000FF, 0xFF00FF),
            (0xFF00FF, 0xFF0000),
        ];
        view()
            .w_full()
            .h_full()
            .flex_row()
            .children(stops.into_iter().map(|(from_c, to_c)| {
                view()
                    .flex_1()
                    .h_full()
                    .bg_linear_to_r()
                    .gradient_from(rgb(from_c))
                    .gradient_to(rgb(to_c))
            }))
    };

    // Dynamic Saturation gradient track: hsl(h, 0%, l) -> hsl(h, 100%, l)
    let sat_track = view()
        .w_full()
        .h_full()
        .bg_linear_to_r()
        .gradient_from(move || {
            let (h, _, l) = read_hsl();
            hsla_from_hsl(h, 0.0, l.clamp(8.0, 92.0))
        })
        .gradient_to(move || {
            let (h, _, l) = read_hsl();
            hsla_from_hsl(h, 100.0, l.clamp(8.0, 92.0))
        });

    // Dynamic Lightness gradient track: #000000 -> hsl(h, s, 50%) -> #FFFFFF
    let light_track = view()
        .w_full()
        .h_full()
        .bg_linear_to_r()
        .gradient_from(rgb(0x000000))
        .gradient_via(move || {
            let (h, s, _) = read_hsl();
            hsla_from_hsl(h, s, 50.0)
        })
        .gradient_to(rgb(0xFFFFFF));

    view()
        .gap(px(8.0))
        // Header row + optional "Restore default" button for GlossBg / WordColor
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(move || {
                        if state.is_english() {
                            "Fine-Tune"
                        } else {
                            "直觉微调"
                        }
                    })
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || state.palette().text_muted),
                )
                .child(when(
                    move || {
                        matches!(
                            active_slot.get(),
                            ThemeColorSlot::GlossBg | ThemeColorSlot::WordColor
                        )
                    },
                    move || {
                        view()
                            .test_id("theme-slot-clear")
                            .px(px(8.0))
                            .py(px(2.0))
                            .rounded(px(6.0))
                            .cursor(Cursor::Pointer)
                            .hover(|s| s.opacity(0.8))
                            .on_press(move || {
                                let slot = active_slot.get_untracked();
                                draft.update(|d| set_slot_hex(d, slot, String::new()));
                                hex_input.set(String::new());
                                let eff = effective_slot_hex(&draft.get_untracked(), slot);
                                sync_hsl_memory(&eff, hue_mem, sat_mem);
                            })
                            .child(
                                text(move || {
                                    if state.is_english() {
                                        "Follow body default"
                                    } else {
                                        "恢复随正文默认"
                                    }
                                })
                                .text_size(px(11.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || state.palette().accent),
                            )
                    },
                )),
        )
        // Recessed tonal slider card
        .child(
            view()
                .p(px(14.0))
                .rounded(px(14.0))
                .bg(move || state.palette().field)
                .border_1()
                .border_color(move || state.palette().border_subtle)
                .gap(px(8.0))
                // Hue
                .child(hsl_gradient_slider_row(
                    state,
                    move || if state.is_english() { "Hue" } else { "色相" },
                    "hsl-slider-h",
                    0.0,
                    360.0,
                    move || read_hsl().0 as f64,
                    move || format!("{}°", read_hsl().0.round() as i32),
                    hue_track,
                    move |val| {
                        let new_h = (val as f32).clamp(0.0, 360.0);
                        hue_mem.set(new_h);
                        let eff =
                            effective_slot_hex(&draft.get_untracked(), active_slot.get_untracked());
                        let (r, g, b) = ColorTheme::parse_rgb(&eff);
                        let (_, s_raw, l) = rgb_to_hsl(r, g, b);
                        let s = if l <= 1.0 || l >= 99.0 {
                            sat_mem.get_untracked()
                        } else {
                            s_raw
                        };
                        apply_hsl(new_h, s, l);
                    },
                ))
                // Saturation
                .child(hsl_gradient_slider_row(
                    state,
                    move || if state.is_english() { "Sat" } else { "饱和" },
                    "hsl-slider-s",
                    0.0,
                    100.0,
                    move || read_hsl().1 as f64,
                    move || format!("{}%", read_hsl().1.round() as i32),
                    sat_track,
                    move |val| {
                        let new_s = (val as f32).clamp(0.0, 100.0);
                        sat_mem.set(new_s);
                        let eff =
                            effective_slot_hex(&draft.get_untracked(), active_slot.get_untracked());
                        let (r, g, b) = ColorTheme::parse_rgb(&eff);
                        let (h_raw, s_raw, l) = rgb_to_hsl(r, g, b);
                        let h = if s_raw <= 0.5 || l <= 1.0 || l >= 99.0 {
                            hue_mem.get_untracked()
                        } else {
                            h_raw
                        };
                        apply_hsl(h, new_s, l);
                    },
                ))
                // Lightness
                .child(hsl_gradient_slider_row(
                    state,
                    move || if state.is_english() { "Light" } else { "明度" },
                    "hsl-slider-l",
                    0.0,
                    100.0,
                    move || read_hsl().2 as f64,
                    move || format!("{}%", read_hsl().2.round() as i32),
                    light_track,
                    move |val| {
                        let new_l = (val as f32).clamp(0.0, 100.0);
                        let eff =
                            effective_slot_hex(&draft.get_untracked(), active_slot.get_untracked());
                        let (r, g, b) = ColorTheme::parse_rgb(&eff);
                        let (h_raw, s_raw, old_l) = rgb_to_hsl(r, g, b);
                        let s = if old_l <= 1.0 || old_l >= 99.0 {
                            sat_mem.get_untracked()
                        } else {
                            s_raw
                        };
                        let h = if s <= 0.5 || old_l <= 1.0 || old_l >= 99.0 {
                            hue_mem.get_untracked()
                        } else {
                            h_raw
                        };
                        apply_hsl(h, s, new_l);
                    },
                ))
                // Bottom compact #HEX micro-input pill + calm hint
                .child(
                    view()
                        .pt(px(4.0))
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .pl(px(6.0))
                                .pr(px(10.0))
                                .py(px(4.0))
                                .rounded(px(9.0))
                                .bg(move || state.palette().card)
                                .border_1()
                                .border_color(move || state.palette().border)
                                .child(
                                    view()
                                        .w(px(18.0))
                                        .h(px(18.0))
                                        .rounded(px(5.0))
                                        .bg(move || {
                                            hex_to_hsla(&effective_slot_hex(
                                                &draft.get(),
                                                active_slot.get(),
                                            ))
                                        })
                                        .border_1()
                                        .border_color(move || {
                                            state.palette().text.opacity(0.18)
                                        }),
                                )
                                .child(
                                    input()
                                        .test_id("theme-hex-input")
                                        .value(move || hex_input.get())
                                        .placeholder(move || {
                                            effective_slot_hex(&draft.get(), active_slot.get())
                                        })
                                        .placeholder_color(move || state.palette().text_subtle)
                                        .w(px(76.0))
                                        .py(px(2.0))
                                        .bg(transparent_black())
                                        .font_family(MONO_FONT_FAMILY)
                                        .text_size(px(12.5))
                                        .text_color(move || state.palette().text)
                                        .on_change(move |v: &str| {
                                            hex_input.set(v.to_string());
                                            if ColorTheme::normalize_hex(v).is_some() {
                                                apply_hex(v);
                                            }
                                        })
                                        .on_submit(move |v: &str| apply_hex(v)),
                                ),
                        )
                        .child(
                            text(move || {
                                if state.is_english() {
                                    "Drag bars to tune"
                                } else {
                                    "拖动色条实时变色"
                                }
                            })
                            .text_size(px(11.5))
                            .text_color(move || state.palette().text_subtle),
                        ),
                ),
        )
}

#[allow(clippy::too_many_arguments)]
fn hsl_gradient_slider_row(
    state: AppState,
    label: impl IntoReactive<SharedString>,
    test_id_str: &'static str,
    min: f64,
    max: f64,
    value: impl Fn() -> f64 + 'static,
    readout: impl IntoReactive<SharedString>,
    gradient_track: View,
    on_change: impl Fn(f64) + 'static,
) -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(
            text(label)
                .w(px(34.0))
                .flex_shrink_0()
                .text_size(px(12.0))
                .text_color(move || state.palette().text_muted),
        )
        .child(
            view()
                .flex_1()
                .h(px(26.0))
                .relative()
                .justify_center()
                // Visual GPU gradient pill bar centered behind the interactive slider
                .child(
                    view()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(8.0))
                        .h(px(10.0))
                        .rounded(px(999.0))
                        .overflow_hidden()
                        .border_1()
                        .border_color(black().opacity(0.12))
                        .child(gradient_track),
                )
                // Transparent-track tactile slider on top so pointer drag & thumb render cleanly
                .child(
                    slider()
                        .test_id(test_id_str)
                        .w_full()
                        .min(min)
                        .max(max)
                        .step(1.0)
                        .value(move || Some(SliderValue::Single(value())))
                        .track_style(|s| s.h(px(26.0)).justify_center().cursor(Cursor::Pointer))
                        .indicator_style(|s| {
                            s.h(px(10.0)).rounded(px(999.0)).bg(transparent_black())
                        })
                        .range_style(|s| s.bg(transparent_black()))
                        .thumb_style(|s| {
                            s.w(px(18.0))
                                .h(px(18.0))
                                .rounded(px(999.0))
                                .bg(rgb(0xFFFFFF))
                                .border(px(2.5))
                                .border_color(rgb(0x2A201B))
                                .shadow_sm()
                        })
                        .on_change(move |v: &SliderValue| on_change(v.end())),
                ),
        )
        .child(
            text(readout)
                .w(px(38.0))
                .flex_shrink_0()
                .text_right()
                .font_family(MONO_FONT_FAMILY)
                .text_size(px(11.5))
                .text_color(move || state.palette().text_subtle),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_hsl_roundtrip_preserves_colors() {
        let samples = [
            (252, 251, 247), // #FCFBF7 rice paper
            (156, 69, 55),   // #9C4537 vermilion accent
            (59, 115, 88),   // #3B7358 pine green gloss
            (29, 38, 48),    // #1D2630 night indigo
            (246, 223, 142), // #F6DF8E warm highlight
            (0, 0, 0),
            (255, 255, 255),
            (128, 128, 128),
        ];
        for (r, g, b) in samples {
            let (h, s, l) = rgb_to_hsl(r, g, b);
            let (rr, gg, bb) = hsl_to_rgb(h, s, l);
            assert!(
                (r as i16 - rr as i16).abs() <= 1
                    && (g as i16 - gg as i16).abs() <= 1
                    && (b as i16 - bb as i16).abs() <= 1,
                "RGB ({r},{g},{b}) -> HSL ({h:.2},{s:.2},{l:.2}) -> RGB ({rr},{gg},{bb})"
            );
        }
    }

    #[test]
    fn effective_slot_hex_falls_back_for_optional_slots() {
        let mut theme = ColorTheme::builtin_themes()[0].clone();
        theme.gloss_bg.clear();
        theme.word_color.clear();
        assert_eq!(
            effective_slot_hex(&theme, ThemeColorSlot::GlossBg),
            theme.surface
        );
        assert_eq!(
            effective_slot_hex(&theme, ThemeColorSlot::WordColor),
            theme.text
        );

        theme.gloss_bg = "#E8F0F8".into();
        theme.word_color = "#2B4A42".into();
        assert_eq!(
            effective_slot_hex(&theme, ThemeColorSlot::GlossBg),
            "#E8F0F8"
        );
        assert_eq!(
            effective_slot_hex(&theme, ThemeColorSlot::WordColor),
            "#2B4A42"
        );
    }
}
