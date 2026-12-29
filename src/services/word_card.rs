//! Offline dictionary word-card presentation & bounded context-sentence extraction.

use readwise_core::vocab::annotate::MARK_SEP;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WordCardContent {
    pub phonetic: String,
    pub part_of_speech: String,
    pub senses: Vec<String>,
}

/// Strip any stray internal highlight separator (`\u{E001}<color>`) from a gloss string.
pub fn sanitize_gloss(raw: &str) -> &str {
    raw.split(MARK_SEP).next().unwrap_or(raw).trim()
}

pub fn lookup_content(word: &str, lemma: &str, gloss: &str) -> WordCardContent {
    let gloss = sanitize_gloss(gloss);
    let entry = readwise_core::vocab::dictionary::lookup(word, lemma);
    let mut part_of_speech = Vec::new();
    let translation = entry.as_ref().map_or(gloss, |entry| entry.translation);
    let mut meanings = translation
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() {
                return None;
            }
            let (pos, meaning) = line.split_once(". ").unwrap_or(("", line));
            let has_pos = matches!(
                pos,
                "n" | "v"
                    | "vt"
                    | "vi"
                    | "adj"
                    | "adv"
                    | "prep"
                    | "pron"
                    | "conj"
                    | "num"
                    | "art"
                    | "aux"
                    | "abbr"
                    | "int"
                    | "a"
            );
            if has_pos {
                let pos = format!("{pos}.");
                if !part_of_speech.contains(&pos) {
                    part_of_speech.push(pos);
                }
                Some(meaning.to_string())
            } else {
                Some(line.to_string())
            }
        })
        .collect::<Vec<_>>();
    let gloss = gloss.trim();
    if !gloss.is_empty() && !translation.contains(gloss) {
        meanings.insert(0, gloss.to_string());
    }
    let phonetic = entry
        .as_ref()
        .filter(|entry| !entry.phonetic.is_empty())
        .map_or_else(String::new, |entry| {
            if entry.headword.eq_ignore_ascii_case(word) {
                format!("/{}/", entry.phonetic)
            } else {
                format!("{}  /{}/", entry.headword, entry.phonetic)
            }
        });
    WordCardContent {
        phonetic,
        part_of_speech: part_of_speech.join(" / "),
        senses: meanings,
    }
}

/// Extract the sentence containing `offset` in `text`, bounded to ~360 characters.
pub fn context_sentence(text: &str, offset: usize) -> String {
    let mut offset = offset.min(text.len());
    while offset > 0 && !text.is_char_boundary(offset) {
        offset -= 1;
    }
    let boundary = |ch: char| matches!(ch, '.' | '!' | '?' | '。' | '！' | '？' | '\n');
    let start = text[..offset]
        .rfind(boundary)
        .map_or(0, |i| i + text[i..].chars().next().unwrap().len_utf8());
    let end = text[offset..].find(boundary).map_or(text.len(), |i| {
        let i = offset + i;
        i + text[i..].chars().next().unwrap().len_utf8()
    });
    let left = text[start..offset]
        .char_indices()
        .rev()
        .nth(140)
        .map_or(start, |(i, _)| start + i);
    let right = text[offset..end]
        .char_indices()
        .nth(220)
        .map_or(end, |(i, _)| offset + i);
    format!(
        "{}{}{}",
        if left > start { "…" } else { "" },
        text[left..right].trim(),
        if right < end { "…" } else { "" }
    )
}
