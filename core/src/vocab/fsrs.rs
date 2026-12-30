//! FSRS-5 (Free Spaced Repetition Scheduler) engine for contextual vocabulary review.
//!
//! Uses the published FSRS-5 19-parameter defaults with 0.90 target retention and
//! zero external dependencies so desktop, mobile, and web run identical scheduling offline.

use super::models::VocabBookEntry;

/// Published FSRS-5 default weights (`w0..w18`).
const W: [f64; 19] = [
    0.40255, 1.18385, 3.173, 15.69105, 7.1949, 0.5345, 1.4604, 0.0046, 1.54575, 0.1192, 1.01925,
    1.9395, 0.11, 0.29605, 2.2698, 0.2315, 2.9898, 0.51655, 0.6621,
];

const DESIRED_RETENTION: f64 = 0.9;
const DECAY: f64 = -0.5;
/// Chosen so `(1.0 + FACTOR * 1.0).powf(DECAY) == 0.9`.
const FACTOR: f64 = 19.0 / 81.0;

pub const MINUTE_MS: i64 = 60_000;
pub const HOUR_MS: i64 = 3_600_000;
pub const DAY_MS: i64 = 86_400_000;

/// Once a Review card reaches 21 days of FSRS stability, auto-graduate it to `mastered`
/// (and `known_words`) so its inline gloss automatically disappears in the reader.
pub const MASTERY_STABILITY_DAYS: f64 = 21.0;

/// Default lightweight group size per review round so huge backlogs stay approachable.
pub const DEFAULT_REVIEW_GROUP_SIZE: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsrsRating {
    Again = 1,
    Hard = 2,
    Good = 3,
    Easy = 4,
}

impl FsrsRating {
    pub const ALL: [Self; 4] = [Self::Again, Self::Hard, Self::Good, Self::Easy];

    pub fn grade(self) -> f64 {
        self as u8 as f64
    }

