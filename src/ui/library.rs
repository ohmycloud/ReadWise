//! Library / Bookshelf, Reading Home, Profile Hub, Import & Wi-Fi LAN Transfer, and Book Modals.

use nsh_core::element::input;
use nsh_core::prelude::*;
use readwise_core::books::models::BookShelfItem;
use readwise_core::settings::LibraryViewMode;

use crate::i18n::format_duration;
use crate::icons::{self, icon};
use crate::palette::is_m3_mobile;
use crate::state::{AppPage, AppState, ShelfFilter};
use crate::ui::components::{
    book_cover, card_box, copy_to_clipboard, danger_btn, ghost_btn, icon_btn, m3_bottom_sheet,
    m3_filter_chip, m3_search_bar, modal_shell, pill_chip, primary_btn, secondary_btn, text_field,
};

fn collect_all_tags(items: &[BookShelfItem]) -> Vec<String> {
    let mut tags = Vec::new();
    for b in items {
        for tag in &b.tags {
            if !tags.iter().any(|t: &String| t.eq_ignore_ascii_case(tag)) {
                tags.push(tag.clone());
            }
        }
    }
    tags.sort_by_key(|t| t.to_lowercase());
    tags
}

fn filter_books(
    items: &[BookShelfItem],
    filter: &ShelfFilter,
    query: &str,
) -> Vec<BookShelfItem> {
    let q = query.trim().to_lowercase();
    items
        .iter()
        .filter(|b| match filter {
            ShelfFilter::All => true,
            ShelfFilter::WantToRead => b.want_to_read,
            ShelfFilter::Reading => b.status == "reading",
            ShelfFilter::Completed => b.status == "completed",
            ShelfFilter::Tag(tag) => b.tags.iter().any(|t| t.eq_ignore_ascii_case(tag)),
        })
        .filter(|b| {
            q.is_empty()
                || b.title.to_lowercase().contains(&q)
                || b.author.to_lowercase().contains(&q)
                || b.tags.iter().any(|t| t.to_lowercase().contains(&q))
        })
        .cloned()
        .collect()
}

fn progress_pct(book: &BookShelfItem) -> i64 {
    if book.status == "completed" {
        return 100;
    }
    if book.progress_total > 0 {
        ((book.progress_current * 100) / book.progress_total).clamp(0, 100)
    } else {
        0
    }
}

fn status_badge_text(state: AppState, book: &BookShelfItem) -> String {
    let pct = progress_pct(book);
    match book.status.as_str() {
        "completed" => format!("{} · 100%", state.t("completed_books")),
        "reading" => format!("{} · {pct}%", state.t("reading_books")),
        _ => state.t("unread").to_string(),
    }
}

