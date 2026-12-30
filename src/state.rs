//! Centralized reactive application state (`AppState`) provided via NSH context.
//! Every signal updates fine-grained subscribers on the engine thread while heavy DB,
//! parsing, math, TTS, LAN, and AI work runs off-thread.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use nsh_core::prelude::*;
use readwise_core::ai::{AiSettings, normalize_chat_endpoint};
use readwise_core::books::epub_meta::{ChapterInfo, TocEntry, is_blank_pdf_page};
use readwise_core::books::models::BookShelfItem;
use readwise_core::books::{AnchoredNote, Bookmark, Highlight};
use readwise_core::local_ai::{LOCAL_MODEL_ALIAS, LocalAiSession, LocalAiSettings};
use readwise_core::notes::models::Note;
use readwise_core::settings::{
    AppLanguage, EnglishLevel, PronunciationAccent, ReaderSettings, ReaderTheme,
};
use readwise_core::skills::models::Skill;
use readwise_core::statistics::models::StatisticsSnapshot;
use readwise_core::themes::ColorTheme;
use readwise_core::threads::models::{ThreadMessage, ThreadRole};
use readwise_core::vocab::dictionary::detect_dominant_domain;
use readwise_core::vocab::fsrs::{
    DEFAULT_REVIEW_GROUP_SIZE, FsrsRating, build_due_queue, build_early_review_queue, now_epoch_ms,
};
use readwise_core::vocab::lemma::{lemmatize, normalize_token, word_level};
use readwise_core::vocab::models::{VocabBookAddInput, VocabBookEntry};
use readwise_core::vocab::reader_lexicon::ReaderLexicon;

