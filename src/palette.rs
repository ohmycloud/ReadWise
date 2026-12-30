//! Editorial color palette & typography system derived reactively from the active `ColorTheme`
//! and `ReaderSettings`. Supports all 12 curated Chinese Traditional Color Themes plus user
//! custom themes with harmonious surface elevation, contrast-checked accents, and watercolor
//! highlight & ruby gloss tones.

use nsh_core::platform::Os;
use nsh_core::prelude::*;
use readwise_core::settings::{ReaderFont, ReaderSettings};
use readwise_core::themes::ColorTheme;

/// True when running in Android or compact mobile Material Design 3 mode.
/// Desktop windows (`>= 760pt` on macOS/Windows/Linux) keep the classic editorial layout untouched.
#[inline]
pub fn is_m3_mobile() -> bool {
    os() == Os::Android || window().width < px(760.0)
}

/// Complete Material Design 3 (Option A: Warm Editorial Terracotta) color role tokens.
/// Default `yuzan` theme uses exact Option A hex values (`#FCF8F4`, `#F4ECE4`, `#9A452B`,
/// `#FFDBD0`, `#2E6B53`); all other light & dark themes derive a harmonious 5-tier M3 tonal palette.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct M3Tokens {
    pub surface: Hsla,
    pub surface_container_low: Hsla,
    pub surface_container: Hsla,
    pub surface_container_high: Hsla,
    pub surface_container_highest: Hsla,
    pub nav_bar: Hsla,
    pub primary: Hsla,
    pub on_primary: Hsla,
    pub primary_container: Hsla,
    pub on_primary_container: Hsla,
    pub secondary_container: Hsla,
    pub on_secondary_container: Hsla,
    pub tertiary: Hsla,
    pub tertiary_container: Hsla,
    pub on_surface: Hsla,
    pub on_surface_variant: Hsla,
    pub outline: Hsla,
    pub outline_variant: Hsla,
    pub sheet_handle: Hsla,
}