/// Primary Library / Bookshelf page.
/// Desktop (`>= 760pt`): Classic editorial top bar + grid/list bookshelf.
/// Android / Mobile: Option A Warm Editorial Material Design 3 (Search Bar, Filter Chips,
/// Tonal Cards with linear progress, Extended `+ 导入` FAB, and M3 Action Bottom Sheet).
pub fn library_page(state: AppState) -> AnyElement {
    let m3 = computed(is_m3_mobile);
    let filtered = move || {
        let items = state.shelf.get();
        let f = state.shelf_filter.get();
        let q = state.shelf_search.get();
        filter_books(&items, &f, &q)
    };

    view()
        .relative()
        .flex_1()
        .h_full()
        .bg(move || state.palette().surface_bg(m3.get()))
        .child(dynamic(move || {
            if m3.get() {
                m3_library_header(state).into_element()
            } else {
                desktop_library_header(state).into_element()
            }
        }))
        .child(
            // Main scrollable bookshelf body
            scroll()
                .flex_1()
                .child(
                    view()
                        .w_full()
                        .min_w(px(0.0))
                        .px(move || px(if m3.get() { 16.0 } else { 28.0 }))
                        .pt(move || px(if m3.get() { 8.0 } else { 28.0 }))
                        .pb(move || px(if m3.get() { 92.0 } else { 28.0 }))
                        .child(dynamic(move || {
                            let books = filtered();
                            let total = state.shelf.get().len();
                            if books.is_empty() {
                                return empty_library_view(state, total == 0).into_element();
                            }
                            let mode = state.settings.get().library_view_mode;
                            if m3.get() {
                                match mode {
                                    LibraryViewMode::Grid => {
                                        m3_grid_books_view(state, books).into_element()
                                    }
                                    LibraryViewMode::List => {
                                        m3_list_books_view(state, books).into_element()
                                    }
                                }
                            } else {
                                match mode {
                                    LibraryViewMode::Grid => {
                                        grid_books_view(state, books).into_element()
                                    }
                                    LibraryViewMode::List => {
                                        list_books_view(state, books).into_element()
                                    }
                                }
                            }
                        })),
                ),
        )
        // M3 Extended FAB (`+ 导入`) floating cleanly above the Navigation Bar on Android/mobile
        .child(when(
            move || m3.get(),
            move || {
                view()
                    .test_id("m3-library-fab")
                    .absolute()
                    .bottom(px(16.0))
                    .right(px(16.0))
                    .h(px(52.0))
                    .px(px(18.0))
                    .rounded(px(16.0))
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .bg(move || state.palette().m3.primary_container)
                    .shadow_md()
                    .hover(|s| s.opacity(0.92))
                    .active(|s| s.opacity(0.8))
                    .cursor(Cursor::Pointer)
                    .on_press(move || state.import_modal_open.set(true))
                    .child(icon(icons::PLUS, 18.0, move || {
                        AdaptiveColor::from(state.palette().m3.on_primary_container)
                    }))
                    .child(
                        text(move || state.t("import_short"))
                            .text_size(px(14.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(move || state.palette().m3.on_primary_container),
                    )
            },
        ))
        // M3 Book Action Bottom Sheet (replaces desktop anchored popover on Android/mobile)
        .child(dynamic(move || {
            if !m3.get() {
                return None;
            }
            let menu_id = state.book_menu_id.get()?;
            let book = state
                .shelf
                .get()
                .into_iter()
                .find(|b| b.id == menu_id)?;
            Some(m3_book_action_sheet(state, book))
        }))
        // Modals / Sheets
        .child(when(
            move || state.import_modal_open.get(),
            move || import_modal(state),
        ))
        .child(when(
            move || state.rename_modal.get().is_some(),
            move || rename_book_modal(state),
        ))
        .child(when(
            move || state.tags_modal.get().is_some(),
            move || edit_tags_modal(state),
        ))
        .child(when(
            move || state.delete_modal.get().is_some(),
            move || delete_book_modal(state),
        ))
        .into_element()
}

/// Option A Warm Editorial M3 header: Docked pill Search Bar with inline view-mode button
/// + horizontal M3 Filter Chips (`✓ 全部`, `欲读`, `在读`, `已读完`, `#tags`).
fn m3_library_header(state: AppState) -> View {
    let view_toggle = view()
        .flex_row()
        .items_center()
        .gap(px(2.0))
        .child(when(
            move || !state.shelf_search.get().is_empty(),
            move || {
                view()
                    .w(px(34.0))
                    .h(px(34.0))
                    .rounded(px(999.0))
                    .items_center()
                    .justify_center()
                    .cursor(Cursor::Pointer)
                    .on_press(move || state.shelf_search.set(String::new()))
                    .child(icon(icons::CLOSE, 15.0, move || {
                        AdaptiveColor::from(state.palette().m3.on_surface_variant)
                    }))
            },
        ))
        .child(
            view()
                .test_id("m3-library-view-toggle")
                .w(px(38.0))
                .h(px(38.0))
                .rounded(px(999.0))
                .items_center()
                .justify_center()
                .hover(|s| s.opacity(0.84))
                .active(|s| s.opacity(0.7))
                .cursor(Cursor::Pointer)
                .on_press(move || {
                    state.update_settings(|s| {
                        s.library_view_mode = match s.library_view_mode {
                            LibraryViewMode::List => LibraryViewMode::Grid,
                            LibraryViewMode::Grid => LibraryViewMode::List,
                        };
                    });
                })
                .child(dynamic(move || {
                    let is_grid = state.settings.get().library_view_mode == LibraryViewMode::Grid;
                    icon(
                        if is_grid { icons::LIST } else { icons::GRID },
                        18.0,
                        move || AdaptiveColor::from(state.palette().m3.on_surface_variant),
                    )
                })),
        )
        .into_element();

    view()
        .px(px(16.0))
        .pt(px(12.0))
        .pb(px(10.0))
        .gap(px(12.0))
        .child(m3_search_bar(
            state,
            move || state.shelf_search.get(),
            move || state.t("library_search_placeholder").to_string(),
            move |v: &str| state.shelf_search.set(v.to_string()),
            Some(view_toggle),
        ))
        .child(
            scroll()
                .horizontal()
                .scrollbar(false)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(m3_filter_chip(
                            state,
                            move || state.t("all_tags"),
                            move || state.shelf_filter.get() == ShelfFilter::All,
                            move || state.shelf_filter.set(ShelfFilter::All),
                        ))
                        .child(m3_filter_chip(
                            state,
                            move || state.t("want_to_read_short"),
                            move || state.shelf_filter.get() == ShelfFilter::WantToRead,
                            move || state.shelf_filter.set(ShelfFilter::WantToRead),
                        ))
                        .child(m3_filter_chip(
                            state,
                            move || state.t("reading_books"),
                            move || state.shelf_filter.get() == ShelfFilter::Reading,
                            move || state.shelf_filter.set(ShelfFilter::Reading),
                        ))
                        .child(m3_filter_chip(
                            state,
                            move || state.t("completed_short"),
                            move || state.shelf_filter.get() == ShelfFilter::Completed,
                            move || state.shelf_filter.set(ShelfFilter::Completed),
                        ))
                        .child(dynamic(move || {
                            let tags = collect_all_tags(&state.shelf.get());
                            tags.into_iter()
                                .map(|tag| {
                                    let tag_cmp = tag.clone();
                                    let tag_set = tag.clone();
                                    m3_filter_chip(
                                        state,
                                        format!("#{tag}"),
                                        move || {
                                            state.shelf_filter.get()
                                                == ShelfFilter::Tag(tag_cmp.clone())
                                        },
                                        move || {
                                            state
                                                .shelf_filter
                                                .set(ShelfFilter::Tag(tag_set.clone()))
                                        },
                                    )
                                })
                                .collect::<Vec<_>>()
                        })),
                ),
        )
}

fn desktop_library_header(state: AppState) -> View {
    let filtered = move || {
        let items = state.shelf.get();
        let f = state.shelf_filter.get();
        let q = state.shelf_search.get();
        filter_books(&items, &f, &q)
    };

    view()
        .px(px(28.0))
        .pt(px(22.0))
        .pb(px(14.0))
        .gap(px(14.0))
        .border_b_1()
        .border_color(move || state.palette().border_subtle)
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    view()
                        .flex_row()
                        .items_baseline()
                        .gap(px(10.0))
                        .child(
                            text(move || state.t("library"))
                                .text_size(px(24.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(move || state.palette().text),
                        )
                        .child(
                            text(move || {
                                let shown = filtered().len();
                                let total = state.shelf.get().len();
                                if state.is_english() {
                                    if shown == total {
                                        format!("{total} books")
                                    } else {
                                        format!("{shown} / {total}")
                                    }
                                } else if shown == total {
                                    format!("共 {total} 本")
                                } else {
                                    format!("{shown} / {total} 本")
                                }
                            })
                            .text_size(px(13.0))
                            .text_color(move || state.palette().text_muted),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            // Search field
                            view()
                                .w(px(220.0))
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .px(px(10.0))
                                .py(px(6.0))
                                .rounded(px(9.0))
                                .bg(move || state.palette().field)
                                .border_1()
                                .border_color(move || state.palette().border_subtle)
                                .child(icon(icons::SEARCH, 14.0, move || {
                                    AdaptiveColor::from(state.palette().text_subtle)
                                }))
                                .child(
                                    input()
                                        .flex_1()
                                        .value(move || state.shelf_search.get())
                                        .placeholder(move || {
                                            state.t("library_search_placeholder").to_string()
                                        })
                                        .placeholder_color(move || state.palette().text_subtle)
                                        .text_size(px(13.0))
                                        .text_color(move || state.palette().text)
                                        .on_change(move |v: &str| {
                                            state.shelf_search.set(v.to_string())
                                        }),
                                ),
                        )
                        .child(
                            // View mode segmented toggle
                            view()
                                .flex_row()
                                .p(px(3.0))
                                .rounded(px(9.0))
                                .bg(move || state.palette().field)
                                .border_1()
                                .border_color(move || state.palette().border_subtle)
                                .child(icon_btn(
                                    state,
                                    icons::GRID,
                                    15.0,
                                    move || {
                                        state.settings.get().library_view_mode
                                            == LibraryViewMode::Grid
                                    },
                                    move || {
                                        state.update_settings(|s| {
                                            s.library_view_mode = LibraryViewMode::Grid;
                                        });
                                    },
                                ))
                                .child(icon_btn(
                                    state,
                                    icons::LIST,
                                    15.0,
                                    move || {
                                        state.settings.get().library_view_mode
                                            == LibraryViewMode::List
                                    },
                                    move || {
                                        state.update_settings(|s| {
                                            s.library_view_mode = LibraryViewMode::List;
                                        });
                                    },
                                )),
                        )
                        .child(primary_btn(
                            state,
                            move || state.t("import_books"),
                            move || state.import_modal_open.set(true),
                        )),
                ),
        )
        .child(
            // Filter chips row (All, Want to Read, Reading, Finished, + custom tags)
            scroll()
                .horizontal()
                .scrollbar(false)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(pill_chip(
                            state,
                            move || state.t("all_tags"),
                            move || state.shelf_filter.get() == ShelfFilter::All,
                            move || state.shelf_filter.set(ShelfFilter::All),
                        ))
                        .child(pill_chip(
                            state,
                            move || state.t("want_to_read"),
                            move || state.shelf_filter.get() == ShelfFilter::WantToRead,
                            move || state.shelf_filter.set(ShelfFilter::WantToRead),
                        ))
                        .child(pill_chip(
                            state,
                            move || state.t("reading_books"),
                            move || state.shelf_filter.get() == ShelfFilter::Reading,
                            move || state.shelf_filter.set(ShelfFilter::Reading),
                        ))
                        .child(pill_chip(
                            state,
                            move || state.t("completed_books"),
                            move || state.shelf_filter.get() == ShelfFilter::Completed,
                            move || state.shelf_filter.set(ShelfFilter::Completed),
                        ))
                        .child(dynamic(move || {
                            let tags = collect_all_tags(&state.shelf.get());
                            tags.into_iter()
                                .map(|tag| {
                                    let tag_cmp = tag.clone();
                                    let tag_set = tag.clone();
                                    pill_chip(
                                        state,
                                        format!("#{tag}"),
                                        move || {
                                            state.shelf_filter.get()
                                                == ShelfFilter::Tag(tag_cmp.clone())
                                        },
                                        move || {
                                            state
                                                .shelf_filter
                                                .set(ShelfFilter::Tag(tag_set.clone()))
                                        },
                                    )
                                })
                                .collect::<Vec<_>>()
                        })),
                ),
        )
}