use crate::palette::{AppPalette, highlight_color_name_for_slot, next_distinct_note_color};
use crate::services::ai_client::{ActiveAiStream, AiMessage, AiRequest, AiStreamEvent, start_stream};
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
use crate::services::db::LOCAL_AI_MANAGER;
use crate::services::db::{fire_db, get_db_sync, open_db, run_db, run_off_thread};
use crate::services::html_blocks::{
    BlockKind, MathAssets, ReaderBlock, parse_chapter_blocks_with_notes, resolve_toc_target_block,
};
use crate::services::lan_transfer::{LanTransfer, TransferNotice};
use crate::services::location::{ReaderLocation, bookmark_covers_location, format_note_content};
use crate::services::reading_aids::{
    build_chapter_ai_context, collect_books_in_folder, detect_media_reference,
    extract_table_chart, find_referenced_block,
};
use crate::services::sample_chapter::build_sample_chapters;
use crate::services::tts::speak_text;
use crate::services::word_card::{WordCardContent, lookup_content, sanitize_gloss};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AppPage {
    #[default]
    Library,
    Reader,
    Notes,
    Vocab,
    Statistics,
    Chat,
    Skills,
    Themes,
    Settings,
    ReadingHome,
    Profile,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ShelfFilter {
    #[default]
    All,
    WantToRead,
    Reading,
    Completed,
    Tag(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VocabFilter {
    #[default]
    All,
    Due,
    Learning,
    Mastered,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReaderPopover {
    #[default]
    None,
    Toc,
    Bookmarks,
    Notes,
    Search,
    Customise,
    Tools,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CustomiseTab {
    #[default]
    Theme,
    Text,
    Glosses,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FocusStyle {
    /// Dim surrounding paragraphs so the active paragraph stands out effortlessly.
    #[default]
    Dim,
    /// Highlight the active paragraph with a warm stationery card & left accent bar.
    Highlight,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FootnotePreviewState {
    pub label: String,
    pub text: String,
    pub target_chapter: usize,
    pub target_block: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TablePreviewState {
    pub title: String,
    pub block: ReaderBlock,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToastMessage {
    pub id: u64,
    pub text: String,
    pub is_error: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanSessionState {
    pub active: bool,
    pub urls: Vec<String>,
    pub status: String,
    pub received_count: usize,
}

impl Default for LanSessionState {
    fn default() -> Self {
        Self {
            active: false,
            urls: Vec::new(),
            status: String::new(),
            received_count: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatMsg {
    pub is_user: bool,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WordCardState {
    pub word: String,
    pub lemma: String,
    pub gloss: String,
    pub context: String,
    pub content: WordCardContent,
    pub hint: String,
    pub copied: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReaderSelectionState {
    pub text: String,
    pub block_index: usize,
    pub start_char: usize,
    pub end_char: usize,
    pub context: String,
    /// Bounding box of the selected text in root-window coordinates (used to anchor the floating toolbar).
    pub page_bounds: Option<Bounds<Points>>,
    pub ai_mode: bool,
    pub more_open: bool,
    pub ai_input: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NoteComposerState {
    pub quote: String,
    pub extra: String,
    pub selection_range: Option<(usize, usize, usize, usize)>,
    pub color: String,
    pub page_bounds: Option<Bounds<Points>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReaderSearchHit {
    pub chapter: usize,
    pub block: usize,
    pub excerpt: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LightboxImage {
    FilePath(String),
    PngBytes(Arc<Vec<u8>>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct VocabReviewState {
    pub queue: Vec<String>,
    pub cursor: usize,
    pub revealed: bool,
    pub selected_rating: usize, // 0=Again, 1=Hard, 2=Good, 3=Easy
    pub reviewed_count: usize,
    pub newly_mastered: usize,
    pub finished: bool,
}

/// Cheap cloneable handle to the active `OpenBookState` (avoids cloning chapters/lexicon),
/// paired with a lock-free-feeling `block_cache` + background neighbor prefetcher so both
/// intra-chapter and cross-chapter / PDF page turns happen in < 0.1ms on the UI thread.
#[derive(Clone)]
pub struct OpenBookHandle {
    pub rev: u64,
    pub inner: Arc<RwLock<OpenBookState>>,
    pub block_cache: Arc<Mutex<HashMap<(usize, bool), Arc<[ReaderBlock]>>>>,
}

impl PartialEq for OpenBookHandle {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner) && self.rev == other.rev
    }
}

impl OpenBookHandle {
    pub fn new(state: OpenBookState) -> Self {
        Self {
            rev: 1,
            inner: Arc::new(RwLock::new(state)),
            block_cache: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn bumped(&self) -> Self {
        Self {
            rev: self.rev.wrapping_add(1),
            inner: self.inner.clone(),
            block_cache: self.block_cache.clone(),
        }
    }

    pub fn clear_block_cache(&self) {
        if let Ok(mut g) = self.block_cache.lock() {
            g.clear();
        }
    }

    /// Return cached `Arc<[ReaderBlock]>` for `(chapter_idx, gloss_enabled)`, building it
    /// under a shared read lock on cache miss so background prefetchers never block UI reads.
    pub fn chapter_blocks_cached(
        &self,
        chapter_idx: usize,
        gloss_enabled: bool,
    ) -> Arc<[ReaderBlock]> {
        if let Ok(g) = self.block_cache.lock()
            && let Some(hit) = g.get(&(chapter_idx, gloss_enabled))
        {
            return hit.clone();
        }
        let built: Arc<[ReaderBlock]> = {
            let book = self.inner.read().unwrap();
            Arc::from(build_blocks_for_chapter(&book, chapter_idx, gloss_enabled))
        };
        if let Ok(mut g) = self.block_cache.lock() {
            if g.len() >= 24 {
                g.retain(|&(ch, _), _| ch.abs_diff(chapter_idx) <= 10);
            }
            g.insert((chapter_idx, gloss_enabled), built.clone());
        }
        built
    }

    /// Pre-build adjacent chapters (`idx + 1`, `idx - 1`, `idx + 2`) on a background thread
    /// so subsequent cross-chapter / PDF page turns hit memory immediately.
    pub fn prefetch_neighbors(&self, center_idx: usize, gloss_enabled: bool) {
        let mut targets = Vec::with_capacity(3);
        {
            let book = self.inner.read().unwrap();
            let total = book.chapters.len();
            if total <= 1 {
                return;
            }
            let candidates = [
                center_idx.checked_add(1),
                center_idx.checked_sub(1),
                center_idx.checked_add(2),
            ];
            let cache_guard = self.block_cache.lock().ok();
            for cand in candidates.into_iter().flatten() {
                if cand < total
                    && !targets.contains(&cand)
                    && !is_blank_pdf_page(&book.chapters[cand])
                    && !cache_guard
                        .as_ref()
                        .is_some_and(|g| g.contains_key(&(cand, gloss_enabled)))
                {
                    targets.push(cand);
                }
            }
        }
        if targets.is_empty() {
            return;
        }
        let handle = self.clone();
        let _ = std::thread::Builder::new()
            .name("readwise-chapter-prefetch".into())
            .spawn(move || {
                for idx in targets {
                    let _ = handle.chapter_blocks_cached(idx, gloss_enabled);
                }
            });
    }

    pub fn id(&self) -> String {
        self.inner.read().unwrap().id.clone()
    }

    pub fn title(&self) -> String {
        self.inner.read().unwrap().title.clone()
    }

    pub fn is_sample(&self) -> bool {
        self.inner.read().unwrap().is_sample
    }

    pub fn chapter_count(&self) -> usize {
        self.inner.read().unwrap().chapters.len()
    }

    pub fn chapter_title(&self, idx: usize) -> String {
        self.inner
            .read()
            .unwrap()
            .chapters
            .get(idx)
            .map(|c| c.title.clone())
            .unwrap_or_default()
    }

    pub fn toc(&self) -> Vec<TocEntry> {
        self.inner.read().unwrap().toc.clone()
    }

    pub fn all_highlights(&self) -> Vec<(usize, Highlight, String)> {
        let book = self.inner.read().unwrap();
        let mut out = Vec::new();
        let mut chapters: Vec<usize> = book.highlights.keys().copied().collect();
        chapters.sort_unstable();
        for ch in chapters {
            if let Some(list) = book.highlights.get(&ch) {
                let blocks = book
                    .chapters
                    .get(ch)
                    .map(|c| readwise_core::books::epub_meta::split_blocks(&c.html))
                    .unwrap_or_default();
                for hl in list {
                    let excerpt = blocks
                        .get(hl.start_block)
                        .map(|b| {
                            let plain = readwise_core::vocab::annotate::rendered_text(b);
                            let mut s = hl.start_char.min(plain.len());
                            while s > 0 && !plain.is_char_boundary(s) {
                                s -= 1;
                            }
                            let mut e = if hl.end_block == hl.start_block {
                                hl.end_char.min(plain.len())
                            } else {
                                plain.len()
                            };
                            while e > s && !plain.is_char_boundary(e) {
                                e -= 1;
                            }
                            plain[s..e].trim().chars().take(100).collect::<String>()
                        })
                        .unwrap_or_default();
                    out.push((ch, hl.clone(), excerpt));
                }
            }
        }
        out
    }

    pub fn chapter_anchored_notes(&self, chapter: usize) -> Vec<AnchoredNote> {
        self.inner
            .read()
            .unwrap()
            .anchored_notes
            .get(&chapter)
            .cloned()
            .unwrap_or_default()
    }

    pub fn all_anchored_notes(&self) -> Vec<AnchoredNote> {
        let book = self.inner.read().unwrap();
        let mut out = Vec::new();
        let mut chapters: Vec<usize> = book.anchored_notes.keys().copied().collect();
        chapters.sort_unstable();
        for ch in chapters {
            if let Some(list) = book.anchored_notes.get(&ch) {
                out.extend(list.iter().cloned());
            }
        }
        out
    }

    pub fn find_anchored_note(&self, note_id: &str) -> Option<AnchoredNote> {
        let book = self.inner.read().unwrap();
        book.anchored_notes
            .values()
            .flat_map(|v| v.iter())
            .find(|n| n.id == note_id)
            .cloned()
    }
}

/// Active open book held in memory (CPU-only, immutable chunks rebuilt on demand).
pub struct OpenBookState {
    pub id: String,
    pub is_sample: bool,
    pub title: String,
    pub author: String,
    pub file_path: String,
    pub chapters: Vec<ChapterInfo>,
    pub toc: Vec<TocEntry>,
    pub lexicon: ReaderLexicon,
    pub glosses: HashMap<String, String>,
    pub domain: Option<&'static str>,
    pub known_words: HashSet<String>,
    pub highlights: HashMap<usize, Vec<Highlight>>,
    pub anchored_notes: HashMap<usize, Vec<AnchoredNote>>,
    pub pdf_session: Option<Arc<readwise_math::PdfSession>>,
}

/// Thread-safe handle to live process singletons (LAN server, AI stream).
#[derive(Default)]
struct RuntimeHandles {
    lan_transfer: Option<LanTransfer>,
    ai_stream: Option<ActiveAiStream>,
}

/// Copyable handle to all reactive application state.
#[derive(Clone, Copy)]
pub struct AppState {
    owner: Owner,
    pub ready: Signal<bool>,
    pub db_error: Signal<Option<String>>,

    // Navigation
    pub page: Signal<AppPage>,
    pub back_to_profile: Signal<bool>,
    pub toast: Signal<Option<ToastMessage>>,
    toast_seq: Signal<u64>,

    // Theme & Settings
    pub settings: Signal<ReaderSettings>,
    pub all_themes: Signal<Vec<ColorTheme>>,
    pub active_theme: Signal<ColorTheme>,
    pub preview_theme: Signal<Option<ColorTheme>>,
    pub accent_pref: Signal<PronunciationAccent>,
    pub vocab_auto_speak: Signal<bool>,
    pub typography_polish: Signal<bool>,

    // Library
    pub shelf: Signal<Vec<BookShelfItem>>,
    pub shelf_filter: Signal<ShelfFilter>,
    pub shelf_search: Signal<String>,
    pub library_loading: Signal<bool>,
    pub import_modal_open: Signal<bool>,
    pub lan_state: Signal<LanSessionState>,
    pub book_menu_id: Signal<Option<String>>,
    pub rename_modal: Signal<Option<(String, String)>>,
    pub tags_modal: Signal<Option<(String, String)>>,
    pub delete_modal: Signal<Option<(String, String)>>,

    // Reader
    pub reader_book: Signal<Option<OpenBookHandle>>,
    pub reader_loading: Signal<bool>,
    pub reader_error: Signal<Option<String>>,
    pub chapter_idx: Signal<usize>,
    pub chapter_blocks: Signal<Arc<[ReaderBlock]>>,
    pub page_idx: Signal<usize>,
    pub total_chapter_pages: Signal<usize>,
    /// Index of the explicitly clicked TOC row (cleared once the user turns pages manually).
    pub active_toc_index: Signal<Option<usize>>,
    /// Block index requested by TOC sub-section / bookmark / search jump; resolved to exact page.
    pub pending_target_block: Signal<Option<usize>>,
    /// First and last original block indices visible on the active reader page spread.
    pub visible_block_range: Signal<(usize, usize)>,
    /// Monotonic page-turn counter + direction (`+1` forward, `-1` backward) driving Slide/Curl animations.
    pub page_turn_event: Signal<(u64, i8)>,
    pub reader_popover: Signal<ReaderPopover>,
    pub customise_tab: Signal<CustomiseTab>,
    pub reader_ai_open: Signal<bool>,
    pub reader_toolbar_visible: Signal<bool>,
    pub word_card: Signal<Option<WordCardState>>,
    pub active_word_card_word: Memo<Option<SharedString>>,
    pub selection: Signal<Option<ReaderSelectionState>>,
    pub reader_notes: Signal<Vec<Note>>,
    pub reader_bookmarks: Signal<Vec<Bookmark>>,
    pub reader_search_query: Signal<String>,
    pub reader_search_hits: Signal<Vec<ReaderSearchHit>>,
    pub note_composer: Signal<Option<NoteComposerState>>,
    pub lightbox_image: Signal<Option<LightboxImage>>,
    pub focus_mode: Signal<bool>,
    pub focus_style: Signal<FocusStyle>,
    pub focus_block_idx: Signal<usize>,
    pub sentence_split_blocks: Signal<Arc<HashSet<(usize, usize)>>>,
    pub chart_table_blocks: Signal<Arc<HashSet<(usize, usize)>>>,
    pub footnote_preview: Signal<Option<FootnotePreviewState>>,
    pub table_preview: Signal<Option<TablePreviewState>>,
    /// Optional pinned `[§N]` passage quote attached to Reader AI (e.g. via `Tab` in Focus Mode).
    pub ai_prefill_quote: Signal<Option<(usize, String)>>,
    pub active_session_id: Signal<Option<String>>,
    pub silenced_lemmas: Signal<Arc<HashSet<String>>>,
    pub reader_highlights_rev: Signal<u64>,
    pub reader_anchored_notes_rev: Signal<u64>,
    /// Note ID currently hovered on the right-edge ribbon (lights up exact anchored prose + whisper preview).
    pub hovered_note_id: Signal<Option<String>>,
    /// Note ID currently open in the contextual note inspector card (keeps anchored prose illuminated).
    pub active_note_id: Signal<Option<String>>,
    /// True while the contextual note inspector card's inline text editor is active (guards arrow keys).
    pub active_note_editing: Signal<bool>,
    /// Screen-space bounds of the hovered right-edge ribbon (tethers the 2-line whisper preview).
    pub note_whisper_bounds: Signal<Option<Bounds<Points>>>,
    /// Screen-space bounds of the clicked right-edge ribbon (tethers the full note inspector card).
    pub active_note_bounds: Signal<Option<Bounds<Points>>>,
    progress_save_seq: Signal<u64>,
    palette_memo: Memo<AppPalette>,

    // Global Notes
    pub all_notes: Signal<Vec<Note>>,

    // Vocabulary & FSRS Review
    pub vocab_entries: Signal<Vec<VocabBookEntry>>,
    pub vocab_filter: Signal<VocabFilter>,
    pub vocab_search: Signal<String>,
    pub vocab_menu_lemma: Signal<Option<String>>,
    pub review_session: Signal<Option<VocabReviewState>>,

    // Statistics
    pub stats: Signal<Option<StatisticsSnapshot>>,

    // AI & Skills
    pub ai_settings: Signal<AiSettings>,
    pub local_ai_settings: Signal<LocalAiSettings>,
    pub local_ai_session: Signal<Option<LocalAiSession>>,
    pub local_ai_status: Signal<String>,
    pub local_ai_busy: Signal<bool>,
    pub chat_thread_id: Signal<Option<String>>,
    pub chat_messages: Signal<Vec<ChatMsg>>,
    pub chat_streaming: Signal<String>,
    pub chat_is_streaming: Signal<bool>,
    pub chat_thinking: Signal<bool>,
    pub chat_status: Signal<String>,
    pub skills: Signal<Vec<Skill>>,
    pub pending_skill: Signal<Option<Skill>>,

    handles: Signal<Arc<Mutex<RuntimeHandles>>>,
}

impl AppState {
    pub fn new() -> Self {
        let default_themes = ColorTheme::builtin_themes();
        let default_active = default_themes[0].clone(); // 玉簪 · 宣纸
        let settings = signal(ReaderSettings::default());
        let active_theme = signal(default_active);
        let preview_theme: Signal<Option<ColorTheme>> = signal(None);
        let word_card: Signal<Option<WordCardState>> = signal(None);
        let palette_memo = computed(move || {
            let theme = preview_theme.get().unwrap_or_else(|| active_theme.get());
            let s = settings.get();
            AppPalette::from_theme(&theme, &s)
        });
        let active_word_card_word = computed(move || {
            word_card
                .get()
                .map(|c| SharedString::from(c.word.to_ascii_lowercase()))
        });

        Self {
            owner: Owner::current(),
            ready: signal(false),
            db_error: signal(None),
            page: signal(AppPage::Library),
            back_to_profile: signal(false),
            toast: signal(None),
            toast_seq: signal(0),
            settings,
            all_themes: signal(default_themes),
            active_theme,
            preview_theme,
            accent_pref: signal(PronunciationAccent::Us),
            vocab_auto_speak: signal(true),
            typography_polish: signal(true),

            shelf: signal_with(Vec::new(), SignalEquals::Never),
            shelf_filter: signal(ShelfFilter::All),
            shelf_search: signal(String::new()),
            library_loading: signal(true),
            import_modal_open: signal(false),
            lan_state: signal(LanSessionState::default()),
            book_menu_id: signal(None),
            rename_modal: signal(None),
            tags_modal: signal(None),
            delete_modal: signal(None),

            reader_book: signal(None),
            reader_loading: signal(false),
            reader_error: signal(None),
            chapter_idx: signal(0),
            chapter_blocks: signal(Arc::from([])),
            page_idx: signal(0),
            total_chapter_pages: signal(1),
            active_toc_index: signal(None),
            pending_target_block: signal(None),
            visible_block_range: signal((0, 0)),
            page_turn_event: signal((0, 0)),
            reader_popover: signal(ReaderPopover::None),
            customise_tab: signal(CustomiseTab::Theme),
            reader_ai_open: signal(false),
            reader_toolbar_visible: signal(true),
            word_card,
            active_word_card_word,
            selection: signal(None),
            reader_notes: signal(Vec::new()),
            reader_bookmarks: signal_with(Vec::new(), SignalEquals::Never),
            reader_search_query: signal(String::new()),
            reader_search_hits: signal(Vec::new()),
            note_composer: signal(None),
            lightbox_image: signal(None),
            focus_mode: signal(false),
            focus_style: signal(FocusStyle::Dim),
            focus_block_idx: signal(0),
            sentence_split_blocks: signal(Arc::new(HashSet::new())),
            chart_table_blocks: signal(Arc::new(HashSet::new())),
            footnote_preview: signal(None),
            table_preview: signal(None),
            ai_prefill_quote: signal(None),
            active_session_id: signal(None),
            silenced_lemmas: signal(Arc::new(HashSet::new())),
            reader_highlights_rev: signal(0),
            reader_anchored_notes_rev: signal(0),
            hovered_note_id: signal(None),
            active_note_id: signal(None),
            active_note_editing: signal(false),
            note_whisper_bounds: signal(None),
            active_note_bounds: signal(None),
            progress_save_seq: signal(0),
            palette_memo,

            all_notes: signal(Vec::new()),

            vocab_entries: signal_with(Vec::new(), SignalEquals::Never),
            vocab_filter: signal(VocabFilter::All),
            vocab_search: signal(String::new()),
            vocab_menu_lemma: signal(None),
            review_session: signal(None),

            stats: signal(None),

            ai_settings: signal(AiSettings::default()),
            local_ai_settings: signal(LocalAiSettings::default()),
            local_ai_session: signal(None),
            local_ai_status: signal(String::new()),
            local_ai_busy: signal(false),
            chat_thread_id: signal(None),
            chat_messages: signal(Vec::new()),
            chat_streaming: signal(String::new()),
            chat_is_streaming: signal(false),
            chat_thinking: signal(false),
            chat_status: signal(String::new()),
            skills: signal(Vec::new()),
            pending_skill: signal(None),

            handles: signal_with(Arc::new(Mutex::new(RuntimeHandles::default())), SignalEquals::Never),
        }
    }

    pub fn current_theme(&self) -> ColorTheme {
        self.preview_theme
            .get()
            .unwrap_or_else(|| self.active_theme.get())
    }

    pub fn palette(&self) -> AppPalette {
        self.palette_memo.get()
    }

    pub fn lang(&self) -> AppLanguage {
        self.settings.get().language
    }

    pub fn is_english(&self) -> bool {
        self.lang() == AppLanguage::English
    }

    pub fn t(&self, key: &'static str) -> &'static str {
        crate::i18n::tr(self.lang(), key)
    }

    /// Spawn an async task scoped to the root `App` owner so closing a modal,
    /// popover, or navigating away never cancels in-flight DB/AI/network mutations.
    pub fn spawn_task(&self, fut: impl std::future::Future<Output = ()> + 'static) {
        self.owner.run(move || {
            spawn(fut);
        });
    }

    pub fn show_toast(&self, text: impl Into<String>, is_error: bool) {
        let next_id = self.toast_seq.get_untracked() + 1;
        self.toast_seq.set(next_id);
        self.toast.set(Some(ToastMessage {
            id: next_id,
            text: text.into(),
            is_error,
        }));
        let state = *self;
        self.spawn_task(async move {
            timer(Duration::from_millis(3200)).await;
            if state.toast_seq.get_untracked() == next_id {
                state.toast.set(None);
            }
        });
    }

    /// Initialize database, load all persisted preferences, books, vocab, stats, skills, and thread.
    pub fn bootstrap(&self) {
        let state = *self;
        // On Android/iOS `dirs::data_dir()` is unavailable; obtain NSH's writable sandbox
        // directory synchronously on the engine thread before spawning the DB worker.
        #[cfg(any(target_os = "android", target_os = "ios"))]
        let platform_data_dir = nsh_core::prelude::data_dir().map(|d| d.join("ReadWise"));
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        let platform_data_dir: Option<PathBuf> = None;

        self.spawn_task(async move {
            let db_res = open_db(platform_data_dir).await;
            match db_res {
                Ok(_) => {
                    state.db_error.set(None);
                }
                Err(err) => {
                    state.db_error.set(Some(err.clone()));
                    state.library_loading.set(false);
                    state.show_toast(err, true);
                    return;
                }
            }

            // Load core settings, themes, AI configs, skills, and latest chat in one background trip.
            let init_res = run_db(|db| {
                let settings = db.load_reader_settings().unwrap_or_default();
                let themes = db
                    .load_all_themes()
                    .unwrap_or_else(|_| ColorTheme::builtin_themes());
                let active_id = db.load_active_theme_id().ok().flatten();
                let accent = db.get_pronunciation_accent().unwrap_or_default();
                let auto_speak = db.get_vocab_auto_speak().unwrap_or(true);
                let typography_polish = db.get_typography_polish().unwrap_or(true);
                let ai_settings = db.load_ai_settings().unwrap_or_default();
                let local_ai_settings = db.load_local_ai_settings().unwrap_or_default();
                let skills = db.list_skills().unwrap_or_default();
                let latest_thread = db.latest_thread(None).ok().flatten();
                let _ = db.scan_import_dir();
                let shelf = db.get_shelf_items().unwrap_or_default();
                let _ = db.vocab_book_backfill_glosses();
                let vocab = db.vocab_book_list().unwrap_or_default();
                let stats = db.statistics_snapshot().ok();
                let notes = db.get_all_notes().unwrap_or_default();
                Ok((
                    settings,
                    themes,
                    active_id,
                    accent,
                    auto_speak,
                    typography_polish,
                    ai_settings,
                    local_ai_settings,
                    skills,
                    latest_thread,
                    shelf,
                    vocab,
                    stats,
                    notes,
                ))
            })
            .await;

            match init_res {
                Ok((
                    settings,
                    themes,
                    active_id,
                    accent,
                    auto_speak,
                    typography_polish,
                    ai_settings,
                    local_ai_settings,
                    skills,
                    latest_thread,
                    shelf,
                    vocab,
                    stats,
                    notes,
                )) => {
                    let resolved_theme = active_id
                        .as_deref()
                        .and_then(|id| themes.iter().find(|t| t.id == id).cloned())
                        .or_else(|| {
                            let fallback_id =
                                ColorTheme::default_theme_id_for_background(settings.background);
                            themes.iter().find(|t| t.id == fallback_id).cloned()
                        })
                        .unwrap_or_else(|| ColorTheme::builtin_themes()[0].clone());

                    batch(|| {
                        state.settings.set(settings);
                        state.all_themes.set(themes);
                        state.active_theme.set(resolved_theme.clone());
                        state.accent_pref.set(accent);
                        state.vocab_auto_speak.set(auto_speak);
                        state.typography_polish.set(typography_polish);
                        state.ai_settings.set(ai_settings);
                        state.local_ai_settings.set(local_ai_settings.clone());
                        state.skills.set(skills);
                        if let Some(thread) = latest_thread {
                            state.chat_thread_id.set(Some(thread.id));
                            let msgs = thread
                                .messages
                                .into_iter()
                                .map(|m| ChatMsg {
                                    is_user: m.role == ThreadRole::User,
                                    text: m.content,
                                })
                                .collect();
                            state.chat_messages.set(msgs);
                        }
                        state.shelf.set(shelf);
                        state.vocab_entries.set(vocab);
                        state.stats.set(stats);
                        state.all_notes.set(notes);
                        state.library_loading.set(false);
                        state.ready.set(true);
                    });

                    // Sync OS appearance hint cleanly with active theme.
                    set_color_scheme(if resolved_theme.dark {
                        Appearance::Dark
                    } else {
                        Appearance::Light
                    });

                    // Background PDF cover backfill.
                    state.backfill_pdf_covers_bg();

                    // Auto-start local llama.cpp if configured.
                    if local_ai_settings.auto_start && local_ai_settings.validate().is_ok() {
                        state.start_local_ai(local_ai_settings);
                    }
                }
                Err(err) => {
                    state.library_loading.set(false);
                    state.show_toast(err, true);
                }
            }
        });

        // Periodic 30s reading session checkpoint + 2s local AI health check.
        let checkpoint_state = *self;
        set_interval(Duration::from_secs(30), move || {
            if checkpoint_state.page.get_untracked() == AppPage::Reader
                && let Some(sid) = checkpoint_state.active_session_id.get_untracked()
            {
                fire_db(move |db| {
                    let _ = db.checkpoint_reading_session(&sid);
                });
            }
        });

        #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
        {
            let poll_state = *self;
            set_interval(Duration::from_secs(2), move || {
                if poll_state.local_ai_session.get_untracked().is_some() {
                    if let Ok(mut mgr) = LOCAL_AI_MANAGER.lock()
                        && let Ok(Some(exit_msg)) = mgr.poll_exit()
                    {
                        poll_state.local_ai_session.set(None);
                        poll_state.local_ai_status.set(exit_msg);
                    }
                }
            });
        }
    }

    fn backfill_pdf_covers_bg(&self) {
        let state = *self;
        self.spawn_task(async move {
            let updated = run_db(|db| {
                let mut pairs = Vec::new();
                let _ = db.backfill_pdf_covers(|id, path| pairs.push((id, path)));
                Ok(pairs)
            })
            .await;
            if let Ok(pairs) = updated
                && !pairs.is_empty()
            {
                state.shelf.update(|items| {
                    for (id, path) in pairs {
                        if let Some(book) = items.iter_mut().find(|b| b.id == id) {
                            book.cover_abs_path = Some(path);
                        }
                    }
                });
            }
        });
    }

    pub fn navigate(&self, target: AppPage) {
        let prev = self.page.get_untracked();
        if prev == AppPage::Reader && target != AppPage::Reader {
            self.finish_reading_session();
            self.save_reader_progress_now();
            self.reader_popover.set(ReaderPopover::None);
            self.word_card.set(None);
            self.selection.set(None);
            self.lightbox_image.set(None);
        }
        self.book_menu_id.set(None);
        self.vocab_menu_lemma.set(None);
        self.preview_theme.set(None);

        if target == AppPage::Reader {
            if self.reader_book.get_untracked().is_none() {
                // Jump straight into most recently read book if available, else ReadingHome.
                if let Some(recent) = self.most_recent_book() {
                    self.open_book(recent);
                    return;
                } else {
                    self.page.set(AppPage::ReadingHome);
                    return;
                }
            }
            self.start_reading_session();
        }

        self.page.set(target);

        match target {
            AppPage::Statistics | AppPage::Profile => self.refresh_statistics(),
            AppPage::Vocab => self.refresh_vocab(),
            AppPage::Notes => self.refresh_all_notes(),
            AppPage::Skills => self.refresh_skills(),
            _ => {}
        }
    }

    pub fn most_recent_book(&self) -> Option<BookShelfItem> {
        let items = self.shelf.get_untracked();
        items
            .iter()
            .filter(|b| b.last_read_at.is_some())
            .max_by_key(|b| b.last_read_at)
            .or_else(|| items.iter().find(|b| b.status == "reading"))
            .or_else(|| items.first())
            .cloned()
    }

    // ── Theme & Settings mutations ──────────────────────────────────────────────

    pub fn apply_theme(&self, theme: ColorTheme) {
        self.preview_theme.set(None);
        self.active_theme.set(theme.clone());
        set_color_scheme(if theme.dark {
            Appearance::Dark
        } else {
            Appearance::Light
        });
        let id = theme.id.clone();
        let dark = theme.dark;
        self.settings.update(|s| {
            s.theme = if dark {
                ReaderTheme::Dark
            } else {
                ReaderTheme::Light
            };
        });
        let updated_settings = self.settings.get_untracked();
        fire_db(move |db| {
            let _ = db.save_active_theme_id(&id);
            let _ = db.save_reader_settings(&updated_settings);
        });
    }

    pub fn toggle_light_dark(&self) {
        let current = self.active_theme.get_untracked();
        let target_dark = !current.dark;
        let all = self.all_themes.get_untracked();
        let chosen = all
            .iter()
            .find(|t| t.dark == target_dark && t.favorite)
            .or_else(|| all.iter().find(|t| t.dark == target_dark))
            .cloned();
        if let Some(theme) = chosen {
            self.apply_theme(theme);
        }
    }

    pub fn update_settings(&self, mutate: impl FnOnce(&mut ReaderSettings)) {
        let before = self.settings.get_untracked();
        self.settings.update(mutate);
        let after = self.settings.get_untracked().normalized();
        self.settings.set(after.clone());

        let rebuild_glosses = before.english_level != after.english_level
            || before.gloss_enabled != after.gloss_enabled;

        let to_save = after.clone();
        fire_db(move |db| {
            let _ = db.save_reader_settings(&to_save);
        });

        if rebuild_glosses {
            self.rebuild_open_book_glosses(after.english_level);
        }
    }

    pub fn set_pronunciation_accent(&self, accent: PronunciationAccent) {
        self.accent_pref.set(accent);
        fire_db(move |db| {
            let _ = db.set_pronunciation_accent(accent);
        });
    }

    pub fn set_vocab_auto_speak(&self, enabled: bool) {
        self.vocab_auto_speak.set(enabled);
        fire_db(move |db| {
            let _ = db.set_vocab_auto_speak(enabled);
        });
    }

    pub fn set_typography_polish(&self, enabled: bool) {
        self.typography_polish.set(enabled);
        fire_db(move |db| {
            let _ = db.set_typography_polish(enabled);
        });
    }

    pub fn toggle_theme_favorite(&self, theme_id: String, favorite: bool) {
        let state = *self;
        self.spawn_task(async move {
            if let Ok(themes) = run_db(move |db| db.set_theme_favorite(&theme_id, favorite)).await {
                state.all_themes.set(themes);
            }
        });
    }

    pub fn save_custom_theme(&self, theme: ColorTheme) {
        let state = *self;
        let apply_after = theme.clone();
        self.spawn_task(async move {
            match run_db(move |db| db.save_custom_theme(&theme)).await {
                Ok(themes) => {
                    let saved = themes
                        .iter()
                        .find(|t| t.name == apply_after.name && !t.builtin)
                        .cloned();
                    state.all_themes.set(themes);
                    if let Some(saved) = saved {
                        state.apply_theme(saved);
                    }
                    state.show_toast(
                        if state.is_english() {
                            "Custom theme saved & applied"
                        } else {
                            "自定义主题已保存并应用"
                        },
                        false,
                    );
                }
                Err(e) => state.show_toast(e, true),
            }
        });
    }

    pub fn delete_custom_theme(&self, theme_id: String) {
        let state = *self;
        let check_id = theme_id.clone();
        self.spawn_task(async move {
            match run_db(move |db| db.delete_custom_theme(&theme_id)).await {
                Ok(themes) => {
                    if state.active_theme.get_untracked().id == check_id
                        && let Some(first) = themes.first().cloned()
                    {
                        state.apply_theme(first);
                    }
                    state.all_themes.set(themes);
                    state.show_toast(
                        if state.is_english() {
                            "Theme deleted"
                        } else {
                            "主题已删除"
                        },
                        false,
                    );
                }
                Err(e) => state.show_toast(e, true),
            }
        });
    }

    // ── Library & Import ────────────────────────────────────────────────────────

    pub fn refresh_shelf(&self) {
        let state = *self;
        self.spawn_task(async move {
            if let Ok(items) = run_db(|db| db.get_shelf_items()).await {
                state.shelf.set(items);
            }
        });
    }

    pub fn import_book_paths(&self, paths: Vec<PathBuf>) {
        let valid: Vec<PathBuf> = paths
            .into_iter()
            .filter(|p| readwise_core::books::supported_format(p).is_some())
            .collect();
        if valid.is_empty() {
            self.show_toast(
                if self.is_english() {
                    "Only EPUB and PDF files are supported"
                } else {
                    "仅支持导入 EPUB 和 PDF 格式书籍"
                },
                true,
            );
            return;
        }
        let state = *self;
        let en = self.is_english();
        state.show_toast(
            if en {
                format!("Importing {} book(s)…", valid.len())
            } else {
                format!("正在导入 {} 本书籍…", valid.len())
            },
            false,
        );
        self.spawn_task(async move {
            let res = run_db(move |db| {
                let mut ok_count = 0usize;
                let mut last_err = None;
                for path in &valid {
                    match db.import_book(path) {
                        Ok(_) => ok_count += 1,
                        Err(e) => last_err = Some(e),
                    }
                }
                let shelf = db.get_shelf_items()?;
                Ok((ok_count, last_err, shelf))
            })
            .await;

            match res {
                Ok((ok_count, last_err, shelf)) => {
                    state.shelf.set(shelf);
                    state.refresh_statistics();
                    if ok_count > 0 {
                        state.show_toast(
                            if en {
                                format!("Imported {ok_count} book(s)")
                            } else {
                                format!("成功导入 {ok_count} 本书籍")
                            },
                            false,
                        );
                    } else if let Some(err) = last_err {
                        state.show_toast(err, true);
                    }
                }
                Err(err) => state.show_toast(err, true),
            }
        });
    }

    pub fn pick_local_books(&self) {
        let state = *self;
        self.spawn_task(async move {
            let dialog = nsh_core::file_dialog::OpenDialog::files()
                .multiple(true)
                .filter(nsh_core::file_dialog::FileFilter::new(
                    "Books (EPUB, PDF)",
                    ["epub", "pdf"],
                ))
                .button_label(if state.is_english() { "Import" } else { "导入" });
            if let Ok(Some(paths)) = pick_paths(dialog).await
                && !paths.is_empty()
            {
                state.import_modal_open.set(false);
                state.import_book_paths(paths);
            }
        });
    }

    /// Recursively import all `.epub` and `.pdf` files from a user-selected folder (Torto-inspired).
    pub fn pick_book_folder(&self) {
        let state = *self;
        self.spawn_task(async move {
            let dialog = nsh_core::file_dialog::OpenDialog::folders()
                .multiple(false)
                .button_label(if state.is_english() {
                    "Import Folder"
                } else {
                    "导入文件夹"
                });
            if let Ok(Some(paths)) = pick_paths(dialog).await
                && let Some(dir) = paths.into_iter().next()
            {
                state.import_modal_open.set(false);
                let found = run_off_thread(move || collect_books_in_folder(&dir))
                    .await
                    .unwrap_or_default();
                if found.is_empty() {
                    state.show_toast(
                        if state.is_english() {
                            "No EPUB or PDF files found in that folder"
                        } else {
                            "所选文件夹中未找到 EPUB 或 PDF 书籍"
                        },
                        true,
                    );
                } else {
                    state.import_book_paths(found);
                }
            }
        });
    }

    pub fn start_lan_transfer(&self) {
        let Some(db) = get_db_sync() else {
            self.show_toast("数据库尚未就绪", true);
            return;
        };
        let data_dir = db.data_dir().to_path_buf();
        let en = self.is_english();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<TransferNotice>();
        let import_db = db.clone();

        let started = LanTransfer::start(
            &data_dir,
            en,
            move |path| import_db.import_book(path).map(|b| b.title),
            move |_id, notice| {
                let _ = tx.send(notice);
            },
        );

        match started {
            Ok(receiver) => {
                let urls = receiver.urls.clone();
                if let Ok(mut guard) = self.handles.get_untracked().lock() {
                    guard.lan_transfer = Some(receiver);
                }
                self.lan_state.set(LanSessionState {
                    active: true,
                    urls,
                    status: if en {
                        "Waiting for uploads…".into()
                    } else {
                        "等待浏览器上传书籍…".into()
                    },
                    received_count: 0,
                });

                let state = *self;
                self.spawn_task(async move {
                    while let Some(notice) = rx.recv().await {
                        match notice {
                            TransferNotice::Receiving(name) => {
                                state.lan_state.update(|s| {
                                    s.status = if state.is_english() {
                                        format!("Receiving {name}…")
                                    } else {
                                        format!("正在接收 {name}…")
                                    };
                                });
                            }
                            TransferNotice::Imported(title) => {
                                state.lan_state.update(|s| {
                                    s.received_count += 1;
                                    s.status = if state.is_english() {
                                        format!(
                                            "Added \"{title}\" · {} book(s) received",
                                            s.received_count
                                        )
                                    } else {
                                        format!("已入库《{title}》· 共接收 {} 本", s.received_count)
                                    };
                                });
                                state.refresh_shelf();
                            }
                            TransferNotice::Failed(msg) => {
                                state.lan_state.update(|s| s.status = msg);
                            }
                            TransferNotice::Stopped => {
                                state.lan_state.update(|s| {
                                    s.active = false;
                                    if s.status.is_empty() {
                                        s.status = if state.is_english() {
                                            "Transfer stopped".into()
                                        } else {
                                            "局域网接收已停止".into()
                                        };
                                    }
                                });
                                break;
                            }
                        }
                    }
                });
            }
            Err(err) => {
                self.show_toast(err, true);
            }
        }
    }

    pub fn stop_lan_transfer(&self) {
        if let Ok(mut guard) = self.handles.get_untracked().lock()
            && let Some(lan) = guard.lan_transfer.take()
        {
            lan.stop();
        }
        self.lan_state.update(|s| {
            s.active = false;
            s.status = if self.is_english() {
                "Receiver stopped".into()
            } else {
                "已停止局域网接收".into()
            };
        });
    }

    pub fn toggle_want_to_read(&self, book_id: String, enabled: bool) {
        let state = *self;
        self.spawn_task(async move {
            if let Ok(shelf) = run_db(move |db| {
                db.set_book_want_to_read(&book_id, enabled)?;
                db.get_shelf_items()
            })
            .await
            {
                state.shelf.set(shelf);
            }
        });
    }

    pub fn mark_book_finished(&self, book_id: String) {
        let state = *self;
        self.spawn_task(async move {
            if let Ok(shelf) = run_db(move |db| {
                db.mark_book_completed(&book_id)?;
                db.get_shelf_items()
            })
            .await
            {
                state.shelf.set(shelf);
                state.refresh_statistics();
            }
        });
    }

    pub fn rename_book(&self, book_id: String, new_title: String) {
        let state = *self;
        let check_id = book_id.clone();
        self.spawn_task(async move {
            match run_db(move |db| {
                let title = db.rename_book(&book_id, &new_title)?;
                let shelf = db.get_shelf_items()?;
                Ok((title, shelf))
            })
            .await
            {
                Ok((title, shelf)) => {
                    state.shelf.set(shelf);
                    if let Some(open) = state.reader_book.get_untracked()
                        && open.id() == check_id
                    {
                        open.inner.write().unwrap().title = title;
                        state.reader_book.set(Some(open.bumped()));
                    }
                    state.rename_modal.set(None);
                }
                Err(e) => state.show_toast(e, true),
            }
        });
    }

    pub fn save_book_tags(&self, book_id: String, raw_input: String) {
        let tags: Vec<String> = raw_input
            .split([',', '，', ';', '；'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        let state = *self;
        self.spawn_task(async move {
            match run_db(move |db| {
                db.set_book_tags(&book_id, &tags)?;
                db.get_shelf_items()
            })
            .await
            {
                Ok(shelf) => {
                    state.shelf.set(shelf);
                    state.tags_modal.set(None);
                }
                Err(e) => state.show_toast(e, true),
            }
        });
    }

    pub fn delete_book(&self, book_id: String) {
        let state = *self;
        let check_id = book_id.clone();
        self.spawn_task(async move {
            match run_db(move |db| {
                db.delete_book(&book_id)?;
                db.get_shelf_items()
            })
            .await
            {
                Ok(shelf) => {
                    if state
                        .reader_book
                        .get_untracked()
                        .is_some_and(|b| b.id() == check_id)
                    {
                        state.reader_book.set(None);
                        state.chapter_blocks.set(Arc::from([]));
                    }
                    state.shelf.set(shelf);
                    state.delete_modal.set(None);
                    state.refresh_statistics();
                    state.refresh_all_notes();
                }
                Err(e) => state.show_toast(e, true),
            }
        });
    }

    // ── Reader Book Open, Navigation, Highlights, Notes, Bookmarks, Search ──────

    pub fn open_book(&self, item: BookShelfItem) {
        self.finish_reading_session();
        self.book_menu_id.set(None);
        self.reader_popover.set(ReaderPopover::None);
        self.word_card.set(None);
        self.selection.set(None);
        self.note_composer.set(None);
        self.hovered_note_id.set(None);
        self.active_note_id.set(None);
        self.note_whisper_bounds.set(None);
        self.active_note_bounds.set(None);
        self.lightbox_image.set(None);
        self.reader_error.set(None);
        self.reader_loading.set(true);
        self.page.set(AppPage::Reader);

        let state = *self;
        let level = self.settings.get_untracked().english_level;
        let gloss_enabled = self.settings.get_untracked().gloss_enabled;

        self.spawn_task(async move {
            let book_id = item.id.clone();
            let file_path = item.file_abs_path.clone();
            let title = item.title.clone();
            let author = item.author.clone();

            let loaded = run_db(move |db| {
                let path = Path::new(&file_path);
                let chapters_res = db.load_book_chapters(&book_id, path)?;
                let status = db.get_status(&book_id).ok().flatten();
                let highlights = db
                    .get_highlights_by_chapter(&book_id)
                    .unwrap_or_default();
                let anchored_notes = db
                    .get_anchored_notes_by_chapter(&book_id)
                    .unwrap_or_default();
                let bookmarks = db.get_bookmarks(&book_id).unwrap_or_default();
                let notes = db.get_notes_by_book(&book_id).unwrap_or_default();
                let (lexicon, known_words) = db
                    .gloss_context(Some(&book_id))
                    .unwrap_or_else(|_| (ReaderLexicon::builtin(), HashSet::new()));

                let domain = detect_dominant_domain(
                    chapters_res.chapters.iter().map(|c| c.html.as_str()),
                );
                let glosses = lexicon.select_for_domain(level, domain);
                let total = chapters_res.chapters.len();
                let resume = status
                    .map(|s| ReaderLocation::decode(&s.location, total))
                    .unwrap_or_default();

                // Initialize offline Typst/hayro PDF math session for PDFs.
                let pdf_session = if readwise_core::books::supported_format(path) == Some("pdf") {
                    let cache_dir = path
                        .parent()
                        .map(|p| p.join("pdf-visual-cache"))
                        .unwrap_or_else(|| db.data_dir().join("pdf-visual-cache"));
                    Some(Arc::new(readwise_math::PdfSession::with_cache(
                        path, cache_dir,
                    )))
                } else {
                    None
                };

                let open = OpenBookState {
                    id: book_id,
                    is_sample: false,
                    title,
                    author,
                    file_path,
                    chapters: chapters_res.chapters,
                    toc: chapters_res.toc,
                    lexicon,
                    glosses,
                    domain,
                    known_words,
                    highlights,
                    anchored_notes,
                    pdf_session,
                };
                Ok((open, resume, bookmarks, notes))
            })
            .await;

            match loaded {
                Ok((open, resume, bookmarks, notes)) => {
                    let initial_chapter = resume
                        .chapter
                        .min(open.chapters.len().saturating_sub(1));
                    let handle = OpenBookHandle::new(open);
                    let blocks = handle.chapter_blocks_cached(initial_chapter, gloss_enabled);
                    handle.prefetch_neighbors(initial_chapter, gloss_enabled);
                    batch(|| {
                        state.reader_book.set(Some(handle));
                        state.chapter_idx.set(initial_chapter);
                        state.chapter_blocks.set(blocks);
                        state.page_idx.set(0);
                        state.active_toc_index.set(None);
                        state
                            .pending_target_block
                            .set((resume.block > 0).then_some(resume.block));
                        state.visible_block_range.set((0, 0));
                        state.focus_block_idx.set(0);
                        state.sentence_split_blocks.set(Arc::new(HashSet::new()));
                        state.chart_table_blocks.set(Arc::new(HashSet::new()));
                        state.footnote_preview.set(None);
                        state.table_preview.set(None);
                        state.ai_prefill_quote.set(None);
                        state.reader_bookmarks.set(bookmarks);
                        state.reader_notes.set(notes);
                        state.silenced_lemmas.set(Arc::new(HashSet::new()));
                        state.reader_loading.set(false);
                    });
                    state.start_reading_session();
                    state.save_reader_progress_now();
                }
                Err(err) => {
                    state.reader_loading.set(false);
                    state.reader_error.set(Some(err.clone()));
                    state.show_toast(err, true);
                }
            }
        });
    }

    pub fn open_sample_chapter(&self) {
        self.finish_reading_session();
        let (chapters, toc) = build_sample_chapters();
        let handle = OpenBookHandle::new(OpenBookState {
            id: "__sample__".into(),
            is_sample: true,
            title: self.t("sample_chapter").into(),
            author: "ReadWise".into(),
            file_path: String::new(),
            chapters,
            toc,
            lexicon: ReaderLexicon::builtin(),
            glosses: HashMap::new(),
            domain: None,
            known_words: HashSet::new(),
            highlights: HashMap::new(),
            anchored_notes: HashMap::new(),
            pdf_session: None,
        });
        let gloss_enabled = self.settings.get_untracked().gloss_enabled;
        let blocks = handle.chapter_blocks_cached(0, gloss_enabled);
        handle.prefetch_neighbors(0, gloss_enabled);
        batch(|| {
            self.reader_book.set(Some(handle));
            self.chapter_idx.set(0);
            self.chapter_blocks.set(blocks);
            self.page_idx.set(0);
            self.active_toc_index.set(None);
            self.pending_target_block.set(None);
            self.visible_block_range.set((0, 0));
            self.focus_block_idx.set(0);
            self.sentence_split_blocks.set(Arc::new(HashSet::new()));
            self.chart_table_blocks.set(Arc::new(HashSet::new()));
            self.footnote_preview.set(None);
            self.table_preview.set(None);
            self.ai_prefill_quote.set(None);
            self.reader_bookmarks.set(Vec::new());
            self.reader_notes.set(Vec::new());
            self.hovered_note_id.set(None);
            self.active_note_id.set(None);
            self.note_whisper_bounds.set(None);
            self.active_note_bounds.set(None);
            self.note_composer.set(None);
            self.silenced_lemmas.set(Arc::new(HashSet::new()));
            self.reader_loading.set(false);
            self.reader_error.set(None);
            self.reader_popover.set(ReaderPopover::None);
            self.page.set(AppPage::Reader);
        });
    }

    pub fn goto_chapter(&self, target_chapter: usize) {
        self.goto_chapter_at(target_chapter, 0);
    }

    pub fn goto_chapter_at(&self, target_chapter: usize, initial_page: usize) {
        let Some(handle) = self.reader_book.get_untracked() else {
            return;
        };
        let total_ch = handle.chapter_count();
        if total_ch == 0 {
            return;
        }
        let idx = target_chapter.min(total_ch - 1);
        let gloss_enabled = self.settings.get_untracked().gloss_enabled;
        let blocks = handle.chapter_blocks_cached(idx, gloss_enabled);
        handle.prefetch_neighbors(idx, gloss_enabled);
        batch(|| {
            self.chapter_idx.set(idx);
            self.chapter_blocks.set(blocks.clone());
            self.page_idx.set(initial_page);
            self.active_toc_index.set(None);
            self.pending_target_block.set(None);
            self.focus_block_idx.set(if initial_page == usize::MAX {
                blocks.len().saturating_sub(1)
            } else {
                0
            });
            self.footnote_preview.set(None);
            self.table_preview.set(None);
            self.word_card.set(None);
            self.selection.set(None);
        });
        self.save_reader_progress_debounced();
    }

    /// Jump to an exact chapter + block index (used by Bookmarks & In-Book Search hits).
    pub fn goto_chapter_block(&self, target_chapter: usize, target_block: usize) {
        let Some(handle) = self.reader_book.get_untracked() else {
            return;
        };
        let total_ch = handle.chapter_count();
        if total_ch == 0 {
            return;
        }
        let idx = target_chapter.min(total_ch - 1);
        let gloss_enabled = self.settings.get_untracked().gloss_enabled;
        let blocks = handle.chapter_blocks_cached(idx, gloss_enabled);
        handle.prefetch_neighbors(idx, gloss_enabled);
        let max_blk = blocks.len().saturating_sub(1);
        let clamped_blk = target_block.min(max_blk);
        batch(|| {
            self.chapter_idx.set(idx);
            self.chapter_blocks.set(blocks);
            self.page_idx.set(0);
            self.active_toc_index.set(None);
            self.pending_target_block.set(Some(clamped_blk));
            self.focus_block_idx.set(clamped_blk);
            self.footnote_preview.set(None);
            self.table_preview.set(None);
            self.word_card.set(None);
            self.selection.set(None);
        });
        self.save_reader_progress_debounced();
    }

    /// Jump to a specific TOC entry (supporting same-chapter fragment / heading sub-sections)
    /// and mark strictly that one TOC row active.
    pub fn goto_toc_entry(
        &self,
        toc_idx: usize,
        target_chapter: usize,
        fragment: Option<String>,
        title: String,
    ) {
        let Some(handle) = self.reader_book.get_untracked() else {
            return;
        };
        let total_ch = handle.chapter_count();
        if total_ch == 0 {
            return;
        }
        let idx = target_chapter.min(total_ch - 1);
        let gloss_enabled = self.settings.get_untracked().gloss_enabled;
        let blocks = handle.chapter_blocks_cached(idx, gloss_enabled);
        let target_blk = resolve_toc_target_block(&blocks, fragment.as_deref(), &title);
        handle.prefetch_neighbors(idx, gloss_enabled);
        batch(|| {
            self.chapter_idx.set(idx);
            self.chapter_blocks.set(blocks);
            self.page_idx.set(0);
            self.active_toc_index.set(Some(toc_idx));
            self.pending_target_block.set(Some(target_blk));
            self.focus_block_idx.set(target_blk);
            self.footnote_preview.set(None);
            self.table_preview.set(None);
            self.word_card.set(None);
            self.selection.set(None);
        });
        self.save_reader_progress_debounced();
    }

    pub fn next_non_blank_chapter(&self) -> bool {
        let Some(handle) = self.reader_book.get_untracked() else {
            return false;
        };
        let target = {
            let book = handle.inner.read().unwrap();
            let mut next = self.chapter_idx.get_untracked() + 1;
            while next < book.chapters.len() && is_blank_pdf_page(&book.chapters[next]) {
                next += 1;
            }
            (next < book.chapters.len()).then_some(next)
        };
        if let Some(next) = target {
            self.goto_chapter(next);
            true
        } else {
            false
        }
    }

    pub fn prev_non_blank_chapter(&self) -> bool {
        self.prev_non_blank_chapter_at(0)
    }

    /// Navigate to the previous non-blank chapter, landing on its last page when turning backward.
    pub fn prev_non_blank_chapter_to_end(&self) -> bool {
        self.prev_non_blank_chapter_at(usize::MAX)
    }

    fn prev_non_blank_chapter_at(&self, initial_page: usize) -> bool {
        let Some(handle) = self.reader_book.get_untracked() else {
            return false;
        };
        let cur = self.chapter_idx.get_untracked();
        if cur == 0 {
            return false;
        }
        let target = {
            let book = handle.inner.read().unwrap();
            let mut prev = cur - 1;
            while prev > 0 && is_blank_pdf_page(&book.chapters[prev]) {
                prev -= 1;
            }
            (!is_blank_pdf_page(&book.chapters[prev])).then_some(prev)
        };
        if let Some(prev) = target {
            self.goto_chapter_at(prev, initial_page);
            true
        } else {
            false
        }
    }

    fn rebuild_open_book_glosses(&self, level: EnglishLevel) {
        let Some(handle) = self.reader_book.get_untracked() else {
            return;
        };
        let gloss_enabled = self.settings.get_untracked().gloss_enabled;
        let idx = self.chapter_idx.get_untracked();
        {
            let mut book = handle.inner.write().unwrap();
            book.glosses = book.lexicon.select_for_domain(level, book.domain);
        }
        handle.clear_block_cache();
        let blocks = handle.chapter_blocks_cached(idx, gloss_enabled);
        handle.prefetch_neighbors(idx, gloss_enabled);
        self.reader_book.set(Some(handle.bumped()));
        self.chapter_blocks.set(blocks);
    }

    pub fn current_location(&self) -> ReaderLocation {
        let ch = self.chapter_idx.get_untracked();
        let (first_blk, _) = self.visible_block_range.get_untracked();
        ReaderLocation {
            chapter: ch,
            block: first_blk,
            scroll: 0.0,
            source: Some(0),
        }
    }

    /// Coalesced background progress write used during rapid page turns (avoids running
    /// SQLite writes + full bookshelf reloads on every single flip).
    pub fn save_reader_progress_debounced(&self) {
        let Some(handle) = self.reader_book.get_untracked() else {
            return;
        };
        let (book_id, is_sample, total) = {
            let book = handle.inner.read().unwrap();
            (book.id.clone(), book.is_sample, book.chapters.len() as i64)
        };
        if is_sample || total == 0 {
            return;
        }
        let next_seq = self.progress_save_seq.get_untracked().wrapping_add(1);
        self.progress_save_seq.set(next_seq);
        let state = *self;
        self.spawn_task(async move {
            timer(Duration::from_millis(260)).await;
            if state.progress_save_seq.get_untracked() != next_seq {
                return;
            }
            let ch = state.chapter_idx.get_untracked();
            let loc = state.current_location().encode();
            fire_db(move |db| {
                let _ = db.update_progress(&book_id, (ch + 1) as i64, total, &loc);
            });
        });
    }

    pub fn save_reader_progress_now(&self) {
        let next_seq = self.progress_save_seq.get_untracked().wrapping_add(1);
        self.progress_save_seq.set(next_seq);
        let Some(handle) = self.reader_book.get_untracked() else {
            return;
        };
        let (book_id, is_sample, total) = {
            let book = handle.inner.read().unwrap();
            (book.id.clone(), book.is_sample, book.chapters.len() as i64)
        };
        if is_sample || total == 0 {
            return;
        }
        let ch = self.chapter_idx.get_untracked();
        let loc = self.current_location().encode();
        let state = *self;
        self.spawn_task(async move {
            if run_db(move |db| db.update_progress(&book_id, (ch + 1) as i64, total, &loc))
                .await
                .is_ok()
            {
                state.refresh_shelf();
            }
        });
    }

    pub fn start_reading_session(&self) {
        let Some(handle) = self.reader_book.get_untracked() else {
            return;
        };
        if handle.is_sample() || self.active_session_id.get_untracked().is_some() {
            return;
        }
        let book_id = handle.id();
        let state = *self;
        self.spawn_task(async move {
            if let Ok(sid) = run_db(move |db| db.start_reading_session(&book_id)).await {
                state.active_session_id.set(Some(sid));
            }
        });
    }

    pub fn finish_reading_session(&self) {
        let Some(sid) = self.active_session_id.get_untracked() else {
            return;
        };
        self.active_session_id.set(None);
        fire_db(move |db| {
            let _ = db.finish_reading_session(&sid);
        });
    }

    /// In-place "Mark as Known": silences ruby glosses immediately with zero layout shift,
    /// persists to `known_words`, and marks matching vocab entry as `mastered`.
    pub fn mark_word_known(&self, lemma: String) {
        let norm = lemmatize(&normalize_token(&lemma));
        self.silenced_lemmas.update(|set| {
            Arc::make_mut(set).insert(norm.clone());
        });
        self.word_card.set(None);
        let state = *self;
        let lemma_db = norm.clone();
        self.spawn_task(async move {
            let res = run_db(move |db| {
                db.add_known_word(&lemma_db, "marked")?;
                let _ = db.vocab_book_set_status(&lemma_db, "mastered");
                db.vocab_book_list()
            })
            .await;
            match res {
                Ok(entries) => {
                    state.vocab_entries.set(entries);
                    state.show_toast(
                        if state.is_english() {
                            format!("Marked \"{norm}\" as known")
                        } else {
                            format!("已将「{norm}」标为认识")
                        },
                        false,
                    );
                }
                Err(e) => {
                    state.silenced_lemmas.update(|set| {
                        Arc::make_mut(set).remove(&norm);
                    });
                    state.show_toast(e, true);
                }
            }
        });
    }

    pub fn add_word_to_vocab(
        &self,
        word: String,
        lemma: String,
        gloss: String,
        context_sentence: Option<String>,
    ) {
        let book_id = self
            .reader_book
            .get_untracked()
            .filter(|b| !b.is_sample())
            .map(|b| b.id());
        let state = *self;
        let en = self.is_english();
        self.spawn_task(async move {
            let norm_lemma = if lemma.trim().is_empty() {
                lemmatize(&normalize_token(&word))
            } else {
                lemma
            };
            let level = word_level(&word);
            let clean_gloss = sanitize_gloss(&gloss).to_string();
            let res = run_db(move |db| {
                let gloss_opt = if clean_gloss.is_empty() {
                    db.get_word_glosses(std::slice::from_ref(&norm_lemma))
                        .ok()
                        .and_then(|v| v.into_iter().next())
                        .map(|g| g.gloss)
                        .filter(|s| !s.trim().is_empty())
                } else {
                    Some(clean_gloss)
                };
                let added = db.vocab_book_add(&VocabBookAddInput {
                    lemma: norm_lemma,
                    word,
                    gloss: gloss_opt,
                    level: Some(level),
                    context_sentence: context_sentence.filter(|s| !s.trim().is_empty()),
                    book_id,
                })?;
                let list = db.vocab_book_list()?;
                Ok((added, list))
            })
            .await;

            match res {
                Ok((added, list)) => {
                    state.vocab_entries.set(list);
                    let msg = if added {
                        if en {
                            "Added to Vocabulary ✓"
                        } else {
                            "已加入生词本 ✓"
                        }
                    } else if en {
                        "Already in Vocabulary"
                    } else {
                        "生词本里已有这个词"
                    };
                    state.word_card.update(|card| {
                        if let Some(c) = card {
                            c.hint = msg.into();
                        }
                    });
                    state.show_toast(msg, false);
                }
                Err(e) => state.show_toast(e, true),
            }
        });
    }

    pub fn open_word_card(&self, word: String, lemma: String, gloss: String, context: String) {
        let gloss = sanitize_gloss(&gloss).to_string();
        let lemma = if lemma.trim().is_empty() {
            lemmatize(&normalize_token(&word))
        } else {
            lemma
        };
        let content = lookup_content(&word, &lemma, &gloss);
        self.word_card.set(Some(WordCardState {
            word,
            lemma,
            gloss,
            context,
            content,
            hint: String::new(),
            copied: false,
        }));
    }

    // ── Torto-inspired Focus Mode, Sentence Split, Table Charts & In-Place Previews ──

    pub fn toggle_focus_mode(&self) {
        let next = !self.focus_mode.get_untracked();
        if next {
            let blocks = self.chapter_blocks.get_untracked();
            let (vis_start, _) = self.visible_block_range.get_untracked();
            let start_blk = blocks
                .iter()
                .enumerate()
                .skip(vis_start.min(blocks.len().saturating_sub(1)))
                .find(|(_, b)| !matches!(b.kind, BlockKind::HorizontalRule))
                .map(|(i, _)| i)
                .unwrap_or(0);
            batch(|| {
                self.focus_block_idx.set(start_blk);
                self.focus_mode.set(true);
                self.word_card.set(None);
                self.selection.set(None);
                self.reader_popover.set(ReaderPopover::None);
            });
        } else {
            let cur_blk = self.focus_block_idx.get_untracked();
            batch(|| {
                self.focus_mode.set(false);
                self.pending_target_block.set(Some(cur_blk));
            });
        }
    }

    /// Move the focused paragraph forward (`+1`) or backward (`-1`), skipping HR dividers
    /// and crossing chapter boundaries seamlessly.
    pub fn step_focus_block(&self, delta: isize) {
        let blocks = self.chapter_blocks.get_untracked();
        if blocks.is_empty() {
            return;
        }
        let cur = self.focus_block_idx.get_untracked().min(blocks.len() - 1);
        if delta > 0 {
            if let Some(next_idx) = ((cur + 1)..blocks.len())
                .find(|&i| !matches!(blocks[i].kind, BlockKind::HorizontalRule))
            {
                batch(|| {
                    self.focus_block_idx.set(next_idx);
                    self.visible_block_range.set((next_idx, next_idx));
                    self.word_card.set(None);
                    self.selection.set(None);
                });
                self.save_reader_progress_debounced();
            } else if self.next_non_blank_chapter() {
                let new_blocks = self.chapter_blocks.get_untracked();
                let first = new_blocks
                    .iter()
                    .position(|b| !matches!(b.kind, BlockKind::HorizontalRule))
                    .unwrap_or(0);
                self.focus_block_idx.set(first);
                self.visible_block_range.set((first, first));
            }
        } else if delta < 0 {
            if let Some(prev_idx) = (0..cur)
                .rev()
                .find(|&i| !matches!(blocks[i].kind, BlockKind::HorizontalRule))
            {
                batch(|| {
                    self.focus_block_idx.set(prev_idx);
                    self.visible_block_range.set((prev_idx, prev_idx));
                    self.word_card.set(None);
                    self.selection.set(None);
                });
                self.save_reader_progress_debounced();
            } else if self.prev_non_blank_chapter_to_end() {
                let new_blocks = self.chapter_blocks.get_untracked();
                let last = new_blocks
                    .iter()
                    .rposition(|b| !matches!(b.kind, BlockKind::HorizontalRule))
                    .unwrap_or(0);
                self.focus_block_idx.set(last);
                self.visible_block_range.set((last, last));
            }
        }
    }

    pub fn toggle_sentence_split(&self, chapter: usize, block_index: usize) -> bool {
        let mut enabled = false;
        self.sentence_split_blocks.update(|set| {
            let m = Arc::make_mut(set);
            if !m.remove(&(chapter, block_index)) {
                m.insert((chapter, block_index));
                enabled = true;
            }
        });
        enabled
    }

    pub fn toggle_table_chart(&self, chapter: usize, block_index: usize) -> bool {
        let mut enabled = false;
        self.chart_table_blocks.update(|set| {
            let m = Arc::make_mut(set);
            if !m.remove(&(chapter, block_index)) {
                m.insert((chapter, block_index));
                enabled = true;
            }
        });
        enabled
    }

    /// Focus Mode key `1`: toggle full-paragraph highlight on the currently focused block.
    pub fn focus_toggle_highlight(&self) {
        let blocks = self.chapter_blocks.get_untracked();
        let idx = self.focus_block_idx.get_untracked();
        let Some(block) = blocks.get(idx) else {
            return;
        };
        if block.plain_text.trim().is_empty() {
            return;
        }
        let Some(handle) = self.reader_book.get_untracked() else {
            return;
        };
        if handle.is_sample() {
            self.show_toast(
                if self.is_english() {
                    "Highlights save on library books"
                } else {
                    "高亮仅保存在书库书籍中"
                },
                false,
            );
            return;
        }
        let ch = self.chapter_idx.get_untracked();
        let b_idx = block.index;
        let existing_ids: Vec<String> = {
            let book = handle.inner.read().unwrap();
            book.highlights
                .get(&ch)
                .into_iter()
                .flatten()
                .filter(|h| h.start_block <= b_idx && h.end_block >= b_idx)
                .map(|h| h.id.clone())
                .collect()
        };
        if !existing_ids.is_empty() {
            self.delete_highlights_by_ids(existing_ids);
            self.show_toast(
                if self.is_english() {
                    "Paragraph highlight removed"
                } else {
                    "已取消本段高亮"
                },
                false,
            );
            return;
        }
        let color_name =
            highlight_color_name_for_slot(self.settings.get_untracked().highlight_color_slot)
                .to_string();
        let range = (b_idx, 0, b_idx, block.plain_text.len());
        let book_id = handle.id();
        let state = *self;
        self.spawn_task(async move {
            let res = run_db(move |db| {
                db.apply_highlight(&book_id, ch, range, &color_name)?;
                db.get_highlights_by_chapter(&book_id)
            })
            .await;
            match res {
                Ok(all_hl) => {
                    state.replace_book_highlights(all_hl);
                    state.show_toast(
                        if state.is_english() {
                            "Paragraph highlighted ✓"
                        } else {
                            "已高亮本段 ✓"
                        },
                        false,
                    );
                }
                Err(e) => state.show_toast(e, true),
            }
        });
    }

    /// Focus Mode key `2`: open Note Composer pre-filled with the active paragraph.
    pub fn focus_open_note(&self) {
        let blocks = self.chapter_blocks.get_untracked();
        let idx = self.focus_block_idx.get_untracked();
        let Some(block) = blocks.get(idx) else {
            return;
        };
        let quote = block.plain_text.trim().to_string();
        if quote.is_empty() {
            return;
        }
        let color = self.pick_distinct_note_color(block.index);
        self.note_composer.set(Some(NoteComposerState {
            quote,
            extra: String::new(),
            selection_range: Some((block.index, 0, block.index, block.plain_text.len())),
            color,
            page_bounds: None,
        }));
    }

    /// Focus Mode key `3`: split or rejoin the focused paragraph sentence-by-sentence.
    pub fn focus_toggle_sentence_split(&self) {
        let blocks = self.chapter_blocks.get_untracked();
        let idx = self.focus_block_idx.get_untracked();
        let Some(block) = blocks.get(idx) else {
            return;
        };
        if !matches!(block.kind, BlockKind::Paragraph { .. } | BlockKind::Blockquote { .. }) {
            return;
        }
        let ch = self.chapter_idx.get_untracked();
        let enabled = self.toggle_sentence_split(ch, block.index);
        self.show_toast(
            if enabled {
                self.t("sentence_split")
            } else {
                self.t("sentence_join")
            },
            false,
        );
    }

    /// Focus Mode key `4`: toggle numeric `Table` between table and native bar chart.
    pub fn focus_toggle_table_chart(&self) {
        let blocks = self.chapter_blocks.get_untracked();
        let idx = self.focus_block_idx.get_untracked();
        let Some(block) = blocks.get(idx) else {
            return;
        };
        if let BlockKind::Table { rows } = &block.kind
            && extract_table_chart(rows).is_some()
        {
            let ch = self.chapter_idx.get_untracked();
            self.toggle_table_chart(ch, block.index);
        } else {
            self.show_toast(
                if self.is_english() {
                    "Current block is not a numeric table"
                } else {
                    "当前段落不是可转为图表的数值数据表"
                },
                false,
            );
        }
    }

    /// Focus Mode key `0`: preview active image/table or detect `Fig. N` / `Table N` / `图 N` / `表 N`.
    pub fn focus_preview_reference(&self) {
        let blocks = self.chapter_blocks.get_untracked();
        let idx = self.focus_block_idx.get_untracked();
        let Some(block) = blocks.get(idx) else {
            return;
        };
        match &block.kind {
            BlockKind::Image { src, .. } => {
                self.lightbox_image
                    .set(Some(LightboxImage::FilePath(src.clone())));
                return;
            }
            BlockKind::MathFigure { png_bytes, .. } => {
                self.lightbox_image
                    .set(Some(LightboxImage::PngBytes(png_bytes.clone())));
                return;
            }
            BlockKind::Table { .. } => {
                self.table_preview.set(Some(TablePreviewState {
                    title: format!("{} · §{}", self.t("table_label"), block.index + 1),
                    block: block.clone(),
                }));
                return;
            }
            _ => {}
        }

        if let Some(mref) = detect_media_reference(&block.plain_text)
            && let Some(target_idx) = find_referenced_block(&blocks, &mref)
            && let Some(target_blk) = blocks.get(target_idx)
        {
            match &target_blk.kind {
                BlockKind::Image { src, .. } => {
                    self.lightbox_image
                        .set(Some(LightboxImage::FilePath(src.clone())));
                    return;
                }
                BlockKind::MathFigure { png_bytes, .. } => {
                    self.lightbox_image
                        .set(Some(LightboxImage::PngBytes(png_bytes.clone())));
                    return;
                }
                BlockKind::Table { .. } => {
                    self.table_preview.set(Some(TablePreviewState {
                        title: mref.label,
                        block: target_blk.clone(),
                    }));
                    return;
                }
                _ => {}
            }
        }
        self.show_toast(self.t("no_reference_found"), false);
    }

    /// Focus Mode key `Tab`: open Reader AI sidebar with the focused `[§N]` paragraph pinned as context.
    pub fn focus_ask_ai(&self) {
        let blocks = self.chapter_blocks.get_untracked();
        let idx = self.focus_block_idx.get_untracked();
        if let Some(block) = blocks.get(idx) {
            let quote = block.plain_text.trim().to_string();
            if !quote.is_empty() {
                self.ai_prefill_quote.set(Some((block.index + 1, quote)));
            }
        }
        self.reader_popover.set(ReaderPopover::None);
        self.reader_ai_open.set(true);
    }

    pub fn open_footnote_preview(
        &self,
        label: String,
        text: String,
        target_chapter: usize,
        target_block: usize,
    ) {
        self.word_card.set(None);
        self.selection.set(None);
        self.footnote_preview.set(Some(FootnotePreviewState {
            label,
            text,
            target_chapter,
            target_block,
        }));
    }

    /// Send a Reader AI `/` slash command grounded in numbered `[§N]` chapter passages so the
    /// assistant's response includes clickable `[§N]` original-passage jump pills.
    pub fn send_reader_slash_command(&self, display_prompt: String, instruction: String) {
        let blocks = self.chapter_blocks.get_untracked();
        let pinned = self.ai_prefill_quote.get_untracked();
        let focus_hint = if let Some((sec, _)) = &pinned {
            Some(sec.saturating_sub(1))
        } else if self.focus_mode.get_untracked() {
            Some(self.focus_block_idx.get_untracked())
        } else {
            Some(self.visible_block_range.get_untracked().0)
        };
        let chapter_title = self
            .reader_book
            .get_untracked()
            .map(|b| b.chapter_title(self.chapter_idx.get_untracked()))
            .unwrap_or_default();
        let context = build_chapter_ai_context(&blocks, focus_hint, 4200);
        let pinned_note = pinned
            .as_ref()
            .map(|(sec, q)| format!("当前聚焦段落 [§{sec}]：\n“{q}”\n\n"))
            .unwrap_or_default();
        let cite_rule = if self.is_english() {
            "When referencing specific passages, cite their exact markers like [§1], [§3] so the reader can jump directly to them."
        } else {
            "引用原文论据时，请务必保留对应段落编号（如 [§1]、[§3]），以便读者一键跳转原文。"
        };
        let wire_prompt = if context.is_empty() {
            instruction
        } else {
            format!(
                "章节：{chapter_title}\n{pinned_note}指令：{instruction}\n{cite_rule}\n\n---\n带编号原文摘录：\n{context}"
            )
        };
        self.ai_prefill_quote.set(None);
        self.send_chat_message_with_wire(display_prompt, wire_prompt, true);
    }

    pub fn toggle_bookmark(&self) {
        let Some(handle) = self.reader_book.get_untracked() else {
            return;
        };
        if handle.is_sample() {
            self.show_toast(
                if self.is_english() {
                    "Bookmarks apply to library books"
                } else {
                    "书签仅保存在书库书籍中"
                },
                false,
            );
            return;
        }
        let total_ch = handle.chapter_count();
        let loc = self.current_location();
        let existing = self.reader_bookmarks.get_untracked().into_iter().find(|bm| {
            bookmark_covers_location(ReaderLocation::decode(&bm.location, total_ch), loc)
        });
        let book_id = handle.id();
        let ch_idx = self.chapter_idx.get_untracked();
        let chapter_title = {
            let t = handle.chapter_title(ch_idx);
            if t.is_empty() {
                format!("Ch {}", ch_idx + 1)
            } else {
                t
            }
        };
        let excerpt: String = self
            .chapter_blocks
            .get_untracked()
            .iter()
            .find(|b| !b.plain_text.trim().is_empty())
            .map(|b| b.plain_text.trim().chars().take(52).collect())
            .unwrap_or_default();
        let label = if excerpt.is_empty() {
            chapter_title
        } else {
            format!("{chapter_title} · {excerpt}")
        };
        let state = *self;
        let en = self.is_english();
        self.spawn_task(async move {
            let res = if let Some(bm) = existing {
                run_db(move |db| {
                    db.delete_bookmark(&book_id, &bm.id)?;
                    let list = db.get_bookmarks(&book_id)?;
                    Ok((false, list))
                })
                .await
            } else {
                let encoded = loc.encode();
                run_db(move |db| {
                    db.add_bookmark(&book_id, &encoded, &label)?;
                    let list = db.get_bookmarks(&book_id)?;
                    Ok((true, list))
                })
                .await
            };
            match res {
                Ok((added, list)) => {
                    state.reader_bookmarks.set(list);
                    state.show_toast(
                        if added {
                            if en { "Bookmark added" } else { "已添加书签" }
                        } else if en {
                            "Bookmark removed"
                        } else {
                            "已移除书签"
                        },
                        false,
                    );
                }
                Err(e) => state.show_toast(e, true),
            }
        });
    }

    pub fn is_current_bookmarked(&self) -> bool {
        let Some(handle) = self.reader_book.get() else {
            return false;
        };
        let total_ch = handle.chapter_count();
        let loc = ReaderLocation {
            chapter: self.chapter_idx.get(),
            block: self.page_idx.get().min(10_000).saturating_mul(5),
            scroll: 0.0,
            source: Some(0),
        };
        self.reader_bookmarks.get().iter().any(|bm| {
            bookmark_covers_location(ReaderLocation::decode(&bm.location, total_ch), loc)
        })
    }

    pub fn has_overlapping_highlights(&self) -> bool {
        let Some(sel) = self.selection.get_untracked() else {
            return false;
        };
        let Some(handle) = self.reader_book.get_untracked() else {
            return false;
        };
        let ch = self.chapter_idx.get_untracked();
        let book = handle.inner.read().unwrap();
        book.highlights
            .get(&ch)
            .into_iter()
            .flatten()
            .any(|h| {
                let hs = (h.start_block, h.start_char);
                let he = (h.end_block, h.end_char);
                let ss = (sel.block_index, sel.start_char);
                let se = (sel.block_index, sel.end_char);
                hs < se && ss < he
            })
    }

    pub fn apply_selection_highlight(&self, color: Option<&str>) {
        let Some(sel) = self.selection.get_untracked() else {
            return;
        };
        let Some(handle) = self.reader_book.get_untracked() else {
            return;
        };
        if handle.is_sample() {
            self.show_toast(
                if self.is_english() {
                    "Highlights save on library books"
                } else {
                    "高亮仅保存在书库书籍中"
                },
                false,
            );
            return;
        }
        if sel.start_char >= sel.end_char {
            self.show_toast(
                if self.is_english() {
                    "Could not locate highlight range"
                } else {
                    "未能定位所选文本范围"
                },
                true,
            );
            return;
        }
        let ch = self.chapter_idx.get_untracked();
        let color_name = color
            .unwrap_or_else(|| {
                highlight_color_name_for_slot(self.settings.get_untracked().highlight_color_slot)
            })
            .to_string();
        let range = (sel.block_index, sel.start_char, sel.block_index, sel.end_char);
        let book_id = handle.id();
        let state = *self;

        self.spawn_task(async move {
            let res = run_db(move |db| {
                db.apply_highlight(&book_id, ch, range, &color_name)?;
                db.get_highlights_by_chapter(&book_id)
            })
            .await;
            match res {
                Ok(all_hl) => {
                    state.replace_book_highlights(all_hl);
                    state.selection.set(None);
                }
                Err(e) => state.show_toast(e, true),
            }
        });
    }

    pub fn remove_overlapping_highlights(&self) {
        let Some(sel) = self.selection.get_untracked() else {
            return;
        };
        let Some(handle) = self.reader_book.get_untracked() else {
            return;
        };
        let ch = self.chapter_idx.get_untracked();
        let ids: Vec<String> = {
            let book = handle.inner.read().unwrap();
            book.highlights
                .get(&ch)
                .into_iter()
                .flatten()
                .filter(|h| {
                    let hs = (h.start_block, h.start_char);
                    let he = (h.end_block, h.end_char);
                    let ss = (sel.block_index, sel.start_char);
                    let se = (sel.block_index, sel.end_char);
                    hs < se && ss < he
                })
                .map(|h| h.id.clone())
                .collect()
        };
        if ids.is_empty() {
            return;
        }
        self.delete_highlights_by_ids(ids);
        self.selection.set(None);
    }

    pub fn delete_highlights_by_ids(&self, ids: Vec<String>) {
        let Some(handle) = self.reader_book.get_untracked() else {
            return;
        };
        if handle.is_sample() || ids.is_empty() {
            return;
        }
        let book_id = handle.id();
        let state = *self;
        self.spawn_task(async move {
            let res = run_db(move |db| {
                db.delete_highlights(&book_id, &ids)?;
                db.get_highlights_by_chapter(&book_id)
            })
            .await;
            if let Ok(all_hl) = res {
                state.replace_book_highlights(all_hl);
            }
        });
    }

    fn replace_book_highlights(&self, highlights: HashMap<usize, Vec<Highlight>>) {
        let Some(handle) = self.reader_book.get_untracked() else {
            return;
        };
        let idx = self.chapter_idx.get_untracked();
        let gloss_enabled = self.settings.get_untracked().gloss_enabled;
        {
            let mut book = handle.inner.write().unwrap();
            book.highlights = highlights;
        }
        handle.clear_block_cache();
        let blocks = handle.chapter_blocks_cached(idx, gloss_enabled);
        batch(|| {
            self.reader_book.set(Some(handle.bumped()));
            self.chapter_blocks.set(blocks);
            self.reader_highlights_rev.update(|v| *v += 1);
        });
    }

    pub fn run_reader_search(&self, query: String) {
        self.reader_search_query.set(query.clone());
        let trimmed = query.trim().to_lowercase();
        if trimmed.is_empty() {
            self.reader_search_hits.set(Vec::new());
            return;
        }
        let Some(handle) = self.reader_book.get_untracked() else {
            return;
        };
        let inner = handle.inner.clone();
        let state = *self;
        self.spawn_task(async move {
            let hits = run_off_thread(move || {
                let book = inner.read().unwrap();
                let mut found = Vec::new();
                'outer: for (ch_i, ch) in book.chapters.iter().enumerate() {
                    let blocks = readwise_core::books::epub_meta::split_blocks(&ch.html);
                    for (blk_i, blk) in blocks.iter().enumerate() {
                        let plain = readwise_core::vocab::annotate::rendered_text(blk);
                        let lower = plain.to_lowercase();
                        if let Some(pos) = lower.find(&trimmed) {
                            let start = plain[..pos.min(plain.len())]
                                .char_indices()
                                .rev()
                                .nth(48)
                                .map_or(0, |(idx, _)| idx);
                            let end = plain[pos.min(plain.len())..]
                                .char_indices()
                                .nth(72)
                                .map_or(plain.len(), |(idx, _)| pos.min(plain.len()) + idx);
                            let excerpt = format!(
                                "{}{}{}",
                                if start > 0 { "…" } else { "" },
                                plain[start..end].trim(),
                                if end < plain.len() { "…" } else { "" }
                            );
                            found.push(ReaderSearchHit {
                                chapter: ch_i,
                                block: blk_i,
                                excerpt,
                            });
                            if found.len() >= 100 {
                                break 'outer;
                            }
                        }
                    }
                }
                found
            })
            .await
            .unwrap_or_default();
            state.reader_search_hits.set(hits);
        });
    }

    // ── Notes ───────────────────────────────────────────────────────────────────

    pub fn refresh_all_notes(&self) {
        let state = *self;
        self.spawn_task(async move {
            if let Ok(notes) = run_db(|db| db.get_all_notes()).await {
                state.all_notes.set(notes);
            }
        });
    }

    /// Choose an ink color not yet used by existing anchored notes on `block_idx` so sibling
    /// notes on the same line render as distinct colored segments.
    pub fn pick_distinct_note_color(&self, block_idx: usize) -> String {
        let ch = self.chapter_idx.get_untracked();
        let used: Vec<String> = self
            .reader_book
            .get_untracked()
            .map(|h| {
                h.chapter_anchored_notes(ch)
                    .into_iter()
                    .filter(|n| n.start_block <= block_idx && n.end_block >= block_idx)
                    .map(|n| n.color)
                    .collect()
            })
            .unwrap_or_default();
        let refs: Vec<&str> = used.iter().map(String::as_str).collect();
        next_distinct_note_color(&refs).to_string()
    }

    pub fn open_inline_note_composer(
        &self,
        quote: String,
        range: (usize, usize, usize, usize),
        page_bounds: Option<Bounds<Points>>,
    ) {
        let color = self.pick_distinct_note_color(range.0);
        batch(|| {
            self.active_note_id.set(None);
            self.hovered_note_id.set(None);
            self.note_whisper_bounds.set(None);
            self.active_note_bounds.set(None);
            self.selection.set(None);
            self.note_composer.set(Some(NoteComposerState {
                quote,
                extra: String::new(),
                selection_range: Some(range),
                color,
                page_bounds,
            }));
        });
    }

    fn replace_book_anchored_notes(&self, notes_map: HashMap<usize, Vec<AnchoredNote>>) {
        let Some(handle) = self.reader_book.get_untracked() else {
            return;
        };
        let idx = self.chapter_idx.get_untracked();
        let gloss_enabled = self.settings.get_untracked().gloss_enabled;
        {
            let mut book = handle.inner.write().unwrap();
            book.anchored_notes = notes_map;
        }
        handle.clear_block_cache();
        let blocks = handle.chapter_blocks_cached(idx, gloss_enabled);
        batch(|| {
            self.reader_book.set(Some(handle.bumped()));
            self.chapter_blocks.set(blocks);
            self.reader_anchored_notes_rev.update(|v| *v += 1);
        });
    }

    /// Create a colored right-edge anchored note on the selected range (works on both persisted
    /// SQLite books and in-memory sample chapters).
    pub fn create_anchored_note_from_composer(
        &self,
        quote: String,
        body: String,
        color: String,
        range: (usize, usize, usize, usize),
    ) {
        let trimmed = body.trim().to_string();
        if trimmed.is_empty() {
            self.show_toast(
                if self.is_english() {
                    "Please enter a note"
                } else {
                    "请输入笔记内容"
                },
                true,
            );
            return;
        }
        let Some(handle) = self.reader_book.get_untracked() else {
            return;
        };
        let ch = self.chapter_idx.get_untracked();
        let (book_id, is_sample) = {
            let book = handle.inner.read().unwrap();
            (book.id.clone(), book.is_sample)
        };
        if is_sample {
            use std::sync::atomic::{AtomicU64, Ordering};
            static SAMPLE_NOTE_SEQ: AtomicU64 = AtomicU64::new(1);
            let now = now_epoch_ms();
            let seq = SAMPLE_NOTE_SEQ.fetch_add(1, Ordering::Relaxed);
            let note = AnchoredNote {
                id: format!("sample-note-{now}-{seq}"),
                chapter: ch,
                start_block: range.0,
                start_char: range.1,
                end_block: range.2,
                end_char: range.3,
                color,
                quote,
                note: trimmed,
                created_at: now,
                updated_at: now,
            };
            let mut map = handle.inner.read().unwrap().anchored_notes.clone();
            let list = map.entry(ch).or_default();
            list.push(note);
            list.sort_by_key(|n| (n.start_block, n.start_char, n.created_at));
            self.replace_book_anchored_notes(map);
            self.note_composer.set(None);
            self.show_toast(
                if self.is_english() {
                    "Note saved ✓"
                } else {
                    "笔记已保存 ✓"
                },
                false,
            );
            return;
        }

        let state = *self;
        self.spawn_task(async move {
            let res = run_db(move |db| {
                db.create_anchored_note(&book_id, ch, range, &color, &quote, &trimmed)?;
                db.get_anchored_notes_by_chapter(&book_id)
            })
            .await;
            match res {
                Ok(notes_map) => {
                    state.replace_book_anchored_notes(notes_map);
                    state.note_composer.set(None);
                    state.show_toast(
                        if state.is_english() {
                            "Note saved ✓"
                        } else {
                            "笔记已保存 ✓"
                        },
                        false,
                    );
                }
                Err(e) => state.show_toast(e, true),
            }
        });
    }

    pub fn update_anchored_note(&self, note_id: String, body: String, color: String) {
        let trimmed = body.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        let Some(handle) = self.reader_book.get_untracked() else {
            return;
        };
        let (book_id, is_sample) = {
            let book = handle.inner.read().unwrap();
            (book.id.clone(), book.is_sample)
        };
        if is_sample {
            let now = now_epoch_ms();
            let mut map = handle.inner.read().unwrap().anchored_notes.clone();
            for list in map.values_mut() {
                if let Some(n) = list.iter_mut().find(|n| n.id == note_id) {
                    n.note = trimmed.clone();
                    n.color = color.clone();
                    n.updated_at = now;
                }
            }
            self.replace_book_anchored_notes(map);
            self.show_toast(
                if self.is_english() {
                    "Note updated"
                } else {
                    "笔记已更新"
                },
                false,
            );
            return;
        }
        let state = *self;
        self.spawn_task(async move {
            let res = run_db(move |db| {
                db.update_anchored_note(&book_id, &note_id, &trimmed, &color)?;
                db.get_anchored_notes_by_chapter(&book_id)
            })
            .await;
            match res {
                Ok(notes_map) => {
                    state.replace_book_anchored_notes(notes_map);
                    state.show_toast(
                        if state.is_english() {
                            "Note updated"
                        } else {
                            "笔记已更新"
                        },
                        false,
                    );
                }
                Err(e) => state.show_toast(e, true),
            }
        });
    }

    /// Return all anchored margin-dash notes in the current chapter ordered strictly in reading
    /// flow `(start_block, start_char, created_at)` for sequential review navigation.
    pub fn ordered_chapter_notes(&self) -> Vec<AnchoredNote> {
        let _rev = self.reader_anchored_notes_rev.get_untracked();
        let ch = self.chapter_idx.get_untracked();
        let mut list = self
            .reader_book
            .get_untracked()
            .map(|b| b.chapter_anchored_notes(ch))
            .unwrap_or_default();
        list.sort_by_key(|n| (n.start_block, n.start_char, n.created_at));
        list
    }

    /// Return 1-based `(position, total)` of `note_id` inside the current chapter's reading order.
    pub fn active_note_chapter_position(&self, note_id: &str) -> Option<(usize, usize)> {
        let ordered = self.ordered_chapter_notes();
        let pos = ordered.iter().position(|n| n.id == note_id)?;
        Some((pos + 1, ordered.len()))
    }

    /// Step sequentially forward (`delta > 0`) or backward (`delta < 0`) through the current
    /// chapter's anchored notes, automatically navigating to the target note's spread when needed.
    pub fn step_active_note(&self, delta: isize) -> bool {
        let ordered = self.ordered_chapter_notes();
        if ordered.is_empty() {
            return false;
        }
        let target_idx = if let Some(cur_id) = self.active_note_id.get_untracked()
            && let Some(cur_idx) = ordered.iter().position(|n| n.id == cur_id)
        {
            let next = cur_idx as isize + delta;
            if next < 0 || next >= ordered.len() as isize {
                return false;
            }
            next as usize
        } else {
            // Start review on the first (or last) note visible on the current page, else chapter start/end.
            let (vis_start, vis_end) = self.visible_block_range.get_untracked();
            if delta >= 0 {
                ordered
                    .iter()
                    .position(|n| n.start_block >= vis_start && n.start_block < vis_end)
                    .or_else(|| ordered.iter().position(|n| n.start_block >= vis_start))
                    .unwrap_or(0)
            } else {
                ordered
                    .iter()
                    .rposition(|n| n.start_block >= vis_start && n.start_block < vis_end)
                    .or_else(|| ordered.iter().rposition(|n| n.start_block < vis_end))
                    .unwrap_or(ordered.len() - 1)
            }
        };

        let target = &ordered[target_idx];
        let (vis_start, vis_end) = self.visible_block_range.get_untracked();
        let need_jump = target.start_block < vis_start || target.start_block >= vis_end;
        batch(|| {
            self.selection.set(None);
            self.note_composer.set(None);
            self.hovered_note_id.set(None);
            self.active_note_editing.set(false);
            if need_jump {
                self.goto_chapter_block(target.chapter, target.start_block);
            }
            self.active_note_id.set(Some(target.id.clone()));
        });
        true
    }

    pub fn delete_anchored_note(&self, note_id: String) {
        let Some(handle) = self.reader_book.get_untracked() else {
            return;
        };
        let (book_id, is_sample) = {
            let book = handle.inner.read().unwrap();
            (book.id.clone(), book.is_sample)
        };
        if self.active_note_id.get_untracked().as_deref() == Some(note_id.as_str()) {
            self.active_note_id.set(None);
            self.active_note_editing.set(false);
            self.active_note_bounds.set(None);
        }
        if self.hovered_note_id.get_untracked().as_deref() == Some(note_id.as_str()) {
            self.hovered_note_id.set(None);
            self.note_whisper_bounds.set(None);
        }
        if is_sample {
            let mut map = handle.inner.read().unwrap().anchored_notes.clone();
            for list in map.values_mut() {
                list.retain(|n| n.id != note_id);
            }
            map.retain(|_, v| !v.is_empty());
            self.replace_book_anchored_notes(map);
            self.show_toast(
                if self.is_english() {
                    "Note deleted"
                } else {
                    "笔记已删除"
                },
                false,
            );
            return;
        }
        let state = *self;
        self.spawn_task(async move {
            let res = run_db(move |db| {
                db.delete_anchored_note(&book_id, &note_id)?;
                db.get_anchored_notes_by_chapter(&book_id)
            })
            .await;
            match res {
                Ok(notes_map) => {
                    state.replace_book_anchored_notes(notes_map);
                    state.show_toast(
                        if state.is_english() {
                            "Note deleted"
                        } else {
                            "笔记已删除"
                        },
                        false,
                    );
                }
                Err(e) => state.show_toast(e, true),
            }
        });
    }

    pub fn create_reader_note(&self, quote: String, extra: String) {
        let Some(handle) = self.reader_book.get_untracked() else {
            return;
        };
        let (book_id, is_sample, title, author) = {
            let book = handle.inner.read().unwrap();
            (
                book.id.clone(),
                book.is_sample,
                book.title.clone(),
                book.author.clone(),
            )
        };
        if is_sample {
            self.show_toast("示例章节不写入数据库笔记", false);
            return;
        }
        let content = format_note_content(&quote, &extra);
        if content.trim().is_empty() {
            return;
        }
        let range = self
            .note_composer
            .get_untracked()
            .and_then(|c| c.selection_range);
        let ch = self.chapter_idx.get_untracked();
        let color =
            highlight_color_name_for_slot(self.settings.get_untracked().highlight_color_slot)
                .to_string();
        let state = *self;
        self.spawn_task(async move {
            let res = run_db(move |db| {
                db.create_note(&book_id, &title, &author, &content)?;
                if let Some(r) = range {
                    let _ = db.apply_highlight(&book_id, ch, r, &color);
                }
                let book_notes = db.get_notes_by_book(&book_id)?;
                let all_notes = db.get_all_notes()?;
                let hl = db.get_highlights_by_chapter(&book_id)?;
                Ok((book_notes, all_notes, hl))
            })
            .await;
            match res {
                Ok((book_notes, all_notes, hl)) => {
                    state.reader_notes.set(book_notes);
                    state.all_notes.set(all_notes);
                    state.replace_book_highlights(hl);
                    state.note_composer.set(None);
                    state.selection.set(None);
                    state.show_toast(
                        if state.is_english() {
                            "Note saved ✓"
                        } else {
                            "笔记已保存 ✓"
                        },
                        false,
                    );
                }
                Err(e) => state.show_toast(e, true),
            }
        });
    }

    pub fn update_note_body(&self, note_id: String, quote: String, extra: String) {
        let content = format_note_content(&quote, &extra);
        let book_id = self
            .reader_book
            .get_untracked()
            .filter(|b| !b.is_sample())
            .map(|b| b.id());
        let state = *self;
        self.spawn_task(async move {
            let res = run_db(move |db| {
                db.update_note(&note_id, &content)?;
                let all = db.get_all_notes()?;
                let book_notes = match &book_id {
                    Some(id) => Some(db.get_notes_by_book(id)?),
                    None => None,
                };
                Ok((all, book_notes))
            })
            .await;
            match res {
                Ok((all, book_notes)) => {
                    state.all_notes.set(all);
                    if let Some(bn) = book_notes {
                        state.reader_notes.set(bn);
                    }
                    state.show_toast(
                        if state.is_english() {
                            "Note updated"
                        } else {
                            "笔记已更新"
                        },
                        false,
                    );
                }
                Err(e) => state.show_toast(e, true),
            }
        });
    }

    pub fn delete_note(&self, note_id: String) {
        let book_id = self
            .reader_book
            .get_untracked()
            .filter(|b| !b.is_sample())
            .map(|b| b.id());
        let state = *self;
        self.spawn_task(async move {
            let res = run_db(move |db| {
                db.delete_note(&note_id)?;
                let all = db.get_all_notes()?;
                let book_notes = match &book_id {
                    Some(id) => Some(db.get_notes_by_book(id)?),
                    None => None,
                };
                Ok((all, book_notes))
            })
            .await;
            if let Ok((all, book_notes)) = res {
                state.all_notes.set(all);
                if let Some(bn) = book_notes {
                    state.reader_notes.set(bn);
                }
            }
        });
    }

    // ── Vocabulary & FSRS-5 Review ──────────────────────────────────────────────

    pub fn refresh_vocab(&self) {
        let state = *self;
        self.spawn_task(async move {
            if let Ok(entries) = run_db(|db| db.vocab_book_list()).await {
                state.vocab_entries.set(entries);
            }
        });
    }

    pub fn set_vocab_status(&self, lemma: String, status: &'static str) {
        let state = *self;
        let check_lemma = lemma.clone();
        self.spawn_task(async move {
            let res = run_db(move |db| {
                db.vocab_book_set_status(&lemma, status)?;
                if status == "mastered" {
                    let _ = db.add_known_word(&lemma, "mastered");
                }
                db.vocab_book_list()
            })
            .await;
            if let Ok(entries) = res {
                state.vocab_entries.set(entries);
                if status == "mastered" {
                    state.silenced_lemmas.update(|s| {
                        Arc::make_mut(s).insert(check_lemma);
                    });
                }
            }
        });
    }

    pub fn remove_vocab(&self, lemma: String) {
        let state = *self;
        self.spawn_task(async move {
            if let Ok(entries) = run_db(move |db| {
                db.vocab_book_remove(&lemma)?;
                db.vocab_book_list()
            })
            .await
            {
                state.vocab_entries.set(entries);
                state.vocab_menu_lemma.set(None);
            }
        });
    }

    pub fn start_vocab_review(&self, single_lemma: Option<String>) {
        let entries = self.vocab_entries.get_untracked();
        let now = now_epoch_ms();
        let queue: Vec<String> = if let Some(lemma) = single_lemma {
            vec![lemma]
        } else {
            let due = build_due_queue(&entries, now);
            let source = if !due.is_empty() {
                due
            } else {
                build_early_review_queue(&entries)
            };
            source.into_iter().take(DEFAULT_REVIEW_GROUP_SIZE).collect()
        };
        if queue.is_empty() {
            return;
        }
        let first_word = entries
            .iter()
            .find(|e| e.lemma == queue[0])
            .map(|e| e.word.clone());
        self.vocab_menu_lemma.set(None);
        self.review_session.set(Some(VocabReviewState {
            queue,
            cursor: 0,
            revealed: false,
            selected_rating: 2, // default Good
            reviewed_count: 0,
            newly_mastered: 0,
            finished: false,
        }));
        if self.vocab_auto_speak.get_untracked()
            && let Some(word) = first_word
        {
            speak_text(word, self.accent_pref.get_untracked());
        }
    }

    pub fn submit_fsrs_rating(&self, rating: FsrsRating) {
        let Some(mut sess) = self.review_session.get_untracked() else {
            return;
        };
        if sess.finished || !sess.revealed {
            return;
        }
        let Some(lemma) = sess.queue.get(sess.cursor).cloned() else {
            return;
        };
        let state = *self;
        let lemma_for_db = lemma.clone();
        self.spawn_task(async move {
            let now = now_epoch_ms();
            let res = run_db(move |db| {
                let outcome = db.vocab_book_review_fsrs(&lemma_for_db, rating, now)?;
                if outcome.graduated_to_mastered {
                    let _ = db.add_known_word(&lemma_for_db, "fsrs");
                } else if outcome.demoted_to_learning {
                    let _ = db.remove_known_word(&lemma_for_db);
                }
                let entries = db.vocab_book_list()?;
                Ok((outcome, entries))
            })
            .await;

            match res {
                Ok((outcome, entries)) => {
                    if outcome.graduated_to_mastered {
                        sess.newly_mastered += 1;
                        state.silenced_lemmas.update(|s| {
                            Arc::make_mut(s).insert(lemma.clone());
                        });
                    }
                    sess.reviewed_count += 1;
                    if rating == FsrsRating::Again {
                        // Re-queue 3 cards later in this session.
                        let insert_at = (sess.cursor + 4).min(sess.queue.len());
                        sess.queue.insert(insert_at, lemma);
                    }
                    sess.cursor += 1;
                    sess.revealed = false;
                    sess.selected_rating = 2;
                    if sess.cursor >= sess.queue.len() {
                        sess.finished = true;
                    }
                    let next_word = if !sess.finished {
                        sess.queue.get(sess.cursor).and_then(|l| {
                            entries.iter().find(|e| &e.lemma == l).map(|e| e.word.clone())
                        })
                    } else {
                        None
                    };
                    state.vocab_entries.set(entries);
                    state.review_session.set(Some(sess));
                    if state.vocab_auto_speak.get_untracked()
                        && let Some(word) = next_word
                    {
                        speak_text(word, state.accent_pref.get_untracked());
                    }
                }
                Err(e) => state.show_toast(e, true),
            }
        });
    }

    // ── Statistics ──────────────────────────────────────────────────────────────

    pub fn refresh_statistics(&self) {
        let state = *self;
        self.spawn_task(async move {
            if let Ok(snap) = run_db(|db| db.statistics_snapshot()).await {
                state.stats.set(Some(snap));
            }
        });
    }

    // ── AI Chat, Skills & Local llama.cpp ───────────────────────────────────────

    pub fn refresh_skills(&self) {
        let state = *self;
        self.spawn_task(async move {
            if let Ok(list) = run_db(|db| db.list_skills()).await {
                state.skills.set(list);
            }
        });
    }

    pub fn save_skill(&self, id: Option<String>, name: String, content: String, is_active: bool) {
        let state = *self;
        self.spawn_task(async move {
            let res = run_db(move |db| {
                match id {
                    Some(id) => {
                        db.update_skill(&id, &name, &content, is_active)?;
                    }
                    None => {
                        db.create_skill(&name, &content, is_active)?;
                    }
                }
                db.list_skills()
            })
            .await;
            match res {
                Ok(list) => {
                    state.skills.set(list);
                    state.show_toast(
                        if state.is_english() {
                            "Skill saved ✓"
                        } else {
                            "技能模板已保存 ✓"
                        },
                        false,
                    );
                }
                Err(e) => state.show_toast(e, true),
            }
        });
    }

    pub fn toggle_skill(&self, id: String, is_active: bool) {
        let state = *self;
        self.spawn_task(async move {
            if let Ok(list) = run_db(move |db| {
                db.set_skill_active(&id, is_active)?;
                db.list_skills()
            })
            .await
            {
                state.skills.set(list);
            }
        });
    }

    pub fn delete_skill(&self, id: String) {
        let state = *self;
        let check_id = id.clone();
        self.spawn_task(async move {
            match run_db(move |db| {
                db.delete_skill(&id)?;
                db.list_skills()
            })
            .await
            {
                Ok(list) => {
                    state.skills.set(list);
                    if state
                        .pending_skill
                        .get_untracked()
                        .is_some_and(|s| s.id == check_id)
                    {
                        state.pending_skill.set(None);
                    }
                }
                Err(e) => state.show_toast(e, true),
            }
        });
    }

    pub fn active_system_prompt(&self) -> String {
        let prompts: Vec<String> = self
            .skills
            .get_untracked()
            .into_iter()
            .filter(|s| s.is_system && s.is_active && !s.content.trim().is_empty())
            .map(|s| s.content.trim().to_string())
            .collect();
        if prompts.is_empty() {
            "You are a concise reading assistant. Explain English text clearly, and answer in the user's language.".to_string()
        } else {
            prompts.join("\n\n")
        }
    }

    pub fn stop_chat_stream(&self) {
        if let Ok(mut guard) = self.handles.get_untracked().lock()
            && let Some(stream) = guard.ai_stream.take()
        {
            stream.cancel();
        }
        let partial = self.chat_streaming.get_untracked();
        if !partial.trim().is_empty() {
            self.chat_messages.update(|msgs| {
                msgs.push(ChatMsg {
                    is_user: false,
                    text: partial,
                });
            });
            self.persist_chat_thread();
        }
        self.chat_streaming.set(String::new());
        self.chat_is_streaming.set(false);
        self.chat_thinking.set(false);
        self.chat_status.set(self.t("answer_stopped").into());
    }

    pub fn start_new_chat(&self) {
        if self.chat_is_streaming.get_untracked() {
            self.stop_chat_stream();
        }
        self.chat_thread_id.set(None);
        self.chat_messages.set(Vec::new());
        self.chat_streaming.set(String::new());
        self.chat_thinking.set(false);
        self.chat_status.set(String::new());
    }

    pub fn send_chat_message(&self, raw_prompt: String, open_reader_panel: bool) -> bool {
        let trimmed = raw_prompt.trim();
        if trimmed.is_empty() {
            return false;
        }
        // If the user pinned a `[§N]` paragraph quote from Focus Mode, attach it on the wire.
        let (display_text, wire_base) = if open_reader_panel
            && let Some((sec, quote)) = self.ai_prefill_quote.get_untracked()
        {
            self.ai_prefill_quote.set(None);
            (
                format!("[§{sec}] {trimmed}"),
                format!(
                    "基于以下原文段落 [§{sec}]：\n“{quote}”\n\n用户问题：{trimmed}\n（引用该段落时请保留 [§{sec}] 标记。）"
                ),
            )
        } else {
            (trimmed.to_string(), trimmed.to_string())
        };
        self.send_chat_message_with_wire(display_text, wire_base, open_reader_panel)
    }

    pub fn send_chat_message_with_wire(
        &self,
        display_prompt: String,
        wire_base: String,
        open_reader_panel: bool,
    ) -> bool {
        let trimmed = display_prompt.trim();
        if trimmed.is_empty() {
            return false;
        }
        if self.chat_is_streaming.get_untracked() {
            if open_reader_panel {
                self.reader_ai_open.set(true);
                self.reader_popover.set(ReaderPopover::None);
            }
            self.show_toast(
                if self.is_english() {
                    "Stop the current response first"
                } else {
                    "上一条回答仍在生成，可先点击停止"
                },
                false,
            );
            return false;
        }

        // Resolve active backend: local llama.cpp if running, else remote OpenAI-compatible API.
        let (endpoint, model, api_key) = if let Some(local) = self.local_ai_session.get_untracked() {
            (local.endpoint(), LOCAL_MODEL_ALIAS.to_string(), String::new())
        } else {
            let cfg = self.ai_settings.get_untracked();
            if cfg.model.trim().is_empty() {
                if open_reader_panel {
                    self.reader_ai_open.set(true);
                    self.reader_popover.set(ReaderPopover::None);
                }
                self.show_toast(self.t("ai_not_configured"), true);
                return false;
            }
            let normalized = match normalize_chat_endpoint(&cfg.endpoint) {
                Ok(url) => url,
                Err(e) => {
                    if open_reader_panel {
                        self.reader_ai_open.set(true);
                        self.reader_popover.set(ReaderPopover::None);
                    }
                    self.show_toast(e, true);
                    return false;
                }
            };
            (normalized, cfg.model.trim().to_string(), cfg.api_key)
        };

        // Wrap with one-shot pending custom skill if attached.
        let final_prompt = if let Some(skill) = self.pending_skill.get_untracked() {
            self.pending_skill.set(None);
            format!(
                "请严格遵循以下技能模板回答：\n{}\n\n---\n用户问题：\n{}",
                skill.content.trim(),
                wire_base.trim()
            )
        } else {
            wire_base.trim().to_string()
        };

        if open_reader_panel {
            self.reader_ai_open.set(true);
            self.reader_popover.set(ReaderPopover::None);
        }

        self.chat_messages.update(|msgs| {
            msgs.push(ChatMsg {
                is_user: true,
                text: trimmed.to_string(),
            });
        });
        self.chat_streaming.set(String::new());
        self.chat_is_streaming.set(true);
        self.chat_thinking.set(false);
        self.chat_status.set(self.t("generating").into());

        // Build full message list (replace last user prompt with skill-wrapped text for the wire).
        let mut wire_messages: Vec<AiMessage> = self
            .chat_messages
            .get_untracked()
            .into_iter()
            .map(|m| {
                if m.is_user {
                    AiMessage::user(m.text)
                } else {
                    AiMessage::assistant(m.text)
                }
            })
            .collect();
        if let Some(last) = wire_messages.last_mut() {
            last.content = final_prompt;
        }

        let req = AiRequest {
            endpoint,
            model,
            api_key,
            system_prompt: Some(self.active_system_prompt()),
            messages: wire_messages,
        };

        let (handle, mut rx) = start_stream(req);
        if let Ok(mut guard) = self.handles.get_untracked().lock() {
            guard.ai_stream = Some(handle);
        }

        let state = *self;
        self.spawn_task(async move {
            while let Some(ev) = rx.recv().await {
                match ev {
                    AiStreamEvent::ReasoningStarted => {
                        state.chat_thinking.set(true);
                        state.chat_status.set(state.t("model_thinking").into());
                    }
                    AiStreamEvent::Delta(chunk) => {
                        state.chat_thinking.set(false);
                        state.chat_streaming.update(|buf| buf.push_str(&chunk));
                    }
                    AiStreamEvent::Done => {
                        let answer = state.chat_streaming.get_untracked();
                        if !answer.is_empty() {
                            state.chat_messages.update(|msgs| {
                                msgs.push(ChatMsg {
                                    is_user: false,
                                    text: answer,
                                });
                            });
                        }
                        state.chat_streaming.set(String::new());
                        state.chat_is_streaming.set(false);
                        state.chat_thinking.set(false);
                        state.chat_status.set(state.t("answer_saved").into());
                        if let Ok(mut guard) = state.handles.get_untracked().lock() {
                            guard.ai_stream = None;
                        }
                        state.persist_chat_thread();
                        break;
                    }
                    AiStreamEvent::Error(err) => {
                        let partial = state.chat_streaming.get_untracked();
                        if !partial.trim().is_empty() {
                            state.chat_messages.update(|msgs| {
                                msgs.push(ChatMsg {
                                    is_user: false,
                                    text: partial,
                                });
                            });
                        }
                        state.chat_streaming.set(String::new());
                        state.chat_is_streaming.set(false);
                        state.chat_thinking.set(false);
                        state.chat_status.set(err.clone());
                        state.show_toast(err, true);
                        if let Ok(mut guard) = state.handles.get_untracked().lock() {
                            guard.ai_stream = None;
                        }
                        break;
                    }
                }
            }
        });
        true
    }

    fn persist_chat_thread(&self) {
        let msgs: Vec<ThreadMessage> = self
            .chat_messages
            .get_untracked()
            .into_iter()
            .map(|m| ThreadMessage {
                role: if m.is_user {
                    ThreadRole::User
                } else {
                    ThreadRole::Assistant
                },
                content: m.text,
            })
            .collect();
        if msgs.is_empty() {
            return;
        }
        let thread_id = self.chat_thread_id.get_untracked();
        let title: String = msgs[0].content.chars().take(40).collect();
        let state = *self;
        self.spawn_task(async move {
            if let Ok(saved) =
                run_db(move |db| db.save_thread(thread_id.as_deref(), None, &title, "{}", &msgs))
                    .await
            {
                state.chat_thread_id.set(Some(saved.id));
            }
        });
    }

    pub fn save_ai_settings(&self, settings: AiSettings) {
        let state = *self;
        let to_save = settings.clone();
        self.ai_settings.set(settings);
        self.spawn_task(async move {
            match run_db(move |db| db.save_ai_settings(&to_save)).await {
                Ok(()) => state.show_toast(
                    if state.is_english() {
                        "AI settings saved ✓"
                    } else {
                        "AI 设置已保存 ✓"
                    },
                    false,
                ),
                Err(e) => state.show_toast(e, true),
            }
        });
    }

    pub fn save_local_ai_settings(&self, settings: LocalAiSettings) {
        let state = *self;
        let to_save = settings.clone();
        self.local_ai_settings.set(settings);
        self.spawn_task(async move {
            match run_db(move |db| db.save_local_ai_settings(&to_save)).await {
                Ok(()) => state.show_toast(
                    if state.is_english() {
                        "Local AI settings saved ✓"
                    } else {
                        "本地 AI 设置已保存 ✓"
                    },
                    false,
                ),
                Err(e) => state.show_toast(e, true),
            }
        });
    }

    pub fn start_local_ai(&self, settings: LocalAiSettings) {
        if self.local_ai_busy.get_untracked() {
            return;
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
        {
            let _ = settings;
            let msg = if self.is_english() {
                "Local llama.cpp AI is desktop-only; please configure Remote AI.".to_string()
            } else {
                "本地 llama.cpp 仅支持桌面端，请在上方配置远程 AI 接口。".to_string()
            };
            self.local_ai_status.set(msg.clone());
            self.show_toast(msg, true);
        }

        #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
        {
            if let Err(err) = settings.validate() {
                self.local_ai_status.set(err.clone());
                self.show_toast(err, true);
                return;
            }
            let state = *self;
            self.local_ai_settings.set(settings.clone());
            self.local_ai_busy.set(true);
            self.local_ai_status.set(if self.is_english() {
                "Starting local llama-server…".into()
            } else {
                "正在启动本地 llama-server 并加载模型…".into()
            });
            self.spawn_task(async move {
                let to_save = settings.clone();
                let _ = run_db(move |db| db.save_local_ai_settings(&to_save)).await;
                let res = run_off_thread(move || {
                    let mut mgr = LOCAL_AI_MANAGER
                        .lock()
                        .map_err(|_| "Local AI manager lock poisoned".to_string())?;
                    mgr.start(&settings)
                })
                .await
                .and_then(|inner| inner);

                state.local_ai_busy.set(false);
                match res {
                    Ok(session) => {
                        let msg = format!(
                            "本地模型已就绪 · 127.0.0.1:{} (PID {})",
                            session.port, session.pid
                        );
                        state.local_ai_session.set(Some(session));
                        state.local_ai_status.set(msg.clone());
                        state.show_toast(msg, false);
                    }
                    Err(err) => {
                        state.local_ai_status.set(err.clone());
                        state.show_toast(err, true);
                    }
                }
            });
        }
    }

    pub fn stop_local_ai(&self) {
        let state = *self;
        self.spawn_task(async move {
            #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
            let _ = run_off_thread(|| {
                if let Ok(mut mgr) = LOCAL_AI_MANAGER.lock() {
                    let _ = mgr.stop();
                }
            })
            .await;
            state.local_ai_session.set(None);
            state.local_ai_status.set(state.t("local_not_running").into());
            state.show_toast(
                if state.is_english() {
                    "Local AI server stopped"
                } else {
                    "本地 AI 服务已停止"
                },
                false,
            );
        });
    }
}

/// Build structured blocks for `chapter_idx`, incorporating PDF Typst math/figures if available.
pub fn build_blocks_for_chapter(
    book: &OpenBookState,
    chapter_idx: usize,
    gloss_enabled: bool,
) -> Vec<ReaderBlock> {
    let Some(ch) = book.chapters.get(chapter_idx) else {
        return Vec::new();
    };
    let highlights = book
        .highlights
        .get(&chapter_idx)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let anchored_notes = book
        .anchored_notes
        .get(&chapter_idx)
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let mut math_assets = MathAssets::default();
    let html_to_parse = if let Some(session) = &book.pdf_session {
        let raw_blocks = readwise_core::books::epub_meta::split_blocks(&ch.html);
        let plain_texts: Vec<String> = raw_blocks
            .iter()
            .map(|b| readwise_core::vocab::annotate::rendered_text(b))
            .collect();
        let page = session.page(chapter_idx, &raw_blocks, &plain_texts);
        let math_store = std::cell::RefCell::new(MathAssets::default());
        let mut projected_html = String::with_capacity(ch.html.len() + 256);
        for (blk_idx, blk_html) in raw_blocks.iter().enumerate() {
            let counter = std::cell::Cell::new(0usize);
            let projected = page.project_with(
                blk_idx,
                blk_html,
                |protected| protected.to_owned(),
                |proj, source_text, _web| {
                    let c = counter.get() + 1;
                    counter.set(c);
                    let key = format!("m_{chapter_idx}_{blk_idx}_{c}");
                    match proj {
                        readwise_math::Projection::Formula(f) => {
                            math_store.borrow_mut().formulas.insert(
                                key.clone(),
                                (
                                    f.svg.clone(),
                                    f.width_em as f32,
                                    f.height_em as f32,
                                    f.display,
                                    source_text.to_owned(),
                                ),
                            );
                            format!("<reader_math m=\"{key}\"></reader_math>")
                        }
                        readwise_math::Projection::Figure(fig) => {
                            math_store
                                .borrow_mut()
                                .figures
                                .insert(key.clone(), (fig.png.clone(), fig.width as u32, fig.height as u32));
                            format!("<reader_math m=\"{key}\"></reader_math>")
                        }
                        readwise_math::Projection::Hidden { .. } => {
                            format!("<reader_math_hidden m=\"{key}\"></reader_math_hidden>")
                        }
                    }
                },
            );
            projected_html.push_str(&projected);
        }
        math_assets = math_store.into_inner();
        projected_html
    } else {
        ch.html.clone()
    };

    parse_chapter_blocks_with_notes(
        &html_to_parse,
        &book.glosses,
        &book.known_words,
        gloss_enabled,
        highlights,
        anchored_notes,
        &math_assets,
    )
}