impl M3Tokens {
    pub fn from_theme(theme: &ColorTheme) -> Self {
        if !theme.dark && theme.id == "yuzan" {
            // Exact Option A — Warm Editorial M3 (暖宣纸 × 赭石赤陶)
            return Self {
                surface: hex_to_hsla("#FCF8F4"),
                surface_container_low: hex_to_hsla("#F8F2EC"),
                surface_container: hex_to_hsla("#F4ECE4"),
                surface_container_high: hex_to_hsla("#EDE2D7"),
                surface_container_highest: hex_to_hsla("#E4D5C7"),
                nav_bar: hex_to_hsla("#F6EFE8"),
                primary: hex_to_hsla("#9A452B"),
                on_primary: hex_to_hsla("#FFFFFF"),
                primary_container: hex_to_hsla("#FFDBD0"),
                on_primary_container: hex_to_hsla("#5B1D0C"),
                secondary_container: hex_to_hsla("#EFE0D8"),
                on_secondary_container: hex_to_hsla("#38231B"),
                tertiary: hex_to_hsla("#2E6B53"),
                tertiary_container: hex_to_hsla("#C7EBD9"),
                on_surface: hex_to_hsla("#221A16"),
                on_surface_variant: hex_to_hsla("#6B5A52"),
                outline: hex_to_hsla("#85736B"),
                outline_variant: hex_to_hsla("#DBC7BE"),
                sheet_handle: hex_to_hsla("#C9B4AA"),
            };
        }

        let surf = &theme.surface;
        let ink = &theme.text;
        let acc = &theme.accent;
        let muted = theme.resolved_muted_hex();

        if theme.dark {
            // M3 Dark tonal elevation: higher surfaces are progressively lighter, never pure black.
            let c_low = ColorTheme::mix_hex(surf, "#FFFFFF", 0.04);
            let c_mid = ColorTheme::mix_hex(surf, "#FFFFFF", 0.075);
            let c_high = ColorTheme::mix_hex(surf, "#FFFFFF", 0.115);
            let c_highest = ColorTheme::mix_hex(surf, "#FFFFFF", 0.16);
            let nav = ColorTheme::mix_hex(surf, "#FFFFFF", 0.055);
            let p_cont = ColorTheme::mix_hex(acc, surf, 0.58);
            let on_p_cont = ColorTheme::mix_hex(acc, "#FFFFFF", 0.78);
            let s_cont = ColorTheme::mix_hex(acc, surf, 0.76);
            let outline = ColorTheme::mix_hex(ink, surf, 0.55);
            let outline_var = ColorTheme::mix_hex(ink, surf, 0.72);
            let handle = ColorTheme::mix_hex(ink, surf, 0.62);
            let on_primary = if ColorTheme::is_dark_hex(acc) {
                hex_to_hsla("#FDFBF7")
            } else {
                hex_to_hsla("#1E1815")
            };
            Self {
                surface: hex_to_hsla(surf),
                surface_container_low: hex_to_hsla(&c_low),
                surface_container: hex_to_hsla(&c_mid),
                surface_container_high: hex_to_hsla(&c_high),
                surface_container_highest: hex_to_hsla(&c_highest),
                nav_bar: hex_to_hsla(&nav),
                primary: hex_to_hsla(acc),
                on_primary,
                primary_container: hex_to_hsla(&p_cont),
                on_primary_container: hex_to_hsla(&on_p_cont),
                secondary_container: hex_to_hsla(&s_cont),
                on_secondary_container: hex_to_hsla(ink),
                tertiary: hex_to_hsla("#73C0A5"),
                tertiary_container: hex_to_hsla("#23493C"),
                on_surface: hex_to_hsla(ink),
                on_surface_variant: hex_to_hsla(&muted),
                outline: hex_to_hsla(&outline),
                outline_variant: hex_to_hsla(&outline_var),
                sheet_handle: hex_to_hsla(&handle),
            }
        } else {
            // M3 Light tonal elevation harmonized with any of the 10 curated light traditional themes.
            let surf_clean = ColorTheme::mix_hex(surf, "#FFFFFF", 0.35);
            let c_low = ColorTheme::mix_hex(&surf_clean, ink, 0.025);
            let c_mid = ColorTheme::mix_hex(&surf_clean, ink, 0.052);
            let c_high = ColorTheme::mix_hex(&surf_clean, ink, 0.088);
            let c_highest = ColorTheme::mix_hex(&surf_clean, ink, 0.13);
            let nav = ColorTheme::mix_hex(&surf_clean, ink, 0.04);
            let p_cont = ColorTheme::mix_hex(acc, "#FFFFFF", 0.78);
            let on_p_cont = ColorTheme::mix_hex(acc, "#1E1410", 0.42);
            let s_cont = ColorTheme::mix_hex(acc, &surf_clean, 0.82);
            let on_s_cont = ColorTheme::mix_hex(acc, "#1E1410", 0.56);
            let outline = ColorTheme::mix_hex(ink, &surf_clean, 0.48);
            let outline_var = ColorTheme::mix_hex(ink, &surf_clean, 0.78);
            let handle = ColorTheme::mix_hex(ink, &surf_clean, 0.68);
            let on_primary = if ColorTheme::is_dark_hex(acc) {
                hex_to_hsla("#FFFFFF")
            } else {
                hex_to_hsla("#1E1D1B")
            };
            Self {
                surface: hex_to_hsla(&surf_clean),
                surface_container_low: hex_to_hsla(&c_low),
                surface_container: hex_to_hsla(&c_mid),
                surface_container_high: hex_to_hsla(&c_high),
                surface_container_highest: hex_to_hsla(&c_highest),
                nav_bar: hex_to_hsla(&nav),
                primary: hex_to_hsla(acc),
                on_primary,
                primary_container: hex_to_hsla(&p_cont),
                on_primary_container: hex_to_hsla(&on_p_cont),
                secondary_container: hex_to_hsla(&s_cont),
                on_secondary_container: hex_to_hsla(&on_s_cont),
                tertiary: hex_to_hsla("#2E6B53"),
                tertiary_container: hex_to_hsla("#C7EBD9"),
                on_surface: hex_to_hsla(ink),
                on_surface_variant: hex_to_hsla(&muted),
                outline: hex_to_hsla(&outline),
                outline_variant: hex_to_hsla(&outline_var),
                sheet_handle: hex_to_hsla(&handle),
            }
        }
    }
}

