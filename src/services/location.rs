//! Persistent reading location (`v3:<chapter>:<block>:<source_byte>`) compatible with `readwise-makepad`.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ReaderLocation {
    pub chapter: usize,
    pub block: usize,
    pub scroll: f64,
    pub source: Option<usize>,
}

impl ReaderLocation {
    pub fn encode(self) -> String {
        let scroll = if self.scroll.is_finite() {
            self.scroll
        } else {
            0.0
        };
        if let Some(source) = self.source {
            format!("v3:{}:{}:{source}", self.chapter, self.block)
        } else {
            format!("v2:{}:{}:{scroll}", self.chapter, self.block)
        }
    }

    pub fn decode(value: &str, chapter_count: usize) -> Self {
        let legacy = || {
            value
                .parse::<usize>()
                .ok()
                .filter(|chapter| *chapter < chapter_count)
                .map(|chapter| Self {
                    chapter,
                    ..Self::default()
                })
                .unwrap_or_default()
        };
        let v3 = value.starts_with("v3:");
        let Some(encoded) = value
            .strip_prefix("v2:")
            .or_else(|| value.strip_prefix("v3:"))
        else {
            return legacy();
        };
        let mut fields = encoded.split(':');
        let Some(chapter) = fields.next().and_then(|f| f.parse::<usize>().ok()) else {
            return legacy();
        };
        let Some(block) = fields.next().and_then(|f| f.parse::<usize>().ok()) else {
            return legacy();
        };
        let Some(position) = fields.next() else {
            return legacy();
        };
        let source = if v3 { position.parse::<usize>().ok() } else { None };
        if v3 && source.is_none() {
            return legacy();
        }
        let Some(scroll) = (if v3 {
            Some(0.0)
        } else {
            position.parse::<f64>().ok()
        }) else {
            return legacy();
        };
        if fields.next().is_some() || chapter >= chapter_count || !scroll.is_finite() {
            return legacy();
        }
        Self {
            chapter,
            block,
            scroll,
            source,
        }
    }
}

pub fn bookmark_covers_location(bookmark: ReaderLocation, current: ReaderLocation) -> bool {
    bookmark.chapter == current.chapter
        && bookmark.block == current.block
        && bookmark
            .source
            .zip(current.source)
            .is_none_or(|(saved, now)| saved.abs_diff(now) < 256)
}

pub const NOTE_EXTRA_SEPARATOR: &str = "\n\n[readwise-note-extra]\n\n";

pub fn format_note_content(quote: &str, extra: &str) -> String {
    let quote = quote.trim();
    let extra = extra.trim();
    match (quote.is_empty(), extra.is_empty()) {
        (true, true) => String::new(),
        (false, true) => quote.to_string(),
        (true, false) => extra.to_string(),
        (false, false) => format!("{quote}{NOTE_EXTRA_SEPARATOR}{extra}"),
    }
}

pub fn split_note_content(content: &str) -> (&str, &str) {
    content
        .split_once(NOTE_EXTRA_SEPARATOR)
        .map(|(quote, extra)| (quote.trim(), extra.trim()))
        .unwrap_or((content.trim(), ""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn location_round_trips_v3_and_v2() {
        let loc = ReaderLocation {
            chapter: 2,
            block: 15,
            scroll: 0.0,
            source: Some(128),
        };
        assert_eq!(loc.encode(), "v3:2:15:128");
        assert_eq!(ReaderLocation::decode(&loc.encode(), 5), loc);
        assert_eq!(
            ReaderLocation::decode("3", 5),
            ReaderLocation {
                chapter: 3,
                ..Default::default()
            }
        );
    }
}
