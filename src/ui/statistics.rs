//! Reading Statistics Dashboard: 4 KPI cards + Last 7 Days Bar Chart + Vocabulary Distribution Chart.

use nsh_core::prelude::*;

use crate::i18n::format_duration;
use crate::icons::{self, icon};
use crate::palette::is_m3_mobile;
use crate::state::AppState;
use crate::ui::components::{card_box, m3_tonal_icon_circle, secondary_btn};

/// Compute vertical histogram bar height (px) inside `[0, max_bar_h]`.
/// Uses pure linear scaling when non-zero values are within 20× of the peak; under extreme
/// skew (e.g. `44` vs `509` vs `11,892`), gently blends 25% log scale so smaller non-zero
/// bars remain clearly legible and strictly ordered while keeping the peak visually dominant.
fn histogram_bar_height(value: i64, max_val: i64, min_nonzero: i64, max_bar_h: f32) -> f32 {
    if value <= 0 || max_val <= 0 {
        return 3.0;
    }
    let lin = (value as f32 / max_val as f32) * max_bar_h;
    let extreme_skew = min_nonzero > 0 && max_val >= min_nonzero.saturating_mul(20);
    let h = if extreme_skew {
        let log_r = ((1.0 + value as f64).ln() / (1.0 + max_val as f64).ln()) as f32;
        0.75 * lin + 0.25 * (log_r * max_bar_h)
    } else {
        lin
    };
    h.clamp(8.0, max_bar_h)
}