/// Complete semantic color palette for the entire ReadWise NSH UI.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AppPalette {
    pub dark: bool,
    /// Primary paper / canvas background.
    pub canvas: Hsla,
    /// Left editorial sidebar rail background.
    pub sidebar: Hsla,
    /// Elevated stationery card background.
    pub card: Hsla,
    /// Subtle hover wash over cards & list rows.
    pub card_hover: Hsla,
    /// Floating popover / modal surface.
    pub popover: Hsla,
    /// Recessed input / segmented control background.
    pub field: Hsla,
    /// Hairline border.
    pub border: Hsla,
    /// Soft internal divider.
    pub border_subtle: Hsla,

    /// Primary ink text.
    pub text: Hsla,
    /// Secondary muted editorial ink.
    pub text_muted: Hsla,
    /// Subtle metadata / caption ink.
    pub text_subtle: Hsla,

    /// Brand / active accent (e.g., seal cinnabar-ochre, pine moss, indigo).
    pub accent: Hsla,
    /// Soft translucent accent wash for active pills & badges.
    pub accent_soft: Hsla,
    /// Stronger accent tint for hover states.
    pub accent_hover: Hsla,
    /// High-contrast text/icon drawn on top of `accent`.
    pub accent_fg: Hsla,

    /// Inline ruby gloss text ink.
    pub gloss_fg: Hsla,
    /// Optional inline ruby gloss background pill.
    pub gloss_bg: Option<Hsla>,
    /// Optional annotated English word ink override.
    pub word_fg: Option<Hsla>,
    /// Optional annotated English word background pill.
    pub word_bg: Option<Hsla>,

    /// Text selection translucent highlight wash.
    pub selection_bg: Hsla,
    /// Default active highlight fill.
    pub highlight_default: Hsla,

    /// Semantic feedback colors tuned for light & dark paper.
    pub amber: Hsla,
    pub amber_soft: Hsla,
    pub jade: Hsla,
    pub jade_soft: Hsla,
    pub danger: Hsla,
    pub danger_soft: Hsla,
    pub info: Hsla,
    pub info_soft: Hsla,
    /// Modal scrim backdrop.
    pub scrim: Hsla,
    /// Soft ambient shadow color.
    pub shadow_color: Hsla,
    /// Material Design 3 mobile tonal color roles (Option A: Warm Editorial M3).
    pub m3: M3Tokens,
}