fn empty_library_view(state: AppState, truly_empty: bool) -> View {
    let filter = state.shelf_filter.get_untracked();
    let (title_key, hint_key) = if truly_empty {
        ("library_empty", "library_empty_hint")
    } else if filter == ShelfFilter::WantToRead {
        ("want_to_read_empty", "want_to_read_empty_hint")
    } else {
        ("no_tag_matches", "no_tag_matches_hint")
    };
    view()
        .py(px(72.0))
        .items_center()
        .justify_center()
        .gap(px(14.0))
        .child(
            view()
                .w(px(64.0))
                .h(px(64.0))
                .rounded(px(18.0))
                .bg(move || state.palette().accent_soft)
                .items_center()
                .justify_center()
                .child(icon(icons::BOOK_OPEN, 30.0, move || {
                    AdaptiveColor::from(state.palette().accent)
                })),
        )
        .child(
            text(move || state.t(title_key))
                .text_size(px(18.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || state.palette().text),
        )
        .child(
            text(move || state.t(hint_key))
                .max_w(px(420.0))
                .text_center()
                .text_size(px(13.5))
                .text_color(move || state.palette().text_muted),
        )
        .when(truly_empty, |v| {
            v.child(
                view()
                    .flex_row()
                    .gap(px(10.0))
                    .mt(px(8.0))
                    .child(primary_btn(
                        state,
                        move || state.t("import_books"),
                        move || state.import_modal_open.set(true),
                    ))
                    .child(secondary_btn(
                        state,
                        move || state.t("reload_sample"),
                        move || state.open_sample_chapter(),
                    )),
            )
        })
}

fn grid_books_view(state: AppState, books: Vec<BookShelfItem>) -> View {
    view()
        .flex_row()
        .flex_wrap()
        .items_stretch()
        .gap(px(20.0))
        .children(books.into_iter().map(|book| grid_book_card(state, book)))
}

fn grid_book_card(state: AppState, book: BookShelfItem) -> View {
    let pct = progress_pct(&book);
    let badge = status_badge_text(state, &book);
    let open_item = book.clone();
    let menu_book = book.clone();

    card_box(state)
        .w(px(176.0))
        .p(px(12.0))
        .gap(px(10.0))
        .overflow_hidden()
        .hover(|s| s.opacity(0.95))
        .cursor(Cursor::Pointer)
        .on_press(move || state.open_book(open_item.clone()))
        .child(
            view()
                .relative()
                .items_center()
                .child(book_cover(
                    &book.title,
                    &book.author,
                    book.cover_abs_path.as_deref(),
                    150.0,
                    210.0,
                ))
                .when(book.want_to_read, |v| {
                    v.child(
                        view()
                            .absolute()
                            .top(px(8.0))
                            .left(px(8.0))
                            .px(px(7.0))
                            .py(px(3.0))
                            .rounded(px(999.0))
                            .bg(move || state.palette().accent)
                            .child(
                                text("★")
                                    .text_size(px(10.0))
                                    .text_color(move || state.palette().accent_fg),
                            ),
                    )
                }),
        )
        .child(
            // Progress bar
            view()
                .h(px(3.5))
                .w_full()
                .rounded(px(999.0))
                .bg(move || state.palette().field)
                .overflow_hidden()
                .child(
                    view()
                        .h_full()
                        .w(percentage(pct as f32 / 100.0))
                        .rounded(px(999.0))
                        .bg(move || state.palette().accent),
                ),
        )
        .child(
            view()
                .flex_1()
                .justify_between()
                .w_full()
                .min_w(px(0.0))
                .overflow_hidden()
                .gap(px(6.0))
                .child(
                    view()
                        .w_full()
                        .min_w(px(0.0))
                        .gap(px(3.0))
                        .child(
                            text(book.title.clone())
                                .w_full()
                                .min_w(px(0.0))
                                .text_size(px(13.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || state.palette().text)
                                .number_of_lines(2)
                                .text_overflow(nsh_core::EllipsizeMode::Tail),
                        )
                        .when(!book.author.trim().is_empty(), |v| {
                            v.child(
                                text(book.author.clone())
                                    .w_full()
                                    .min_w(px(0.0))
                                    .text_size(px(11.5))
                                    .text_color(move || state.palette().text_muted)
                                    .truncate(),
                            )
                        }),
                )
                .child(
                    view()
                        .test_id(&format!("grid-card-status-{}", book.id))
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(4.0))
                        .min_w(px(0.0))
                        .child(
                            text(badge)
                                .flex_1()
                                .min_w(px(0.0))
                                .text_size(px(11.0))
                                .text_color(move || state.palette().text_subtle)
                                .truncate(),
                        )
                        .child(book_more_menu_button(state, menu_book, 15.0)),
                ),
        )
}

fn list_books_view(state: AppState, books: Vec<BookShelfItem>) -> View {
    view()
        .w_full()
        .min_w(px(0.0))
        .gap(px(10.0))
        .children(books.into_iter().map(|book| list_book_row(state, book)))
}

/// Option A Warm Editorial M3 List Cards (borderless `#F4ECE4` cards, crisp cover,
/// M3 linear progress track + right-aligned percentage, and `⋮` sheet trigger).
fn m3_list_books_view(state: AppState, books: Vec<BookShelfItem>) -> View {
    view()
        .w_full()
        .min_w(px(0.0))
        .gap(px(12.0))
        .children(books.into_iter().map(|book| m3_list_book_card(state, book)))
}

fn m3_list_book_card(state: AppState, book: BookShelfItem) -> View {
    let pct = progress_pct(&book);
    let pct_label = format!("{pct}%");
    let open_item = book.clone();
    let menu_id = book.id.clone();

    view()
        .w_full()
        .flex_row()
        .items_center()
        .p(px(14.0))
        .gap(px(14.0))
        .rounded(px(18.0))
        .bg(move || state.palette().m3.surface_container)
        .overflow_hidden()
        .hover(|s| s.opacity(0.95))
        .active(|s| s.opacity(0.86))
        .cursor(Cursor::Pointer)
        .on_press(move || state.open_book(open_item.clone()))
        .child(book_cover(
            &book.title,
            &book.author,
            book.cover_abs_path.as_deref(),
            54.0,
            76.0,
        ))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .gap(px(4.0))
                .child(
                    view()
                        .flex_row()
                        .items_start()
                        .justify_between()
                        .gap(px(6.0))
                        .min_w(px(0.0))
                        .child(
                            text(book.title.clone())
                                .flex_1()
                                .min_w(px(0.0))
                                .text_size(px(15.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || state.palette().m3.on_surface)
                                .number_of_lines(2)
                                .text_overflow(nsh_core::EllipsizeMode::Tail),
                        )
                        .child(
                            view()
                                .test_id("book-more-menu-btn")
                                .flex_shrink(0.0)
                                .w(px(32.0))
                                .h(px(32.0))
                                .rounded(px(999.0))
                                .items_center()
                                .justify_center()
                                .hover(|s| s.opacity(0.8))
                                .active(|s| s.opacity(0.62))
                                .cursor(Cursor::Pointer)
                                .on_press(move || {
                                    state.book_menu_id.set(Some(menu_id.clone()));
                                })
                                .child(icon(icons::MORE_VERTICAL, 18.0, move || {
                                    AdaptiveColor::from(state.palette().m3.on_surface_variant)
                                })),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .min_w(px(0.0))
                        .child(
                            text(book.author.clone())
                                .flex_shrink(1.0)
                                .min_w(px(0.0))
                                .text_size(px(12.5))
                                .text_color(move || state.palette().m3.on_surface_variant)
                                .truncate(),
                        )
                        .when(book.want_to_read, |v| {
                            v.child(
                                view()
                                    .px(px(7.0))
                                    .py(px(1.5))
                                    .rounded(px(999.0))
                                    .bg(move || state.palette().m3.primary_container)
                                    .child(
                                        text("★")
                                            .text_size(px(10.0))
                                            .text_color(move || {
                                                state.palette().m3.on_primary_container
                                            }),
                                    ),
                            )
                        }),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .mt(px(6.0))
                        .child(
                            view()
                                .flex_1()
                                .h(px(5.0))
                                .rounded(px(999.0))
                                .bg(move || state.palette().m3.surface_container_highest)
                                .overflow_hidden()
                                .child(
                                    view()
                                        .h_full()
                                        .w(percentage(pct as f32 / 100.0))
                                        .rounded(px(999.0))
                                        .bg(move || state.palette().m3.primary),
                                ),
                        )
                        .child(
                            text(pct_label)
                                .w(px(34.0))
                                .text_right()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || state.palette().m3.on_surface_variant),
                        ),
                ),
        )
}

/// Option A Warm Editorial M3 2-column responsive Grid View for Android phones.
fn m3_grid_books_view(state: AppState, books: Vec<BookShelfItem>) -> View {
    let card_w = computed(move || {
        let avail = (window().width.0 - 32.0 - 12.0).max(260.0);
        (avail * 0.5).floor().clamp(146.0, 220.0)
    });
    view()
        .flex_row()
        .flex_wrap()
        .items_stretch()
        .gap(px(12.0))
        .children(books.into_iter().map(move |book| {
            let pct = progress_pct(&book);
            let pct_label = format!("{pct}%");
            let open_item = book.clone();
            let menu_id = book.id.clone();
            let cw = card_w.get_untracked();
            let cover_w = (cw - 24.0).max(112.0);
            let cover_h = (cover_w * 1.38).round();

            view()
                .w(move || px(card_w.get()))
                .p(px(12.0))
                .gap(px(8.0))
                .rounded(px(18.0))
                .bg(move || state.palette().m3.surface_container)
                .overflow_hidden()
                .hover(|s| s.opacity(0.95))
                .active(|s| s.opacity(0.86))
                .cursor(Cursor::Pointer)
                .on_press(move || state.open_book(open_item.clone()))
                .child(
                    view()
                        .relative()
                        .items_center()
                        .child(book_cover(
                            &book.title,
                            &book.author,
                            book.cover_abs_path.as_deref(),
                            cover_w,
                            cover_h,
                        ))
                        .when(book.want_to_read, |v| {
                            v.child(
                                view()
                                    .absolute()
                                    .top(px(8.0))
                                    .left(px(8.0))
                                    .px(px(7.0))
                                    .py(px(3.0))
                                    .rounded(px(999.0))
                                    .bg(move || state.palette().m3.primary_container)
                                    .child(
                                        text("★")
                                            .text_size(px(10.0))
                                            .text_color(move || {
                                                state.palette().m3.on_primary_container
                                            }),
                                    ),
                            )
                        }),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            view()
                                .flex_1()
                                .h(px(4.5))
                                .rounded(px(999.0))
                                .bg(move || state.palette().m3.surface_container_highest)
                                .overflow_hidden()
                                .child(
                                    view()
                                        .h_full()
                                        .w(percentage(pct as f32 / 100.0))
                                        .rounded(px(999.0))
                                        .bg(move || state.palette().m3.primary),
                                ),
                        )
                        .child(
                            text(pct_label)
                                .text_size(px(11.0))
                                .text_color(move || state.palette().m3.on_surface_variant),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_start()
                        .justify_between()
                        .gap(px(4.0))
                        .min_w(px(0.0))
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .gap(px(2.0))
                                .child(
                                    text(book.title.clone())
                                        .text_size(px(13.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(move || state.palette().m3.on_surface)
                                        .number_of_lines(2)
                                        .text_overflow(nsh_core::EllipsizeMode::Tail),
                                )
                                .child(
                                    text(book.author.clone())
                                        .text_size(px(11.5))
                                        .text_color(move || state.palette().m3.on_surface_variant)
                                        .truncate(),
                                ),
                        )
                        .child(
                            view()
                                .test_id("book-more-menu-btn")
                                .flex_shrink(0.0)
                                .w(px(28.0))
                                .h(px(28.0))
                                .rounded(px(999.0))
                                .items_center()
                                .justify_center()
                                .cursor(Cursor::Pointer)
                                .on_press(move || {
                                    state.book_menu_id.set(Some(menu_id.clone()));
                                })
                                .child(icon(icons::MORE_VERTICAL, 16.0, move || {
                                    AdaptiveColor::from(state.palette().m3.on_surface_variant)
                                })),
                        ),
                )
        }))
}

fn list_book_row(state: AppState, book: BookShelfItem) -> View {
    let pct = progress_pct(&book);
    let badge = status_badge_text(state, &book);
    let open_item = book.clone();
    let menu_book = book.clone();

    card_box(state)
        .w_full()
        .flex_row()
        .items_center()
        .p(px(12.0))
        .gap(px(14.0))
        .overflow_hidden()
        .hover(|s| s.opacity(0.95))
        .cursor(Cursor::Pointer)
        .on_press(move || state.open_book(open_item.clone()))
        .child(book_cover(
            &book.title,
            &book.author,
            book.cover_abs_path.as_deref(),
            52.0,
            72.0,
        ))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .gap(px(5.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .min_w(px(0.0))
                        .child(
                            text(book.title.clone())
                                .flex_shrink(1.0)
                                .min_w(px(0.0))
                                .text_size(px(15.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || state.palette().text)
                                .truncate(),
                        )
                        .when(book.want_to_read, |v| {
                            v.child(
                                view()
                                    .px(px(7.0))
                                    .py(px(2.0))
                                    .rounded(px(999.0))
                                    .bg(move || state.palette().amber_soft)
                                    .child(
                                        text(move || state.t("want_to_read"))
                                            .text_size(px(10.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(move || state.palette().amber),
                                    ),
                            )
                        }),
                )
                .child(
                    text(book.author.clone())
                        .min_w(px(0.0))
                        .text_size(px(12.5))
                        .text_color(move || state.palette().text_muted)
                        .truncate(),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .child(
                            view()
                                .w(px(120.0))
                                .h(px(4.0))
                                .rounded(px(999.0))
                                .bg(move || state.palette().field)
                                .overflow_hidden()
                                .child(
                                    view()
                                        .h_full()
                                        .w(percentage(pct as f32 / 100.0))
                                        .rounded(px(999.0))
                                        .bg(move || state.palette().accent),
                                ),
                        )
                        .child(
                            text(badge)
                                .text_size(px(11.5))
                                .text_color(move || state.palette().text_subtle),
                        )
                        .children(book.tags.iter().take(4).map(|tag| {
                            let label = format!("#{tag}");
                            view()
                                .px(px(7.0))
                                .py(px(2.0))
                                .rounded(px(6.0))
                                .bg(move || state.palette().field)
                                .child(
                                    text(label)
                                        .text_size(px(11.0))
                                        .text_color(move || state.palette().text_muted),
                                )
                        })),
                ),
        )
        .child(book_more_menu_button(state, menu_book, 16.0))
}

/// Import & Wi-Fi LAN Transfer Modal (M3 Modal Bottom Sheet on Android/mobile).
fn import_modal(state: AppState) -> Overlay {
    let m3 = is_m3_mobile();
    let content = scroll().child(
        view()
            .p(px(if m3 { 18.0 } else { 22.0 }))
            .gap(px(if m3 { 14.0 } else { 18.0 }))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        text(move || state.t("import_books"))
                            .text_size(px(18.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(move || state.palette().text),
                    )
                    .child(icon_btn(state, icons::CLOSE, 16.0, false, move || {
                        state.import_modal_open.set(false);
                    })),
            )
            // Option 1: Local files
            .child(
                view()
                    .p(px(16.0))
                    .rounded(px(if m3 { 18.0 } else { 12.0 }))
                    .bg(move || {
                        let p = state.palette();
                        if m3 { p.m3.surface_container_low } else { p.card }
                    })
                    .border_1()
                    .border_color(move || {
                        let p = state.palette();
                        if m3 {
                            transparent_black()
                        } else {
                            p.border_subtle
                        }
                    })
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        view()
                            .flex_1()
                            .flex_row()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                view()
                                    .w(px(40.0))
                                    .h(px(40.0))
                                    .rounded(px(if m3 { 999.0 } else { 10.0 }))
                                    .bg(move || {
                                        let p = state.palette();
                                        if m3 {
                                            p.m3.primary_container
                                        } else {
                                            p.accent_soft
                                        }
                                    })
                                    .items_center()
                                    .justify_center()
                                    .child(icon(icons::FOLDER, 18.0, move || {
                                        let p = state.palette();
                                        AdaptiveColor::from(if m3 { p.m3.primary } else { p.accent })
                                    })),
                            )
                            .child(
                                view()
                                    .flex_1()
                                    .gap(px(3.0))
                                    .child(
                                        text(move || state.t("import_local_files"))
                                            .text_size(px(14.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(move || state.palette().text),
                                    )
                                    .child(
                                        text(move || state.t("import_local_hint"))
                                            .text_size(px(12.0))
                                            .text_color(move || state.palette().text_muted),
                                    ),
                            ),
                    )
                    .child(primary_btn(
                        state,
                        move || state.t("browse"),
                        move || state.pick_local_books(),
                    )),
            )
            // Option 2: Recursive Folder Import (Torto-inspired batch directory library scan)
            .child(
                view()
                    .p(px(16.0))
                    .rounded(px(if m3 { 18.0 } else { 12.0 }))
                    .bg(move || {
                        let p = state.palette();
                        if m3 { p.m3.surface_container_low } else { p.card }
                    })
                    .border_1()
                    .border_color(move || {
                        let p = state.palette();
                        if m3 {
                            transparent_black()
                        } else {
                            p.border_subtle
                        }
                    })
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        view()
                            .flex_1()
                            .flex_row()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                view()
                                    .w(px(40.0))
                                    .h(px(40.0))
                                    .rounded(px(if m3 { 999.0 } else { 10.0 }))
                                    .bg(move || state.palette().info_soft)
                                    .items_center()
                                    .justify_center()
                                    .child(icon(icons::FOLDER_PLUS, 18.0, move || {
                                        AdaptiveColor::from(state.palette().info)
                                    })),
                            )
                            .child(
                                view()
                                    .flex_1()
                                    .gap(px(3.0))
                                    .child(
                                        text(move || state.t("import_folder"))
                                            .text_size(px(14.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(move || state.palette().text),
                                    )
                                    .child(
                                        text(move || state.t("import_folder_hint"))
                                            .text_size(px(12.0))
                                            .text_color(move || state.palette().text_muted),
                                    ),
                            ),
                    )
                    .child(secondary_btn(
                        state,
                        move || state.t("choose_folder"),
                        move || state.pick_book_folder(),
                    )),
            )
            // Option 3: Wi-Fi LAN Transfer
            .child(
                view()
                    .p(px(16.0))
                    .rounded(px(if m3 { 18.0 } else { 12.0 }))
                    .bg(move || {
                        let p = state.palette();
                        if m3 { p.m3.surface_container_low } else { p.card }
                    })
                    .border_1()
                    .border_color(move || {
                        let p = state.palette();
                        if m3 {
                            transparent_black()
                        } else {
                            p.border_subtle
                        }
                    })
                    .gap(px(12.0))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                view()
                                    .w(px(40.0))
                                    .h(px(40.0))
                                    .rounded(px(if m3 { 999.0 } else { 10.0 }))
                                    .bg(move || state.palette().jade_soft)
                                    .items_center()
                                    .justify_center()
                                    .child(icon(icons::WIFI, 18.0, move || {
                                        AdaptiveColor::from(state.palette().jade)
                                    })),
                            )
                            .child(
                                view()
                                    .flex_1()
                                    .gap(px(3.0))
                                    .child(
                                        text(move || state.t("lan_transfer"))
                                            .text_size(px(14.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(move || state.palette().text),
                                    )
                                    .child(
                                        text(move || state.t("lan_transfer_hint"))
                                            .text_size(px(12.0))
                                            .text_color(move || state.palette().text_muted),
                                    ),
                            ),
                    )
                    .child(dynamic(move || {
                        let lan = state.lan_state.get();
                        if lan.active {
                            let url_text = lan.urls.join("\n");
                            let copy_url = lan.urls.first().cloned().unwrap_or_default();
                            view()
                                .gap(px(10.0))
                                .child(
                                    view()
                                        .p(px(12.0))
                                        .rounded(px(12.0))
                                        .bg(move || state.palette().field)
                                        .border_1()
                                        .border_color(move || state.palette().border)
                                        .child(
                                            text(url_text)
                                                .text_size(px(13.0))
                                                .font_family(crate::palette::MONO_FONT_FAMILY)
                                                .text_color(move || state.palette().accent),
                                        ),
                                )
                                .child(
                                    text(lan.status)
                                        .text_size(px(12.5))
                                        .text_color(move || state.palette().jade),
                                )
                                .child(
                                    text(move || state.t("lan_running_bg"))
                                        .text_size(px(11.5))
                                        .text_color(move || state.palette().text_subtle),
                                )
                                .child(
                                    view()
                                        .flex_row()
                                        .gap(px(8.0))
                                        .child(secondary_btn(
                                            state,
                                            move || state.t("lan_copy_url"),
                                            move || {
                                                copy_to_clipboard(copy_url.clone());
                                                state.show_toast(state.t("copied"), false);
                                            },
                                        ))
                                        .child(danger_btn(
                                            state,
                                            move || state.t("lan_stop"),
                                            move || state.stop_lan_transfer(),
                                        )),
                                )
                                .into_element()
                        } else {
                            view()
                                .gap(px(8.0))
                                .when(!lan.status.is_empty(), |v| {
                                    v.child(
                                        text(lan.status)
                                            .text_size(px(12.0))
                                            .text_color(move || state.palette().text_muted),
                                    )
                                })
                                .child(
                                    view().flex_row().child(secondary_btn(
                                        state,
                                        move || state.t("lan_start"),
                                        move || state.start_lan_transfer(),
                                    )),
                                )
                                .into_element()
                        }
                    })),
            ),
    );

    if m3 {
        m3_bottom_sheet(state, 0.82, move || state.import_modal_open.set(false), content)
    } else {
        modal_shell(
            state,
            560.0,
            move || state.import_modal_open.set(false),
            content,
        )
    }
}

/// Material Design 3 Action Bottom Sheet for a book's `⋮` menu on Android/mobile.
fn m3_book_action_sheet(state: AppState, book: BookShelfItem) -> Overlay {
    let book_open = book.clone();
    let share_text = if book.author.trim().is_empty() {
        book.title.clone()
    } else {
        format!("{} — {}", book.title, book.author)
    };
    let id_wtr = book.id.clone();
    let wtr_next = !book.want_to_read;
    let is_wtr = book.want_to_read;
    let is_completed = book.status == "completed";
    let id_tags = book.id.clone();
    let current_tags = book.tags.join(", ");
    let id_finish = book.id.clone();
    let id_rename = book.id.clone();
    let cur_title = book.title.clone();
    let id_del = book.id.clone();
    let del_title = book.title.clone();

    let sheet_row = move |svg_icon: &'static str,
                          label_key: &'static str,
                          tone: MenuRowTone,
                          on_click: Box<dyn Fn()>| {
        view()
            .flex_row()
            .items_center()
            .gap(px(14.0))
            .h(px(48.0))
            .px(px(16.0))
            .rounded(px(14.0))
            .hover(|s| s.opacity(0.86))
            .active(|s| s.opacity(0.72))
            .cursor(Cursor::Pointer)
            .on_press(move || on_click())
            .child(icon(svg_icon, 19.0, move || {
                let p = state.palette();
                let c = match tone {
                    MenuRowTone::Primary => p.m3.primary,
                    MenuRowTone::Normal => p.m3.on_surface_variant,
                    MenuRowTone::Amber => p.amber,
                    MenuRowTone::Destructive => p.danger,
                };
                AdaptiveColor::from(c)
            }))
            .child(
                text(move || state.t(label_key))
                    .flex_1()
                    .text_size(px(15.0))
                    .font_weight(match tone {
                        MenuRowTone::Primary => FontWeight::SEMIBOLD,
                        _ => FontWeight::MEDIUM,
                    })
                    .text_color(move || {
                        let p = state.palette();
                        match tone {
                            MenuRowTone::Destructive => p.danger,
                            _ => p.m3.on_surface,
                        }
                    }),
            )
    };

    m3_bottom_sheet(
        state,
        0.78,
        move || state.book_menu_id.set(None),
        scroll().child(
            view()
                .px(px(14.0))
                .pb(px(18.0))
                .gap(px(4.0))
                // Book preview header
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .px(px(8.0))
                        .py(px(8.0))
                        .mb(px(4.0))
                        .child(book_cover(
                            &book.title,
                            &book.author,
                            book.cover_abs_path.as_deref(),
                            40.0,
                            56.0,
                        ))
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .gap(px(2.0))
                                .child(
                                    text(book.title.clone())
                                        .text_size(px(15.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(move || state.palette().m3.on_surface)
                                        .number_of_lines(2)
                                        .text_overflow(nsh_core::EllipsizeMode::Tail),
                                )
                                .child(
                                    text(book.author.clone())
                                        .text_size(px(12.5))
                                        .text_color(move || state.palette().m3.on_surface_variant)
                                        .truncate(),
                                ),
                        ),
                )
                .child(
                    view()
                        .h(px(1.0))
                        .mx(px(8.0))
                        .my(px(4.0))
                        .bg(move || state.palette().m3.outline_variant.opacity(0.6)),
                )
                .child(sheet_row(
                    icons::BOOK_OPEN,
                    "open",
                    MenuRowTone::Primary,
                    Box::new(move || {
                        state.book_menu_id.set(None);
                        state.open_book(book_open.clone());
                    }),
                ))
                .child(sheet_row(
                    icons::SHARE,
                    "share_book",
                    MenuRowTone::Normal,
                    Box::new(move || {
                        copy_to_clipboard(share_text.clone());
                        state.book_menu_id.set(None);
                        state.show_toast(state.t("copied"), false);
                    }),
                ))
                .child(sheet_row(
                    if is_wtr { icons::STAR_FILLED } else { icons::STAR },
                    if is_wtr {
                        "remove_want_to_read"
                    } else {
                        "add_want_to_read"
                    },
                    if is_wtr {
                        MenuRowTone::Amber
                    } else {
                        MenuRowTone::Normal
                    },
                    Box::new(move || {
                        state.book_menu_id.set(None);
                        state.toggle_want_to_read(id_wtr.clone(), wtr_next);
                    }),
                ))
                .child(sheet_row(
                    icons::TAG,
                    "edit_tags",
                    MenuRowTone::Normal,
                    Box::new(move || {
                        state.book_menu_id.set(None);
                        state.tags_modal.set(Some((id_tags.clone(), current_tags.clone())));
                    }),
                ))
                .child(sheet_row(
                    icons::CHECK_CIRCLE,
                    "mark_finished",
                    if is_completed {
                        MenuRowTone::Primary
                    } else {
                        MenuRowTone::Normal
                    },
                    Box::new(move || {
                        state.book_menu_id.set(None);
                        state.mark_book_finished(id_finish.clone());
                    }),
                ))
                .child(sheet_row(
                    icons::EDIT_PENCIL,
                    "rename_book",
                    MenuRowTone::Normal,
                    Box::new(move || {
                        state.book_menu_id.set(None);
                        state
                            .rename_modal
                            .set(Some((id_rename.clone(), cur_title.clone())));
                    }),
                ))
                .child(
                    view()
                        .h(px(1.0))
                        .mx(px(8.0))
                        .my(px(4.0))
                        .bg(move || state.palette().m3.outline_variant.opacity(0.6)),
                )
                .child(sheet_row(
                    icons::TRASH,
                    "delete",
                    MenuRowTone::Destructive,
                    Box::new(move || {
                        state.book_menu_id.set(None);
                        state
                            .delete_modal
                            .set(Some((id_del.clone(), del_title.clone())));
                    }),
                )),
        ),
    )
}

/// Anchored three-dot (`···`) trigger + floating editorial context popover menu.
/// Opens directly beside the `···` button (bottom-right aligned, auto-flipping upward near
/// the bottom edge) with crisp icons, semantic dividers, and subtle warm hover states.
fn book_more_menu_button(state: AppState, book: BookShelfItem, icon_size: f32) -> View {
    let trigger_ref = element_ref();
    let book_id_open = book.id.clone();
    let book_id_toggle = book.id.clone();
    let book_id_when = book.id.clone();
    let is_open = move || state.book_menu_id.get().as_deref() == Some(book_id_open.as_str());

    view()
        .flex_shrink(0.0)
        .child(
            icon_btn(state, icons::MORE, icon_size, is_open, move || {
                let cur = state.book_menu_id.get_untracked();
                if cur.as_deref() == Some(book_id_toggle.as_str()) {
                    state.book_menu_id.set(None);
                } else {
                    state.book_menu_id.set(Some(book_id_toggle.clone()));
                }
            })
            .element_ref(&trigger_ref)
            .test_id("book-more-menu-btn"),
        )
        .child(when(
            move || state.book_menu_id.get().as_deref() == Some(book_id_when.as_str()),
            move || book_action_popover(state, &trigger_ref, book.clone()),
        ))
}

#[derive(Clone, Copy)]
enum MenuRowTone {
    Primary,
    Normal,
    Amber,
    Destructive,
}

/// Refined macOS-style floating context popover anchored directly to a book's `···` button.
fn book_action_popover(state: AppState, anchor: &ElementRef, book: BookShelfItem) -> Overlay {
    let book_open = book.clone();
    let share_text = if book.author.trim().is_empty() {
        book.title.clone()
    } else {
        format!("{} — {}", book.title, book.author)
    };
    let id_wtr = book.id.clone();
    let wtr_next = !book.want_to_read;
    let is_wtr = book.want_to_read;
    let is_completed = book.status == "completed";
    let id_tags = book.id.clone();
    let current_tags = book.tags.join(", ");
    let id_finish = book.id.clone();
    let id_rename = book.id.clone();
    let cur_title = book.title.clone();
    let id_del = book.id.clone();
    let del_title = book.title.clone();

    let pal = state.palette();
    let hover_bg = pal.field;
    let danger_hover_bg = pal.danger.opacity(0.11);

    let menu_item = move |svg_icon: &'static str,
                          label_key: &'static str,
                          tone: MenuRowTone,
                          on_click: Box<dyn Fn()>| {
        let row_hover = match tone {
            MenuRowTone::Destructive => danger_hover_bg,
            _ => hover_bg,
        };
        view()
            .flex_row()
            .items_center()
            .gap(px(9.0))
            .px(px(9.0))
            .py(px(7.0))
            .rounded(px(7.5))
            .hover(move |s| s.bg(row_hover))
            .active(|s| s.opacity(0.75))
            .cursor(Cursor::Pointer)
            .on_press(move || on_click())
            .child(icon(svg_icon, 14.5, move || {
                let p = state.palette();
                let c = match tone {
                    MenuRowTone::Primary => p.accent,
                    MenuRowTone::Normal => p.text_muted,
                    MenuRowTone::Amber => p.amber,
                    MenuRowTone::Destructive => p.danger,
                };
                AdaptiveColor::from(c)
            }))
            .child(
                text(move || state.t(label_key))
                    .flex_1()
                    .min_w(px(0.0))
                    .text_size(px(13.0))
                    .font_weight(match tone {
                        MenuRowTone::Primary => FontWeight::SEMIBOLD,
                        _ => FontWeight::MEDIUM,
                    })
                    .text_color(move || {
                        let p = state.palette();
                        match tone {
                            MenuRowTone::Destructive => p.danger,
                            _ => p.text,
                        }
                    })
                    .truncate(),
            )
    };

    let menu_divider = move || {
        view()
            .h(px(1.0))
            .mx(px(8.0))
            .my(px(4.0))
            .bg(move || state.palette().border_subtle)
    };

    overlay()
        .anchor(anchor)
        .placement(Placement::Bottom)
        .align(Align::End)
        .offset(px(6.0))
        .margin(px(12.0))
        .on_press_outside(move |_: &Point<Points>| state.book_menu_id.set(None))
        .on_cancel(move || state.book_menu_id.set(None))
        .child(
            view()
                .w(px(216.0))
                .p(px(5.0))
                .gap(px(1.5))
                .rounded(px(12.0))
                .bg(move || state.palette().popover)
                .border_1()
                .border_color(move || state.palette().border)
                .shadow_lg()
                .overflow_hidden()
                // Subtle single-line book title caption for clear context without modal bloat
                .child(
                    view()
                        .px(px(9.0))
                        .pt(px(5.0))
                        .pb(px(6.0))
                        .mb(px(2.0))
                        .border_b_1()
                        .border_color(move || state.palette().border_subtle)
                        .child(
                            text(book.title.clone())
                                .w_full()
                                .min_w(px(0.0))
                                .text_size(px(11.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || state.palette().text_subtle)
                                .truncate(),
                        ),
                )
                // Group 1: Read & Share
                .child(menu_item(
                    icons::BOOK_OPEN,
                    "open",
                    MenuRowTone::Primary,
                    Box::new(move || {
                        state.book_menu_id.set(None);
                        state.open_book(book_open.clone());
                    }),
                ))
                .child(menu_item(
                    icons::SHARE,
                    "share_book",
                    MenuRowTone::Normal,
                    Box::new(move || {
                        copy_to_clipboard(share_text.clone());
                        state.book_menu_id.set(None);
                        state.show_toast(state.t("copied"), false);
                    }),
                ))
                .child(menu_divider())
                // Group 2: Shelf organization
                .child(menu_item(
                    if is_wtr { icons::STAR_FILLED } else { icons::STAR },
                    if is_wtr {
                        "remove_want_to_read"
                    } else {
                        "add_want_to_read"
                    },
                    if is_wtr {
                        MenuRowTone::Amber
                    } else {
                        MenuRowTone::Normal
                    },
                    Box::new(move || {
                        state.book_menu_id.set(None);
                        state.toggle_want_to_read(id_wtr.clone(), wtr_next);
                    }),
                ))
                .child(menu_item(
                    icons::TAG,
                    "edit_tags",
                    MenuRowTone::Normal,
                    Box::new(move || {
                        state.book_menu_id.set(None);
                        state.tags_modal.set(Some((id_tags.clone(), current_tags.clone())));
                    }),
                ))
                .child(menu_item(
                    icons::CHECK_CIRCLE,
                    "mark_finished",
                    if is_completed {
                        MenuRowTone::Primary
                    } else {
                        MenuRowTone::Normal
                    },
                    Box::new(move || {
                        state.book_menu_id.set(None);
                        state.mark_book_finished(id_finish.clone());
                    }),
                ))
                .child(menu_item(
                    icons::EDIT_PENCIL,
                    "rename_book",
                    MenuRowTone::Normal,
                    Box::new(move || {
                        state.book_menu_id.set(None);
                        state
                            .rename_modal
                            .set(Some((id_rename.clone(), cur_title.clone())));
                    }),
                ))
                .child(menu_divider())
                // Group 3: Destructive action
                .child(menu_item(
                    icons::TRASH,
                    "delete",
                    MenuRowTone::Destructive,
                    Box::new(move || {
                        state.book_menu_id.set(None);
                        state
                            .delete_modal
                            .set(Some((id_del.clone(), del_title.clone())));
                    }),
                )),
        )
}

fn rename_book_modal(state: AppState) -> Overlay {
    let Some((book_id, initial)) = state.rename_modal.get_untracked() else {
        return overlay();
    };
    let draft = signal(initial);
    let submit_id = book_id.clone();
    let save_id = book_id;

    modal_shell(
        state,
        420.0,
        move || state.rename_modal.set(None),
        view()
            .p(px(22.0))
            .gap(px(14.0))
            .child(
                text(move || state.t("rename_book"))
                    .text_size(px(17.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(move || state.palette().text),
            )
            .child(
                text_field(
                    state,
                    move || draft.get(),
                    move || state.t("rename_book_placeholder").to_string(),
                    move |v| draft.set(v.to_string()),
                )
                .auto_focus(true)
                .on_submit(move |v: &str| state.rename_book(submit_id.clone(), v.to_string())),
            )
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.0))
                    .child(ghost_btn(state, move || state.t("cancel"), move || {
                        state.rename_modal.set(None);
                    }))
                    .child(primary_btn(state, move || state.t("save"), move || {
                        state.rename_book(save_id.clone(), draft.get_untracked());
                    })),
            ),
    )
}

fn edit_tags_modal(state: AppState) -> Overlay {
    let Some((book_id, initial)) = state.tags_modal.get_untracked() else {
        return overlay();
    };
    let draft = signal(initial);
    let submit_id = book_id.clone();
    let save_id = book_id;

    modal_shell(
        state,
        440.0,
        move || state.tags_modal.set(None),
        view()
            .p(px(22.0))
            .gap(px(12.0))
            .child(
                text(move || state.t("edit_tags"))
                    .text_size(px(17.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(move || state.palette().text),
            )
            .child(
                text(move || state.t("tag_editor_hint"))
                    .text_size(px(12.5))
                    .text_color(move || state.palette().text_muted),
            )
            .child(
                text_field(
                    state,
                    move || draft.get(),
                    move || state.t("tag_input_placeholder").to_string(),
                    move |v| draft.set(v.to_string()),
                )
                .auto_focus(true)
                .on_submit(move |v: &str| state.save_book_tags(submit_id.clone(), v.to_string())),
            )
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.0))
                    .child(ghost_btn(state, move || state.t("cancel"), move || {
                        state.tags_modal.set(None);
                    }))
                    .child(primary_btn(state, move || state.t("save"), move || {
                        state.save_book_tags(save_id.clone(), draft.get_untracked());
                    })),
            ),
    )
}

fn delete_book_modal(state: AppState) -> Overlay {
    let Some((book_id, title)) = state.delete_modal.get_untracked() else {
        return overlay();
    };
    modal_shell(
        state,
        420.0,
        move || state.delete_modal.set(None),
        view()
            .p(px(22.0))
            .gap(px(14.0))
            .child(
                text(move || state.t("delete_book_title"))
                    .text_size(px(17.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(move || state.palette().danger),
            )
            .child(
                text(format!("《{title}》"))
                    .text_size(px(15.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || state.palette().text)
                    .number_of_lines(3)
                    .text_overflow(nsh_core::EllipsizeMode::Tail),
            )
            .child(
                text(move || state.t("delete_book_warn"))
                    .text_size(px(13.0))
                    .text_color(move || state.palette().text_muted),
            )
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.0))
                    .child(ghost_btn(state, move || state.t("cancel"), move || {
                        state.delete_modal.set(None);
                    }))
                    .child(danger_btn(
                        state,
                        move || state.t("delete_book_confirm"),
                        move || state.delete_book(book_id.clone()),
                    )),
            ),
    )
}

/// Reading Home page (landing when no book is open yet or mobile "Reader" tab).
pub fn reading_home_page(state: AppState) -> AnyElement {
    let m3 = computed(is_m3_mobile);
    scroll()
        .flex_1()
        .bg(move || state.palette().surface_bg(m3.get()))
        .child(
            view()
                .max_w(px(640.0))
                .w_full()
                .mx(auto())
                .px(move || px(if m3.get() { 16.0 } else { 28.0 }))
                .py(move || px(if m3.get() { 20.0 } else { 44.0 }))
                .gap(px(18.0))
                .child(
                    view()
                        .gap(px(4.0))
                        .child(
                            text(move || state.t("reader"))
                                .text_size(px(26.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(move || state.palette().text),
                        )
                        .child(
                            text(move || state.t("reading_home_hint"))
                                .text_size(px(14.0))
                                .text_color(move || state.palette().text_muted),
                        ),
                )
                .child(dynamic(move || {
                    let is_mobile = m3.get();
                    if let Some(book) = state.most_recent_book() {
                        let pct = progress_pct(&book);
                        let badge = status_badge_text(state, &book);
                        let open_book = book.clone();
                        card_box(state)
                            .p(px(if is_mobile { 18.0 } else { 22.0 }))
                            .gap(px(16.0))
                            .overflow_hidden()
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(16.0))
                                    .child(book_cover(
                                        &book.title,
                                        &book.author,
                                        book.cover_abs_path.as_deref(),
                                        if is_mobile { 78.0 } else { 96.0 },
                                        if is_mobile { 110.0 } else { 136.0 },
                                    ))
                                    .child(
                                        view()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .overflow_hidden()
                                            .gap(px(7.0))
                                            .child(
                                                text(book.title.clone())
                                                    .text_size(px(if is_mobile { 17.0 } else { 18.0 }))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(move || state.palette().text)
                                                    .number_of_lines(2)
                                                    .text_overflow(nsh_core::EllipsizeMode::Tail),
                                            )
                                            .child(
                                                text(book.author.clone())
                                                    .text_size(px(13.0))
                                                    .text_color(move || state.palette().text_muted)
                                                    .truncate(),
                                            )
                                            .child(
                                                view()
                                                    .h(px(5.0))
                                                    .w_full()
                                                    .rounded(px(999.0))
                                                    .bg(move || {
                                                        let p = state.palette();
                                                        if is_mobile {
                                                            p.m3.surface_container_highest
                                                        } else {
                                                            p.field
                                                        }
                                                    })
                                                    .overflow_hidden()
                                                    .child(
                                                        view()
                                                            .h_full()
                                                            .w(percentage(pct as f32 / 100.0))
                                                            .rounded(px(999.0))
                                                            .bg(move || {
                                                                let p = state.palette();
                                                                if is_mobile {
                                                                    p.m3.primary
                                                                } else {
                                                                    p.accent
                                                                }
                                                            }),
                                                    ),
                                            )
                                            .child(
                                                text(badge)
                                                    .text_size(px(12.0))
                                                    .text_color(move || state.palette().text_subtle),
                                            ),
                                    ),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .gap(px(10.0))
                                    .child(
                                        primary_btn(
                                            state,
                                            move || state.t("continue_reading"),
                                            move || state.open_book(open_book.clone()),
                                        )
                                        .flex_1(),
                                    )
                                    .child(
                                        secondary_btn(
                                            state,
                                            move || state.t("browse_books"),
                                            move || state.navigate(AppPage::Library),
                                        )
                                        .flex_1(),
                                    ),
                            )
                            .into_element()
                    } else {
                        card_box(state)
                            .p(px(24.0))
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                text(move || state.t("library_empty"))
                                    .text_size(px(16.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(move || state.palette().text),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .gap(px(10.0))
                                    .child(primary_btn(
                                        state,
                                        move || state.t("browse_books"),
                                        move || state.navigate(AppPage::Library),
                                    ))
                                    .child(secondary_btn(
                                        state,
                                        move || state.t("reload_sample"),
                                        move || state.open_sample_chapter(),
                                    )),
                            )
                            .into_element()
                    }
                })),
        )
        .into_element()
}

/// Mobile / Compact Profile Hub ("我") in Option A Warm Editorial Material Design 3.
pub fn profile_page(state: AppState) -> AnyElement {
    let m3 = computed(is_m3_mobile);

    let stat_tile = |label_key: &'static str,
                     value: Box<dyn Fn() -> String>,
                     on_click: Box<dyn Fn()>| {
        card_box(state)
            .flex_1()
            .min_w(px(140.0))
            .p(px(16.0))
            .gap(px(6.0))
            .cursor(Cursor::Pointer)
            .hover(|s| s.opacity(0.92))
            .active(|s| s.opacity(0.8))
            .on_press(move || on_click())
            .child(
                text(move || state.t(label_key))
                    .text_size(px(12.5))
                    .text_color(move || state.palette().text_muted),
            )
            .child(
                text(move || value())
                    .text_size(px(22.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(move || state.palette().text),
            )
    };

    let tool_row = |svg_icon: &'static str, label_key: &'static str, target: AppPage| {
        view()
            .flex_row()
            .items_center()
            .justify_between()
            .px(px(16.0))
            .h(px(56.0))
            .cursor(Cursor::Pointer)
            .hover(|s| s.opacity(0.86))
            .active(|s| s.opacity(0.72))
            .on_press(move || {
                state.back_to_profile.set(true);
                state.navigate(target);
            })
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(14.0))
                    .child(
                        view()
                            .w(px(36.0))
                            .h(px(36.0))
                            .rounded(px(999.0))
                            .bg(move || state.palette().m3.primary_container)
                            .items_center()
                            .justify_center()
                            .child(icon(svg_icon, 17.5, move || {
                                AdaptiveColor::from(state.palette().m3.primary)
                            })),
                    )
                    .child(
                        text(move || state.t(label_key))
                            .text_size(px(15.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(move || state.palette().text),
                    ),
            )
            .child(icon(icons::CHEVRON_RIGHT, 17.0, move || {
                AdaptiveColor::from(state.palette().text_subtle)
            }))
    };

    let row_divider = || {
        view()
            .h(px(1.0))
            .mx(px(16.0))
            .bg(move || state.palette().m3.outline_variant.opacity(0.45))
    };

    scroll()
        .flex_1()
        .bg(move || state.palette().surface_bg(m3.get()))
        .child(
            view()
                .max_w(px(620.0))
                .w_full()
                .mx(auto())
                .px(move || px(if m3.get() { 16.0 } else { 24.0 }))
                .py(move || px(if m3.get() { 18.0 } else { 24.0 }))
                .gap(px(16.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            view()
                                .gap(px(3.0))
                                .child(
                                    text(move || state.t("me"))
                                        .text_size(px(26.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(move || state.palette().text),
                                )
                                .child(
                                    text(move || state.t("profile_hint"))
                                        .text_size(px(13.0))
                                        .text_color(move || state.palette().text_muted),
                                ),
                        )
                        // Quick Light / Dark theme toggle pill
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .h(px(36.0))
                                .px(px(12.0))
                                .rounded(px(999.0))
                                .bg(move || state.palette().m3.surface_container)
                                .hover(|s| s.opacity(0.86))
                                .active(|s| s.opacity(0.72))
                                .cursor(Cursor::Pointer)
                                .on_press(move || state.toggle_light_dark())
                                .child(dynamic(move || {
                                    let dark = state.active_theme.get().dark;
                                    icon(
                                        if dark { icons::SUN } else { icons::MOON },
                                        15.5,
                                        move || AdaptiveColor::from(state.palette().m3.primary),
                                    )
                                }))
                                .child(
                                    text(move || {
                                        state
                                            .active_theme
                                            .get()
                                            .short_label(state.is_english())
                                    })
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(move || state.palette().m3.on_surface),
                                ),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap(px(12.0))
                        .child(stat_tile(
                            "notes",
                            Box::new(move || {
                                state
                                    .stats
                                    .get()
                                    .map(|s| s.total_notes.to_string())
                                    .unwrap_or_else(|| state.all_notes.get().len().to_string())
                            }),
                            Box::new(move || {
                                state.back_to_profile.set(true);
                                state.navigate(AppPage::Notes);
                            }),
                        ))
                        .child(stat_tile(
                            "reading_books",
                            Box::new(move || {
                                state
                                    .stats
                                    .get()
                                    .map(|s| s.reading_books.to_string())
                                    .unwrap_or_else(|| "0".into())
                            }),
                            Box::new(move || {
                                state.shelf_filter.set(ShelfFilter::Reading);
                                state.navigate(AppPage::Library);
                            }),
                        ))
                        .child(stat_tile(
                            "completed_books",
                            Box::new(move || {
                                state
                                    .stats
                                    .get()
                                    .map(|s| s.completed_books.to_string())
                                    .unwrap_or_else(|| "0".into())
                            }),
                            Box::new(move || {
                                state.shelf_filter.set(ShelfFilter::Completed);
                                state.navigate(AppPage::Library);
                            }),
                        ))
                        .child(stat_tile(
                            "reading_time",
                            Box::new(move || {
                                let secs = state
                                    .stats
                                    .get()
                                    .map(|s| s.total_reading_seconds)
                                    .unwrap_or(0);
                                format_duration(state.lang(), secs)
                            }),
                            Box::new(move || {
                                state.back_to_profile.set(false);
                                state.navigate(AppPage::Statistics);
                            }),
                        )),
                )
                .child(
                    card_box(state)
                        .overflow_hidden()
                        .child(tool_row(icons::NOTES, "notes", AppPage::Notes))
                        .child(row_divider())
                        .child(tool_row(icons::CHAT, "chat", AppPage::Chat))
                        .child(row_divider())
                        .child(tool_row(icons::SPARKLES, "skills", AppPage::Skills))
                        .child(row_divider())
                        .child(tool_row(icons::PALETTE, "themes", AppPage::Themes))
                        .child(row_divider())
                        .child(tool_row(icons::SETTINGS, "settings", AppPage::Settings)),
                ),
        )
        .into_element()
}