    pub fn label(self, english: bool) -> &'static str {
        match (self, english) {
            (Self::Again, false) => "忘了",
            (Self::Hard, false) => "模糊",
            (Self::Good, false) => "记得",
            (Self::Easy, false) => "熟练",
            (Self::Again, true) => "Again",
            (Self::Hard, true) => "Hard",
            (Self::Good, true) => "Good",
            (Self::Easy, true) => "Easy",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FsrsState {
    #[default]
    New = 0,
    Learning = 1,
    Review = 2,
    Relearning = 3,
}

impl FsrsState {
    pub fn from_i64(value: i64) -> Self {
        match value {
            1 => Self::Learning,
            2 => Self::Review,
            3 => Self::Relearning,
            _ => Self::New,
        }
    }

    pub fn as_i64(self) -> i64 {
        self as i64
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FsrsCard {
    pub state: FsrsState,
    pub stability: f64,
    pub difficulty: f64,
    pub due_at: i64,
    pub last_review_at: Option<i64>,
    pub lapses: i64,
    pub reps: i64,
}

impl FsrsCard {
    pub fn from_entry(entry: &VocabBookEntry) -> Self {
        Self {
            state: FsrsState::from_i64(entry.fsrs_state),
            stability: entry.fsrs_stability.max(0.0),
            difficulty: entry.fsrs_difficulty.max(0.0),
            due_at: entry.fsrs_due_at,
            last_review_at: entry.fsrs_last_review_at,
            lapses: entry.fsrs_lapses.max(0),
            reps: entry.review_count.max(0),
        }
    }

    pub fn retrievability(&self, now_ms: i64) -> Option<f64> {
        if self.stability <= 0.0 {
            return None;
        }
        let last = self.last_review_at?;
        let elapsed_days = ((now_ms - last).max(0) as f64) / (DAY_MS as f64);
        Some(forgetting_curve(elapsed_days, self.stability))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FsrsScheduleResult {
    pub card: FsrsCard,
    pub interval_ms: i64,
    pub graduated_to_mastered: bool,
    pub demoted_to_learning: bool,
}

#[inline]
fn forgetting_curve(elapsed_days: f64, stability: f64) -> f64 {
    (1.0 + FACTOR * elapsed_days.max(0.0) / stability.max(0.1)).powf(DECAY)
}

#[inline]
fn init_stability(rating: FsrsRating) -> f64 {
    W[(rating as usize) - 1].max(0.1)
}

#[inline]
fn init_difficulty(rating: FsrsRating) -> f64 {
    (W[4] - (W[5] * (rating.grade() - 1.0)).exp() + 1.0).clamp(1.0, 10.0)
}

#[inline]
fn next_difficulty(difficulty: f64, rating: FsrsRating) -> f64 {
    let delta_d = -W[6] * (rating.grade() - 3.0);
    let damped = difficulty + delta_d * (10.0 - difficulty) / 9.0;
    let target = init_difficulty(FsrsRating::Easy);
    (W[7] * target + (1.0 - W[7]) * damped).clamp(1.0, 10.0)
}

#[inline]
fn short_term_stability(stability: f64, rating: FsrsRating) -> f64 {
    (stability * (W[17] * (rating.grade() - 3.0 + W[18])).exp()).max(0.1)
}

#[inline]
fn next_recall_stability(difficulty: f64, stability: f64, retrievability: f64, rating: FsrsRating) -> f64 {
    let hard_penalty = if rating == FsrsRating::Hard { W[15] } else { 1.0 };
    let easy_bonus = if rating == FsrsRating::Easy { W[16] } else { 1.0 };
    let growth = 1.0
        + W[8].exp()
            * (11.0 - difficulty)
            * stability.powf(-W[9])
            * (((1.0 - retrievability) * W[10]).exp() - 1.0)
            * hard_penalty
            * easy_bonus;
    (stability * growth).max(stability).max(0.1)
}

#[inline]
fn next_forget_stability(difficulty: f64, stability: f64, retrievability: f64) -> f64 {
    let next = W[11]
        * difficulty.powf(-W[12])
        * ((stability + 1.0).powf(W[13]) - 1.0)
        * ((1.0 - retrievability) * W[14]).exp();
    next.min(stability).max(0.1)
}

#[inline]
fn stability_to_days(stability: f64) -> i64 {
    let raw = stability / FACTOR * (DESIRED_RETENTION.powf(1.0 / DECAY) - 1.0);
    raw.round().clamp(1.0, 36_500.0) as i64
}

fn schedule_raw(card: &FsrsCard, rating: FsrsRating, now_ms: i64) -> (FsrsCard, i64) {
    let is_uninitialized = card.state == FsrsState::New || card.stability <= 0.0 || card.difficulty <= 0.0;
    let elapsed_days = card
        .last_review_at
        .map(|last| ((now_ms - last).max(0) as f64) / (DAY_MS as f64))
        .unwrap_or(0.0);

    let (next_stability, next_difficulty, next_state, next_lapses, interval_ms) = if is_uninitialized {
        let s = init_stability(rating);
        let d = init_difficulty(rating);
        match rating {
            FsrsRating::Again => (s, d, FsrsState::Learning, card.lapses, 10 * MINUTE_MS),
            FsrsRating::Hard => (s, d, FsrsState::Learning, card.lapses, 12 * HOUR_MS),
            FsrsRating::Good => (
                s,
                d,
                FsrsState::Review,
                card.lapses,
                stability_to_days(s) * DAY_MS,
            ),
            FsrsRating::Easy => {
                let good_days = stability_to_days(init_stability(FsrsRating::Good));
                let days = stability_to_days(s).max(good_days + 1);
                (s, d, FsrsState::Review, card.lapses, days * DAY_MS)
            }
        }
    } else {
        let r = forgetting_curve(elapsed_days, card.stability);
        let d = next_difficulty(card.difficulty, rating);
        let same_day = elapsed_days < 1.0;

        match rating {
            FsrsRating::Again => {
                let s = if same_day && card.state != FsrsState::Review {
                    short_term_stability(card.stability, rating).min(card.stability)
                } else {
                    next_forget_stability(card.difficulty, card.stability, r)
                };
                let lapses = if card.state == FsrsState::Review {
                    card.lapses + 1
                } else {
                    card.lapses
                };
                let state = if card.state == FsrsState::Learning {
                    FsrsState::Learning
                } else {
                    FsrsState::Relearning
                };
                (s, d, state, lapses, 10 * MINUTE_MS)
            }
            FsrsRating::Hard => {
                let s = if same_day {
                    short_term_stability(card.stability, rating)
                } else {
                    next_recall_stability(card.difficulty, card.stability, r, rating)
                };
                if card.state == FsrsState::Learning || card.state == FsrsState::Relearning {
                    (s, d, card.state, card.lapses, 12 * HOUR_MS)
                } else {
                    let days = stability_to_days(s);
                    (s, d, FsrsState::Review, card.lapses, days * DAY_MS)
                }
            }
            FsrsRating::Good => {
                let s = if same_day {
                    short_term_stability(card.stability, rating)
                } else {
                    next_recall_stability(card.difficulty, card.stability, r, rating)
                };
                let days = stability_to_days(s);
                (s, d, FsrsState::Review, card.lapses, days * DAY_MS)
            }
            FsrsRating::Easy => {
                let s = if same_day {
                    short_term_stability(card.stability, rating)
                } else {
                    next_recall_stability(card.difficulty, card.stability, r, rating)
                };
                let good_s = if same_day {
                    short_term_stability(card.stability, FsrsRating::Good)
                } else {
                    next_recall_stability(card.difficulty, card.stability, r, FsrsRating::Good)
                };
                let days = stability_to_days(s).max(stability_to_days(good_s) + 1);
                (s, d, FsrsState::Review, card.lapses, days * DAY_MS)
            }
        }
    };

    let next_card = FsrsCard {
        state: next_state,
        stability: next_stability,
        difficulty: next_difficulty,
        due_at: now_ms.saturating_add(interval_ms),
        last_review_at: Some(now_ms),
        lapses: next_lapses,
        reps: card.reps + 1,
    };
    (next_card, interval_ms)
}

/// Computes the next FSRS-5 state and mastery transition for a review rating.
pub fn schedule(
    card: &FsrsCard,
    current_status: &str,
    rating: FsrsRating,
    now_ms: i64,
) -> FsrsScheduleResult {
    let (next_card, interval_ms) = schedule_raw(card, rating, now_ms);
    let reaches_mastery = next_card.state == FsrsState::Review
        && matches!(rating, FsrsRating::Good | FsrsRating::Easy)
        && next_card.stability >= MASTERY_STABILITY_DAYS;
    let graduated_to_mastered = current_status != "mastered" && reaches_mastery;
    let demoted_to_learning = current_status == "mastered" && rating == FsrsRating::Again;

    FsrsScheduleResult {
        card: next_card,
        interval_ms,
        graduated_to_mastered,
        demoted_to_learning,
    }
}

/// Previews the 4 FSRS button labels + next review intervals for the current card.
pub fn preview_intervals(
    card: &FsrsCard,
    now_ms: i64,
    english: bool,
) -> [(FsrsRating, String); 4] {
    [
        FsrsRating::Again,
        FsrsRating::Hard,
        FsrsRating::Good,
        FsrsRating::Easy,
    ]
    .map(|rating| {
        let (_, interval_ms) = schedule_raw(card, rating, now_ms);
        (rating, format_interval(interval_ms, english))
    })
}

pub fn format_interval(interval_ms: i64, english: bool) -> String {
    let ms = interval_ms.max(MINUTE_MS);
    if ms < HOUR_MS {
        let mins = (ms / MINUTE_MS).max(1);
        return if english {
            format!("{mins}m")
        } else {
            format!("{mins}分钟")
        };
    }
    if ms < DAY_MS {
        let hours = (ms / HOUR_MS).max(1);
        return if english {
            format!("{hours}h")
        } else {
            format!("{hours}小时")
        };
    }
    let days = ((ms as f64) / (DAY_MS as f64)).round() as i64;
    if days < 30 {
        return if english {
            format!("{days}d")
        } else {
            format!("{days}天")
        };
    }
    if days < 365 {
        let months = (days as f64) / 30.0;
        let rounded = (months * 10.0).round() / 10.0;
        return if (rounded.fract()).abs() < 0.05 {
            if english {
                format!("{}mo", rounded as i64)
            } else {
                format!("{}个月", rounded as i64)
            }
        } else if english {
            format!("{rounded:.1}mo")
        } else {
            format!("{rounded:.1}个月")
        };
    }
    let years = (days as f64) / 365.0;
    if english {
        format!("{years:.1}y")
    } else {
        format!("{years:.1}年")
    }
}

/// Returns the current wall-clock time as Unix epoch milliseconds.
pub fn now_epoch_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Returns whether a vocabulary entry is currently due for spaced repetition review.
pub fn is_due(entry: &VocabBookEntry, now_ms: i64) -> bool {
    entry.status == "learning" && (entry.fsrs_due_at <= 0 || entry.fsrs_due_at <= now_ms)
}

/// Builds a prioritized review queue of due lemmas:
/// overdue scheduled cards first (earliest due first), followed by brand-new cards (oldest first).
pub fn build_due_queue(entries: &[VocabBookEntry], now_ms: i64) -> Vec<String> {
    let mut overdue: Vec<&VocabBookEntry> = entries
        .iter()
        .filter(|entry| entry.status == "learning" && entry.fsrs_due_at > 0 && entry.fsrs_due_at <= now_ms)
        .collect();
    overdue.sort_by_key(|entry| (entry.fsrs_due_at, entry.created_at));

    let mut fresh: Vec<&VocabBookEntry> = entries
        .iter()
        .filter(|entry| entry.status == "learning" && entry.fsrs_due_at <= 0)
        .collect();
    fresh.sort_by_key(|entry| entry.created_at);

    overdue
        .into_iter()
        .chain(fresh)
        .map(|entry| entry.lemma.clone())
        .collect()
}

/// Builds a fallback review queue when no cards are strictly due (early practice),
/// sorted by soonest due timestamp first.
pub fn build_early_review_queue(entries: &[VocabBookEntry]) -> Vec<String> {
    let mut learning: Vec<&VocabBookEntry> = entries
        .iter()
        .filter(|entry| entry.status == "learning")
        .collect();
    learning.sort_by_key(|entry| (entry.fsrs_due_at, entry.created_at));
    learning.into_iter().map(|entry| entry.lemma.clone()).collect()
}

/// Formats a compact FSRS schedule badge for list cards (e.g. `待复习`, `3天后复习`, `稳定度 24天`).
pub fn format_schedule_badge(entry: &VocabBookEntry, now_ms: i64, english: bool) -> String {
    if entry.status == "mastered" {
        if entry.fsrs_stability >= 1.0 {
            let days = entry.fsrs_stability.round() as i64;
            return if english {
                format!("Stability {days}d")
            } else {
                format!("稳定度 {days}天")
            };
        }
        return if english {
            "Mastered".to_string()
        } else {
            "已掌握".to_string()
        };
    }
    if is_due(entry, now_ms) {
        if entry.fsrs_due_at <= 0 && entry.review_count == 0 {
            return if english {
                "New · Due".to_string()
            } else {
                "新词 · 待复习".to_string()
            };
        }
        return if english {
            "Due now".to_string()
        } else {
            "待复习".to_string()
        };
    }
    let remaining = entry.fsrs_due_at - now_ms;
    let span = format_interval(remaining, english);
    if english {
        format!("In {span}")
    } else {
        format!("{span}后复习")
    }
}

/// Compact row status text + whether the word is currently due (accent dot).
pub fn format_compact_status(entry: &VocabBookEntry, now_ms: i64, english: bool) -> (String, bool) {
    if entry.status == "mastered" {
        return (
            if english {
                "Mastered".to_string()
            } else {
                "已掌握".to_string()
            },
            false,
        );
    }
    if is_due(entry, now_ms) {
        if entry.fsrs_due_at <= 0 && entry.review_count == 0 {
            return (
                if english {
                    "New".to_string()
                } else {
                    "新词".to_string()
                },
                true,
            );
        }
        return (
            if english {
                "Due".to_string()
            } else {
                "待复习".to_string()
            },
            true,
        );
    }
    let remaining = entry.fsrs_due_at - now_ms;
    let span = format_interval(remaining, english);
    (
        if english {
            format!("In {span}")
        } else {
            format!("{span}后")
        },
        false,
    )
}

/// Visually emphasizes the target word inside its original book context sentence
/// (e.g., `In the hush of 【solitude】, every word rests.`) so recall stays anchored to context.
pub fn highlight_word_in_sentence(sentence: &str, word: &str, lemma: &str) -> String {
    let trimmed = sentence.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let candidates: Vec<String> = [word.trim(), lemma.trim()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .collect();
    if candidates.is_empty() {
        return trimmed.to_string();
    }

    let bytes = trimmed.as_bytes();
    let mut out = String::with_capacity(trimmed.len() + 8);
    let mut idx = 0usize;
    let mut highlighted = false;

    while idx < bytes.len() {
        if bytes[idx].is_ascii_alphabetic() {
            let start = idx;
            while idx < bytes.len() && (bytes[idx].is_ascii_alphabetic() || bytes[idx] == b'\'' || bytes[idx] == b'-') {
                idx += 1;
            }
            let token = &trimmed[start..idx];
            let lower = token.to_ascii_lowercase();
            let matched = candidates.iter().any(|cand| {
                lower == *cand
                    || (cand.len() >= 4
                        && lower.starts_with(cand.as_str())
                        && lower.len() <= cand.len() + 4)
            });
            if matched {
                out.push('【');
                out.push_str(token);
                out.push('】');
                highlighted = true;
            } else {
                out.push_str(token);
            }
        } else {
            let ch = trimmed[idx..].chars().next().unwrap();
            out.push(ch);
            idx += ch.len_utf8();
        }
    }

    if highlighted {
        out
    } else {
        trimmed.to_string()
    }
}

/// Parses a Chinese/English dictionary gloss string into `(pos, meaning)` rows,
/// splitting each part-of-speech section (`n.`, `v.`, `adj.`, `adv.`, `vt.`, `vi.`, etc.)
/// onto its own row so wrapped lines can hang-indent cleanly under the meaning text.
pub fn parse_gloss_pos_rows(raw: &str) -> Vec<(String, String)> {
    const POS_TAGS: &[&str] = &[
        "vt. & vi.",
        "vi. & vt.",
        "vt./vi.",
        "vi./vt.",
        "n./v.",
        "v./n.",
        "adj./adv.",
        "adv./adj.",
        "interj.",
        "link-v.",
        "modal.",
        "prep.",
        "conj.",
        "pron.",
        "abbr.",
        "pref.",
        "comb.",
        "adj.",
        "adv.",
        "art.",
        "aux.",
        "num.",
        "det.",
        "int.",
        "phr.",
        "vbl.",
        "vt.",
        "vi.",
        "pl.",
        "ad.",
        "n.",
        "v.",
        "a.",
    ];

    /// Matches a POS tag at byte offset `idx`, accepting both ASCII `.` (`U+002E`) and
    /// full-width `．` (`U+FF0E`, common in Chinese dictionary entries like `n．` / `adj．`).
    fn match_pos_at(s: &str, idx: usize) -> Option<(&'static str, usize)> {
        let rest = &s[idx..];
        for &tag in POS_TAGS {
            let mut rest_chars = rest.char_indices();
            let mut matched = true;
            let mut end_rel = 0usize;
            for expected in tag.chars() {
                let Some((pos, actual)) = rest_chars.next() else {
                    matched = false;
                    break;
                };
                let ok = if expected == '.' {
                    actual == '.' || actual == '．'
                } else {
                    actual.to_ascii_lowercase() == expected
                };
                if !ok {
                    matched = false;
                    break;
                }
                end_rel = pos + actual.len_utf8();
            }
            if !matched {
                continue;
            }
            // Ensure the character right after the tag isn't an ASCII letter or dot
            // (avoids splitting inside abbreviations like `e.g.` or `a.m.`).
            let after = &rest[end_rel..];
            let next_char = after.chars().next();
            if matches!(next_char, Some(ch) if ch.is_ascii_alphabetic() || ch == '.' || ch == '．')
            {
                continue;
            }
            return Some((tag, idx + end_rel));
        }
        None
    }

    fn is_boundary_before(s: &str, idx: usize) -> bool {
        if idx == 0 {
            return true;
        }
        match s[..idx].chars().next_back() {
            Some(ch) => {
                ch.is_whitespace()
                    || matches!(
                        ch,
                        ';' | '；'
                            | '。'
                            | '，'
                            | ','
                            | '）'
                            | ')'
                            | '】'
                            | ']'
                            | '》'
                            | '\n'
                            | '\r'
                    )
            }
            None => true,
        }
    }

    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    // Scan for all valid POS tag start offsets.
    let mut hits: Vec<(usize, usize, String)> = Vec::new();
    let mut idx = 0usize;
    while idx < trimmed.len() {
        if is_boundary_before(trimmed, idx) {
            if let Some((tag, end)) = match_pos_at(trimmed, idx) {
                hits.push((idx, end, tag.to_string()));
                idx = end;
                continue;
            }
        }
        let ch = trimmed[idx..].chars().next().unwrap();
        idx += ch.len_utf8();
    }

    if hits.is_empty() {
        return vec![(String::new(), trimmed.to_string())];
    }

    let clean_segment = |seg: &str| -> String {
        let trimmed = seg
            .trim()
            .trim_start_matches(|c: char| matches!(c, ';' | '；' | ':' | '：' | ' ' | '\t'))
            .trim_end_matches(|c: char| matches!(c, ';' | '；' | ' ' | '\t' | '\n' | '\r'))
            .trim();
        let mut out = String::with_capacity(trimmed.len());
        let mut prev_semi = false;
        for ch in trimmed.chars() {
            if matches!(ch, ';' | '；') {
                if !prev_semi {
                    out.push(ch);
                    prev_semi = true;
                }
            } else {
                prev_semi = false;
                out.push(ch);
            }
        }
        out
    };

    let mut rows: Vec<(String, String)> = Vec::new();
    let leading = clean_segment(&trimmed[..hits[0].0]);
    if !leading.is_empty() {
        rows.push((String::new(), leading));
    }

    for i in 0..hits.len() {
        let (_, tag_end, ref tag) = hits[i];
        let body_end = hits.get(i + 1).map(|h| h.0).unwrap_or(trimmed.len());
        let body = clean_segment(&trimmed[tag_end..body_end]);
        if !body.is_empty() {
            rows.push((tag.clone(), body));
        }
    }

    if rows.is_empty() {
        rows.push((String::new(), trimmed.to_string()));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_entry(lemma: &str, status: &str, due_at: i64, created_at: i64) -> VocabBookEntry {
        VocabBookEntry {
            lemma: lemma.to_string(),
            word: lemma.to_string(),
            gloss: Some("释义".to_string()),
            level: Some(3),
            context_sentence: Some(format!("A sentence with {lemma} inside.")),
            book_id: Some("book-1".to_string()),
            book_title: Some("Sample Book".to_string()),
            status: status.to_string(),
            review_count: if due_at > 0 { 1 } else { 0 },
            fsrs_state: if due_at > 0 { 2 } else { 0 },
            fsrs_stability: if due_at > 0 { 3.0 } else { 0.0 },
            fsrs_difficulty: if due_at > 0 { 5.0 } else { 0.0 },
            fsrs_due_at: due_at,
            fsrs_last_review_at: if due_at > 0 { Some(due_at - DAY_MS) } else { None },
            fsrs_lapses: 0,
            created_at,
            updated_at: created_at,
        }
    }

    #[test]
    fn new_card_intervals_are_strictly_monotonic() {
        let now = 1_700_000_000_000;
        let card = FsrsCard::default();
        let again = schedule(&card, "learning", FsrsRating::Again, now);
        let hard = schedule(&card, "learning", FsrsRating::Hard, now);
        let good = schedule(&card, "learning", FsrsRating::Good, now);
        let easy = schedule(&card, "learning", FsrsRating::Easy, now);

        assert!(again.interval_ms < hard.interval_ms);
        assert!(hard.interval_ms < good.interval_ms);
        assert!(good.interval_ms < easy.interval_ms);
        assert_eq!(again.card.state, FsrsState::Learning);
        assert_eq!(good.card.state, FsrsState::Review);
        assert_eq!(easy.card.state, FsrsState::Review);
        assert!((1.0..=10.0).contains(&again.card.difficulty));
        assert!((1.0..=10.0).contains(&easy.card.difficulty));
    }

    #[test]
    fn repeated_good_reviews_grow_stability_and_auto_master() {
        let mut now = 1_700_000_000_000;
        let mut card = FsrsCard::default();
        let mut mastered = false;

        for _ in 0..5 {
            let res = schedule(&card, "learning", FsrsRating::Good, now);
            assert!(res.card.stability >= card.stability);
            card = res.card;
            now = card.due_at;
            if res.graduated_to_mastered {
                mastered = true;
                break;
            }
        }
        assert!(
            mastered && card.stability >= MASTERY_STABILITY_DAYS,
            "expected Good reviews to graduate to mastered (>=21d), got stability={}",
            card.stability
        );
    }

    #[test]
    fn lapse_on_review_card_shrinks_stability_and_increments_lapses() {
        let now = 1_700_000_000_000;
        let card = FsrsCard {
            state: FsrsState::Review,
            stability: 12.0,
            difficulty: 5.2,
            due_at: now,
            last_review_at: Some(now - 12 * DAY_MS),
            lapses: 0,
            reps: 3,
        };
        let res = schedule(&card, "learning", FsrsRating::Again, now);
        assert_eq!(res.card.state, FsrsState::Relearning);
        assert_eq!(res.card.lapses, 1);
        assert!(res.card.stability < card.stability);
        assert_eq!(res.interval_ms, 10 * MINUTE_MS);
    }

    #[test]
    fn due_queue_orders_overdue_before_new_and_skips_future_and_mastered() {
        let now = 10_000 * DAY_MS;
        let entries = vec![
            sample_entry("future", "learning", now + 2 * DAY_MS, 1),
            sample_entry("fresh_newer", "learning", 0, 20),
            sample_entry("overdue_old", "learning", now - 3 * DAY_MS, 5),
            sample_entry("mastered_word", "mastered", now - DAY_MS, 2),
            sample_entry("overdue_recent", "learning", now - DAY_MS, 6),
            sample_entry("fresh_older", "learning", 0, 10),
        ];
        let queue = build_due_queue(&entries, now);
        assert_eq!(
            queue,
            vec!["overdue_old", "overdue_recent", "fresh_older", "fresh_newer"]
        );
    }

    #[test]
    fn highlight_word_in_sentence_marks_inflected_matches() {
        let sentence = "She lingered in quiet solitude by the harbor.";
        assert_eq!(
            highlight_word_in_sentence(sentence, "solitude", "solitude"),
            "She lingered in quiet 【solitude】 by the harbor."
        );
        let inflected = "The waves lingered softly against the pier.";
        assert_eq!(
            highlight_word_in_sentence(inflected, "linger", "linger"),
            "The waves 【lingered】 softly against the pier."
        );
    }

    #[test]
    fn format_interval_supports_chinese_and_english() {
        assert_eq!(format_interval(10 * MINUTE_MS, false), "10分钟");
        assert_eq!(format_interval(10 * MINUTE_MS, true), "10m");
        assert_eq!(format_interval(12 * HOUR_MS, false), "12小时");
        assert_eq!(format_interval(4 * DAY_MS, false), "4天");
        assert_eq!(format_interval(45 * DAY_MS, true), "1.5mo");
    }

    #[test]
    fn parse_gloss_pos_rows_splits_each_part_of_speech_cleanly() {
        let stereotype = "n. 模式化的思想，老一套；公式化人物；铅版，铅版浇铸，铅版印刷；v. 对……形成刻板的看法，（尤指）对……有成见；使用铅版";
        assert_eq!(
            parse_gloss_pos_rows(stereotype),
            vec![
                (
                    "n.".to_string(),
                    "模式化的思想，老一套；公式化人物；铅版，铅版浇铸，铅版印刷".to_string()
                ),
                (
                    "v.".to_string(),
                    "对……形成刻板的看法，（尤指）对……有成见；使用铅版".to_string()
                ),
            ]
        );

        let sacred = "adj.神的，神圣的；宗教的，宗教性的；受尊重的，受崇敬的；不可侵犯的，不容干涉的";
        assert_eq!(
            parse_gloss_pos_rows(sacred),
            vec![(
                "adj.".to_string(),
                "神的，神圣的；宗教的，宗教性的；受尊重的，受崇敬的；不可侵犯的，不容干涉的"
                    .to_string()
            )]
        );

        let nod = "v. 打盹，打瞌睡；上下晃动；（足球中）顶（球）；一时疏忽；点头，点头示意;; n. 点头，点头同意；被选中，得到许可；打盹；摆动\nv. 点头；打瞌睡；摇动（nod 的过去式）\nadj. 点头的，低垂的；昏昏欲睡的； v. 点头；打盹；摆动（nod 的ing 形式）";
        assert_eq!(
            parse_gloss_pos_rows(nod),
            vec![
                (
                    "v.".to_string(),
                    "打盹，打瞌睡；上下晃动；（足球中）顶（球）；一时疏忽；点头，点头示意"
                        .to_string()
                ),
                (
                    "n.".to_string(),
                    "点头，点头同意；被选中，得到许可；打盹；摆动".to_string()
                ),
                ("v.".to_string(), "点头；打瞌睡；摇动（nod 的过去式）".to_string()),
                ("adj.".to_string(), "点头的，低垂的；昏昏欲睡的".to_string()),
                ("v.".to_string(), "点头；打盹；摆动（nod 的ing 形式）".to_string()),
            ]
        );

        assert_eq!(
            parse_gloss_pos_rows("批评"),
            vec![(String::new(), "批评".to_string())]
        );

        let combined = "vt. & vi. 震动；摇摆；n. 振动";
        assert_eq!(
            parse_gloss_pos_rows(combined),
            vec![
                ("vt. & vi.".to_string(), "震动；摇摆".to_string()),
                ("n.".to_string(), "振动".to_string()),
            ]
        );

        let fullwidth = "v. 含混不清地说话；n. 诽谤；污点\nn．侮辱性言论：恶意言论。；v．含糊地发音：发音模糊。\nadj．有伙伴的";
        assert_eq!(
            parse_gloss_pos_rows(fullwidth),
            vec![
                ("v.".to_string(), "含混不清地说话".to_string()),
                ("n.".to_string(), "诽谤；污点".to_string()),
                ("n.".to_string(), "侮辱性言论：恶意言论。".to_string()),
                ("v.".to_string(), "含糊地发音：发音模糊。".to_string()),
                ("adj.".to_string(), "有伙伴的".to_string()),
            ]
        );
    }
}