impl AppPalette {
    pub fn from_theme(theme: &ColorTheme, settings: &ReaderSettings) -> Self {
        let dark = theme.dark;
        let surface_hex = &theme.surface;
        let text_hex = &theme.text;
        let accent_hex = &theme.accent;
        let card_hex = theme.resolved_card_hex();
        let field_hex = theme.resolved_field_hex();
        let border_hex = theme.resolved_border_hex();
        let muted_hex = theme.resolved_muted_hex();

        let sidebar_hex = if dark {
            ColorTheme::mix_hex(surface_hex, "#0B0E12", 0.24)
        } else {
            ColorTheme::mix_hex(surface_hex, text_hex, 0.038)
        };
        let card_hover_hex = if dark {
            ColorTheme::mix_hex(&card_hex, "#FFFFFF", 0.055)
        } else {
            ColorTheme::mix_hex(&card_hex, text_hex, 0.035)
        };
        let popover_hex = if dark {
            ColorTheme::mix_hex(&card_hex, "#FFFFFF", 0.03)
        } else {
            ColorTheme::mix_hex(&card_hex, "#FFFFFF", 0.35)
        };

        let accent = hex_to_hsla(accent_hex);
        let accent_fg = if ColorTheme::is_dark_hex(accent_hex) {
            hex_to_hsla("#FDFBF7")
        } else {
            hex_to_hsla("#1E1D1B")
        };

        // Gloss ink & background: honor explicit user slot overrides (slots 1..=3) or theme default.
        let gloss_fg = match settings.gloss_color_slot {
            1 => hex_to_hsla(if dark { "#75B2E6" } else { "#2E6A9E" }), // Blue
            2 => hex_to_hsla(if dark { "#E5A763" } else { "#B86624" }), // Orange
            3 => hex_to_hsla(if dark { "#9AA3AD" } else { "#6E7378" }), // Gray
            _ => hex_to_hsla(&theme.gloss),
        };
        let gloss_bg = match settings.gloss_background_slot {
            1 => Some(hex_to_hsla_alpha(
                if dark { "#574927" } else { "#F4E6B8" },
                if dark { 0.42 } else { 0.55 },
            )),
            2 => Some(hex_to_hsla_alpha(
                if dark { "#264B3F" } else { "#D4EFE4" },
                if dark { 0.42 } else { 0.55 },
            )),
            3 => Some(hex_to_hsla_alpha(
                if dark { "#284359" } else { "#D6E8F7" },
                if dark { 0.42 } else { 0.55 },
            )),
            _ => theme
                .gloss_bg_rgba()
                .map(|(r, g, b, a)| rgba_f32(r, g, b, a)),
        };

        let word_fg = match settings.word_color_slot {
            1 => Some(hex_to_hsla(if dark { "#78C9BA" } else { "#2D7066" })), // Cyan
            2 => Some(hex_to_hsla(if dark { "#7DB3E6" } else { "#2B5F96" })), // Blue
            3 => Some(hex_to_hsla(if dark { "#E3A666" } else { "#A65A22" })), // Orange
            _ => theme
                .word_color_rgb()
                .map(|(r, g, b)| rgba_f32(r, g, b, 1.0)),
        };
        let word_bg = match settings.word_background_slot {
            1 => Some(hex_to_hsla_alpha(
                if dark { "#574927" } else { "#F4E6B8" },
                if dark { 0.34 } else { 0.45 },
            )),
            2 => Some(hex_to_hsla_alpha(
                if dark { "#264B3F" } else { "#D4EFE4" },
                if dark { 0.34 } else { 0.45 },
            )),
            3 => Some(hex_to_hsla_alpha(
                if dark { "#284359" } else { "#D6E8F7" },
                if dark { 0.34 } else { 0.45 },
            )),
            _ => None,
        };

        let selection_hex = match settings.selection_color_slot {
            1 => "#2F669E", // Cobalt
            2 => "#3D7352", // Moss
            3 => "#5B6168", // Graphite
            4 => "#B84C39", // Vermilion
            5 => "#2F669E",
            6 => "#3D7352",
            7 => "#5B6168",
            _ => &theme.selection,
        };
        let selection_bg = hex_to_hsla_alpha(selection_hex, if dark { 0.34 } else { 0.24 });

        let highlight_default = highlight_fill_for_slot(settings.highlight_color_slot, theme);

        let amber = hex_to_hsla(if dark { "#E2B26B" } else { "#B97322" });
        let jade = hex_to_hsla(if dark { "#73C0A5" } else { "#2E7D5B" });
        let danger = hex_to_hsla(if dark { "#E57B7B" } else { "#B83B3B" });
        let info = hex_to_hsla(if dark { "#7BAFD9" } else { "#2F6599" });

        Self {
            dark,
            canvas: hex_to_hsla(surface_hex),
            sidebar: hex_to_hsla(&sidebar_hex),
            card: hex_to_hsla(&card_hex),
            card_hover: hex_to_hsla(&card_hover_hex),
            popover: hex_to_hsla(&popover_hex),
            field: hex_to_hsla(&field_hex),
            border: hex_to_hsla_alpha(&border_hex, if dark { 0.72 } else { 0.80 }),
            border_subtle: hex_to_hsla_alpha(&border_hex, if dark { 0.42 } else { 0.48 }),
            text: hex_to_hsla(text_hex),
            text_muted: hex_to_hsla(&muted_hex),
            text_subtle: hex_to_hsla_alpha(&muted_hex, 0.72),
            accent,
            accent_soft: accent.opacity(if dark { 0.19 } else { 0.12 }),
            accent_hover: accent.opacity(if dark { 0.28 } else { 0.18 }),
            accent_fg,
            gloss_fg,
            gloss_bg,
            word_fg,
            word_bg,
            selection_bg,
            highlight_default,
            amber,
            amber_soft: amber.opacity(if dark { 0.18 } else { 0.13 }),
            jade,
            jade_soft: jade.opacity(if dark { 0.18 } else { 0.13 }),
            danger,
            danger_soft: danger.opacity(if dark { 0.18 } else { 0.12 }),
            info,
            info_soft: info.opacity(if dark { 0.18 } else { 0.12 }),
            scrim: rgba(if dark { 0x00000099 } else { 0x1A171366 }).into(),
            shadow_color: rgba(if dark { 0x00000066 } else { 0x2B241822 }).into(),
            m3: M3Tokens::from_theme(theme),
        }
    }