fn format_thousands(n: i64) -> String {
    let neg = n < 0;
    let digits = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + usize::from(neg));
    if neg {
        out.push('-');
    }
    let len = digits.len();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub fn statistics_page(state: AppState) -> AnyElement {
    let m3 = computed(is_m3_mobile);
    scroll()
        .flex_1()
        .h_full()
        .bg(move || state.palette().surface_bg(m3.get()))
        .child(
            view()
                .max_w(px(980.0))
                .w_full()
                .mx(auto())
                .px(move || px(if m3.get() { 16.0 } else { 28.0 }))
                .py(move || px(if m3.get() { 18.0 } else { 24.0 }))
                .gap(move || px(if m3.get() { 16.0 } else { 22.0 }))
                // Header
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            text(move || state.t("reading_statistics"))
                                .text_size(px(24.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(move || state.palette().text),
                        )
                        .child(dynamic(move || {
                            if m3.get() {
                                m3_tonal_icon_circle(state, icons::REFRESH, 17.0, move || {
                                    state.refresh_statistics();
                                })
                                .into_element()
                            } else {
                                secondary_btn(state, move || state.t("refresh"), move || {
                                    state.refresh_statistics();
                                })
                                .into_element()
                            }
                        })),
                )
                // Dynamic body
                .child(dynamic(move || {
                    let Some(snap) = state.stats.get() else {
                        return view()
                            .py(px(48.0))
                            .items_center()
                            .child(
                                text("…")
                                    .text_size(px(16.0))
                                    .text_color(move || state.palette().text_muted),
                            )
                            .into_element();
                    };

                    let lang = state.lang();
                    let today_str = format_duration(lang, snap.today_reading_seconds);
                    let total_str = format_duration(lang, snap.total_reading_seconds);
                    let days_str = if state.is_english() {
                        format!("{} days", snap.active_days)
                    } else {
                        format!("{} 天", snap.active_days)
                    };
                    let books_str = format!("{} / {}", snap.completed_books, snap.total_books);

                    // Last 7 days calculation
                    let week_total_secs: i64 =
                        snap.daily_reading.iter().map(|d| d.duration_seconds).sum();
                    let peak_secs: i64 = snap
                        .daily_reading
                        .iter()
                        .map(|d| d.duration_seconds)
                        .max()
                        .unwrap_or(0);
                    let max_day_mins = (peak_secs as f32 / 60.0).max(1.0);
                    let week_summary = if state.is_english() {
                        format!(
                            "7-day total {} · Peak day {}",
                            format_duration(lang, week_total_secs),
                            format_duration(lang, peak_secs)
                        )
                    } else {
                        format!(
                            "7 天合计 {} · 单日最高 {}",
                            format_duration(lang, week_total_secs),
                            format_duration(lang, peak_secs)
                        )
                    };

                    let vocab_counts = [snap.vocab_learning, snap.vocab_mastered, snap.total_reviews];
                    let max_vocab_val = vocab_counts.into_iter().max().unwrap_or(0);
                    let min_nonzero_vocab = vocab_counts
                        .into_iter()
                        .filter(|&v| v > 0)
                        .min()
                        .unwrap_or(0);
                    let vocab_summary = if state.is_english() {
                        format!(
                            "Total {} · Learning {} · Mastered {} · Reviews {}",
                            format_thousands(snap.vocab_total),
                            format_thousands(snap.vocab_learning),
                            format_thousands(snap.vocab_mastered),
                            format_thousands(snap.total_reviews)
                        )
                    } else {
                        format!(
                            "生词 {} · 学习中 {} · 已掌握 {} · 累计复习 {} 次",
                            format_thousands(snap.vocab_total),
                            format_thousands(snap.vocab_learning),
                            format_thousands(snap.vocab_mastered),
                            format_thousands(snap.total_reviews)
                        )
                    };

                    let is_mobile = m3.get();
                    let kpi_card = |svg_icon: &'static str, label_key: &'static str, val: String| {
                        card_box(state)
                            .flex_1()
                            .min_w(px(if is_mobile { 148.0 } else { 190.0 }))
                            .p(px(if is_mobile { 15.0 } else { 18.0 }))
                            .gap(px(10.0))
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        text(move || state.t(label_key))
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(move || state.palette().text_muted),
                                    )
                                    .child(
                                        view()
                                            .w(px(32.0))
                                            .h(px(32.0))
                                            .rounded(px(if is_mobile { 999.0 } else { 8.0 }))
                                            .bg(move || {
                                                let p = state.palette();
                                                if is_mobile {
                                                    p.m3.primary_container
                                                } else {
                                                    p.accent_soft
                                                }
                                            })
                                            .items_center()
                                            .justify_center()
                                            .child(icon(svg_icon, 15.0, move || {
                                                let p = state.palette();
                                                AdaptiveColor::from(if is_mobile {
                                                    p.m3.primary
                                                } else {
                                                    p.accent
                                                })
                                            })),
                                    ),
                            )
                            .child(
                                text(val)
                                    .text_size(px(if is_mobile { 21.0 } else { 23.0 }))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(move || state.palette().text),
                            )
                    };

                    let day_count = snap.daily_reading.len();
                    let en = state.is_english();

                    view()
                        .gap(px(20.0))
                        // 4 KPI Cards
                        .child(
                            view()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(14.0))
                                .child(kpi_card(icons::SUN, "today_reading", today_str))
                                .child(kpi_card(icons::BOOK_OPEN, "total_reading", total_str))
                                .child(kpi_card(icons::STATS, "reading_days", days_str))
                                .child(kpi_card(icons::LIBRARY, "finished_books", books_str)),
                        )
                        // Chart 1: Last 7 Days Reading Duration
                        .child(
                            card_box(state)
                                .p(px(22.0))
                                .gap(px(16.0))
                                .child(
                                    view()
                                        .flex_row()
                                        .items_baseline()
                                        .justify_between()
                                        .flex_wrap()
                                        .gap(px(8.0))
                                        .child(
                                            text(move || state.t("last_7_days"))
                                                .text_size(px(16.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(move || state.palette().text),
                                        )
                                        .child(
                                            text(week_summary)
                                                .text_size(px(12.5))
                                                .text_color(move || state.palette().text_muted),
                                        ),
                                )
                                .child(
                                    view()
                                        .h(px(186.0))
                                        .flex_row()
                                        .items_end()
                                        .gap(px(14.0))
                                        .pt(px(16.0))
                                        .children(snap.daily_reading.into_iter().enumerate().map(
                                            |(idx, day)| {
                                                let mins = day.duration_seconds as f32 / 60.0;
                                                let bar_h = ((mins / max_day_mins) * 124.0)
                                                    .clamp(if mins > 0.0 { 6.0 } else { 3.0 }, 124.0);
                                                let is_today = idx + 1 == day_count;
                                                let day_label = if is_today {
                                                    if en { "Today".into() } else { "今天".into() }
                                                } else {
                                                    day.date
                                                        .get(5..)
                                                        .unwrap_or(&day.date)
                                                        .replace('-', "/")
                                                };
                                                let val_label = if mins >= 1.0 {
                                                    format!("{}m", mins.round() as i64)
                                                } else if day.duration_seconds > 0 {
                                                    "<1m".into()
                                                } else {
                                                    "0".into()
                                                };
                                                view()
                                                    .flex_1()
                                                    .items_center()
                                                    .gap(px(6.0))
                                                    .child(
                                                        text(val_label)
                                                            .text_size(px(11.0))
                                                            .text_color(move || {
                                                                state.palette().text_subtle
                                                            }),
                                                    )
                                                    .child(
                                                        view()
                                                            .w_full()
                                                            .max_w(px(44.0))
                                                            .h(px(bar_h))
                                                            .rounded_t(px(7.0))
                                                            .rounded_b(px(3.0))
                                                            .bg(move || {
                                                                let p = state.palette();
                                                                if is_today {
                                                                    p.accent
                                                                } else if mins > 0.0 {
                                                                    p.accent.opacity(0.62)
                                                                } else {
                                                                    p.field
                                                                }
                                                            }),
                                                    )
                                                    .child(
                                                        text(day_label)
                                                            .text_size(px(11.5))
                                                            .font_weight(if is_today {
                                                                FontWeight::SEMIBOLD
                                                            } else {
                                                                FontWeight::NORMAL
                                                            })
                                                            .text_color(move || {
                                                                let p = state.palette();
                                                                if is_today {
                                                                    p.accent
                                                                } else {
                                                                    p.text_muted
                                                                }
                                                            }),
                                                    )
                                            },
                                        )),
                                ),
                        )
                        // Chart 2: Vocabulary Learning Distribution (matching Chart 1 style)
                        .child(
                            card_box(state)
                                .p(px(22.0))
                                .gap(px(16.0))
                                .child(
                                    view()
                                        .flex_row()
                                        .items_baseline()
                                        .justify_between()
                                        .flex_wrap()
                                        .gap(px(8.0))
                                        .child(
                                            text(move || state.t("vocabulary_learning"))
                                                .text_size(px(16.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(move || state.palette().text),
                                        )
                                        .child(
                                            text(vocab_summary)
                                                .text_size(px(12.5))
                                                .text_color(move || state.palette().text_muted),
                                        ),
                                )
                                .child(
                                    view()
                                        .h(px(186.0))
                                        .flex_row()
                                        .items_end()
                                        .gap(px(14.0))
                                        .pt(px(16.0))
                                        .child(vocab_histogram_column(
                                            state,
                                            "learning",
                                            snap.vocab_learning,
                                            max_vocab_val,
                                            min_nonzero_vocab,
                                            0,
                                        ))
                                        .child(vocab_histogram_column(
                                            state,
                                            "mastered",
                                            snap.vocab_mastered,
                                            max_vocab_val,
                                            min_nonzero_vocab,
                                            1,
                                        ))
                                        .child(vocab_histogram_column(
                                            state,
                                            "total_reviews",
                                            snap.total_reviews,
                                            max_vocab_val,
                                            min_nonzero_vocab,
                                            2,
                                        )),
                                ),
                        )
                        .into_element()
                })),
        )
        .into_element()
}

fn vocab_histogram_column(
    state: AppState,
    label_key: &'static str,
    value: i64,
    max_val: i64,
    min_nonzero: i64,
    tone: u8,
) -> View {
    const MAX_BAR_H: f32 = 124.0;
    let bar_h = histogram_bar_height(value, max_val, min_nonzero, MAX_BAR_H);
    let val_label = format_thousands(value);

    view()
        .flex_1()
        .items_center()
        .gap(px(6.0))
        .child(
            text(val_label)
                .text_size(px(11.0))
                .text_color(move || state.palette().text_subtle),
        )
        .child(
            view()
                .w_full()
                .max_w(px(44.0))
                .h(px(bar_h))
                .rounded_t(px(7.0))
                .rounded_b(px(3.0))
                .bg(move || {
                    let p = state.palette();
                    if value <= 0 {
                        p.field
                    } else {
                        match tone {
                            0 => p.amber.opacity(0.68),
                            1 => p.jade.opacity(0.70),
                            _ => p.accent.opacity(0.68),
                        }
                    }
                }),
        )
        .child(
            text(move || state.t(label_key))
                .text_size(px(11.5))
                .text_color(move || state.palette().text_muted),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn histogram_bar_height_stays_linear_normally_and_monotonic_under_extreme_skew() {
        // Balanced distribution: strictly linear
        let h_hi = histogram_bar_height(100, 100, 25, 132.0);
        let h_mid = histogram_bar_height(50, 100, 25, 132.0);
        let h_lo = histogram_bar_height(25, 100, 25, 132.0);
        assert!((h_hi - 132.0).abs() < 0.1);
        assert!((h_mid - 66.0).abs() < 0.1);
        assert!((h_lo - 33.0).abs() < 0.1);

        // Extreme skew (44 vs 509 vs 11,892): remains strictly monotonic & legible
        let h_learning = histogram_bar_height(11_892, 11_892, 44, 132.0);
        let h_reviews = histogram_bar_height(509, 11_892, 44, 132.0);
        let h_mastered = histogram_bar_height(44, 11_892, 44, 132.0);
        let h_zero = histogram_bar_height(0, 11_892, 44, 132.0);
        assert!((h_learning - 132.0).abs() < 0.1);
        assert!(h_learning > h_reviews * 3.0);
        assert!(h_reviews > h_mastered + 6.0);
        assert!(h_mastered >= 10.0);
        assert_eq!(h_zero, 3.0);
    }

    #[test]
    fn format_thousands_inserts_commas_cleanly() {
        assert_eq!(format_thousands(0), "0");
        assert_eq!(format_thousands(44), "44");
        assert_eq!(format_thousands(509), "509");
        assert_eq!(format_thousands(11_892), "11,892");
        assert_eq!(format_thousands(1_234_567), "1,234,567");
    }
}