    /// Surface background respecting Android/mobile M3 mode vs classic desktop canvas.
    #[inline]
    pub fn surface_bg(&self, m3_mode: bool) -> Hsla {
        if m3_mode { self.m3.surface } else { self.canvas }
    }

    /// Translucent highlight wash for a stored highlight color name (`yellow`, `green`, `blue`, `pink`, ...).
    pub fn highlight_fill(&self, color: &str) -> Hsla {
        let alpha = if self.dark { 0.32 } else { 0.36 };
        match color.to_ascii_lowercase().as_str() {
            "yellow" => hex_to_hsla_alpha("#F2C438", alpha),
            "green" => hex_to_hsla_alpha("#7CC66F", alpha),
            "blue" => hex_to_hsla_alpha("#6AA8F0", alpha),
            "pink" | "red" => hex_to_hsla_alpha("#F084AC", alpha),
            "violet" => hex_to_hsla_alpha("#B596E0", alpha),
            _ => self.highlight_default,
        }
    }

    /// Solid swatch dot color for highlight color pills.
    pub fn highlight_dot(color: &str) -> Hsla {
        match color.to_ascii_lowercase().as_str() {
            "yellow" => hex_to_hsla("#F2C438"),
            "green" => hex_to_hsla("#78C36B"),
            "blue" => hex_to_hsla("#68A8EE"),
            "pink" | "red" => hex_to_hsla("#EE80AA"),
            _ => hex_to_hsla("#F2C438"),
        }
    }

    /// Soft card elevation shadow.
    pub fn card_shadow(&self) -> Vec<BoxShadow> {
        vec![BoxShadow {
            offset_x: px(0.0),
            offset_y: px(2.0),
            blur: px(10.0),
            spread: px(0.0),
            color: self.shadow_color.into(),
            inset: false,
        }]
    }

    /// Elevated floating popover / modal shadow.
    pub fn popover_shadow(&self) -> Vec<BoxShadow> {
        vec![BoxShadow {
            offset_x: px(0.0),
            offset_y: px(10.0),
            blur: px(28.0),
            spread: px(-2.0),
            color: rgba(if self.dark { 0x00000088 } else { 0x1F1A1430 }).into(),
            inset: false,
        }]
    }
}

pub fn highlight_fill_for_slot(slot: usize, theme: &ColorTheme) -> Hsla {
    let alpha = if theme.dark { 0.32 } else { 0.36 };
    match slot {
        4 => hex_to_hsla_alpha("#F2C438", alpha),
        5 => hex_to_hsla_alpha("#7CC66F", alpha),
        6 => hex_to_hsla_alpha("#6AA8F0", alpha),
        7 => hex_to_hsla_alpha("#F084AC", alpha),
        1 => hex_to_hsla_alpha("#7CC66F", alpha),
        2 => hex_to_hsla_alpha("#6AA8F0", alpha),
        3 => hex_to_hsla_alpha("#F084AC", alpha),
        _ => hex_to_hsla_alpha(&theme.highlight, alpha),
    }
}

pub fn highlight_color_name_for_slot(slot: usize) -> &'static str {
    match slot {
        1 | 5 => "green",
        2 | 6 => "blue",
        3 | 7 => "pink",
        _ => "yellow",
    }
}

/// Five curated editorial paper-ink note colors `(key, zh_name, en_name, light_hex, dark_hex)`.
pub const NOTE_INK_COLORS: &[(&str, &str, &str, &str, &str)] = &[
    ("terracotta", "赭红", "Terracotta", "#C25338", "#E87456"),
    ("amber", "琥珀", "Amber", "#C98A1F", "#E8B14A"),
    ("jade", "松绿", "Jade", "#2F7D60", "#55B893"),
    ("slate", "群青", "Slate", "#3C6EA5", "#6BA3E0"),
    ("plum", "烟紫", "Plum", "#85528F", "#BA84C4"),
];

/// Normalize any stored note color string (including legacy aliases) to one of the five
/// canonical `NOTE_INK_COLORS` keys (`terracotta`, `amber`, `jade`, `slate`, `plum`).
pub fn canonical_note_ink_key(color: &str) -> &'static str {
    let key = color.trim().to_ascii_lowercase();
    for &(id, _, _, _, _) in NOTE_INK_COLORS {
        if key == id {
            return id;
        }
    }
    match key.as_str() {
        "yellow" | "orange" => "amber",
        "green" => "jade",
        "blue" => "slate",
        "pink" | "violet" | "purple" => "plum",
        _ => "terracotta",
    }
}

/// Human-readable localized label (`赭红` / `Terracotta`, etc.) for a note ink color.
pub fn note_ink_label(color: &str, english: bool) -> &'static str {
    let key = canonical_note_ink_key(color);
    for &(id, zh, en, _, _) in NOTE_INK_COLORS {
        if key == id {
            return if english { en } else { zh };
        }
    }
    if english { "Terracotta" } else { "赭红" }
}

/// Solid ink color for a right-edge note dash segment / swatch / accent bar.
pub fn note_ink_color(color: &str, dark: bool) -> Hsla {
    let key = canonical_note_ink_key(color);
    for &(id, _, _, light_hex, dark_hex) in NOTE_INK_COLORS {
        if key == id {
            return hex_to_hsla(if dark { dark_hex } else { light_hex });
        }
    }
    hex_to_hsla(if dark { "#E87456" } else { "#C25338" })
}

/// Soft translucent wash used to illuminate anchored prose while hovering or inspecting a note dash.
pub fn note_ink_tint(color: &str, dark: bool) -> Hsla {
    let alpha = if dark { 0.31 } else { 0.24 };
    let key = canonical_note_ink_key(color);
    for &(id, _, _, light_hex, dark_hex) in NOTE_INK_COLORS {
        if key == id {
            return hex_to_hsla_alpha(if dark { dark_hex } else { light_hex }, alpha);
        }
    }
    hex_to_hsla_alpha(if dark { "#E87456" } else { "#C25338" }, alpha)
}

/// Pick the first editorial ink color not already used on the same block/line so sibling notes
/// naturally stand out as distinct color segments inside the 0px-gap right-edge ribbon.
pub fn next_distinct_note_color(used: &[&str]) -> &'static str {
    for &(id, _, _, _, _) in NOTE_INK_COLORS {
        if !used.iter().any(|u| u.eq_ignore_ascii_case(id)) {
            return id;
        }
    }
    NOTE_INK_COLORS[used.len() % NOTE_INK_COLORS.len()].0
}

/// Convert `#RRGGBB` (or `#RGB`) into `Hsla`.
pub fn hex_to_hsla(hex: &str) -> Hsla {
    let (r, g, b) = ColorTheme::parse_rgb(hex);
    rgba_f32(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0)
}

/// Convert `#RRGGBB` + alpha `0.0..=1.0` into `Hsla`.
pub fn hex_to_hsla_alpha(hex: &str, alpha: f32) -> Hsla {
    let (r, g, b) = ColorTheme::parse_rgb(hex);
    rgba_f32(
        r as f32 / 255.0,
        g as f32 / 255.0,
        b as f32 / 255.0,
        alpha.clamp(0.0, 1.0),
    )
}

pub fn rgba_f32(r: f32, g: f32, b: f32, a: f32) -> Hsla {
    let r_u8 = (r.clamp(0.0, 1.0) * 255.0).round() as u32;
    let g_u8 = (g.clamp(0.0, 1.0) * 255.0).round() as u32;
    let b_u8 = (b.clamp(0.0, 1.0) * 255.0).round() as u32;
    let a_u8 = (a.clamp(0.0, 1.0) * 255.0).round() as u32;
    let packed = (r_u8 << 24) | (g_u8 << 16) | (b_u8 << 8) | a_u8;
    rgba(packed).into()
}

/// Curated Chinese bookbinder spine colors for monogram cover placeholders `(bg, spine_accent, ink)`.
pub fn monogram_cover_palette(title: &str) -> (Hsla, Hsla, Hsla) {
    const COVERS: &[(&str, &str, &str)] = &[
        ("#2F4858", "#C89B6E", "#F5EFE4"), // Deep Indigo & Brass
        ("#5E3A3A", "#E2BFA3", "#FAF3EC"), // Burgundy & Sand
        ("#2E4D3E", "#C4B482", "#F3F6EE"), // Pine Forest & Gold
        ("#3B4259", "#B4C2DC", "#F1F4FA"), // Slate Dusk & Silver
        ("#6B4A2E", "#E6C79C", "#FCF7EE"), // Chestnut & Parchment
        ("#473B58", "#D3BEE8", "#F7F3FB"), // Plum Ink & Wisteria
        ("#285258", "#9AD2CC", "#EFF8F7"), // Celadon Deep & Mint
        ("#4A473E", "#D6C49A", "#F8F5EC"), // Inkstone & Ivory
    ];
    let hash = title
        .bytes()
        .fold(2166136261u32, |acc, b| acc.wrapping_mul(16777619) ^ b as u32);
    let (bg, accent, ink) = COVERS[(hash as usize) % COVERS.len()];
    (hex_to_hsla(bg), hex_to_hsla(accent), hex_to_hsla(ink))
}

/// Map `ReaderFont` to a crisp system font family name on macOS / desktop platforms.
pub fn reader_font_family(font: ReaderFont) -> &'static str {
    match font {
        ReaderFont::Original => "Charter, Georgia, Songti SC, serif",
        ReaderFont::Canela => "Canela, Baskerville, Georgia, Songti SC, serif",
        ReaderFont::Athelas => "Athelas, Georgia, Songti SC, serif",
        ReaderFont::AvenirNext => "Avenir Next, PingFang SC, sans-serif",
        ReaderFont::Charter => "Charter, Georgia, Songti SC, serif",
        ReaderFont::Georgia => "Georgia, Songti SC, serif",
        ReaderFont::Iowan => "Iowan Old Style, Georgia, Songti SC, serif",
        ReaderFont::Palatino => "Palatino, Georgia, Songti SC, serif",
        ReaderFont::ProximaNova => "Proxima Nova, Helvetica Neue, PingFang SC, sans-serif",
        ReaderFont::Publico => "Publico Text, Georgia, Songti SC, serif",
        ReaderFont::SanFrancisco => "-apple-system, SF Pro Text, PingFang SC, sans-serif",
        ReaderFont::NewYork => "New York, Georgia, Songti SC, serif",
        ReaderFont::Seravek => "Seravek, PingFang SC, sans-serif",
        ReaderFont::TimesNewRoman => "Times New Roman, Songti SC, serif",
    }
}

/// Monospace font stack for code blocks and hex inputs.
pub const MONO_FONT_FAMILY: &str = "SF Mono, Menlo, JetBrains Mono, monospace";

/// Canonical default reader body font size (points), shared across Reader, `aA`, and Settings.
pub const DEFAULT_READER_FONT_SIZE: f32 = 14.0;
