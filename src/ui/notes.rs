//! Global Notes & Excerpts view (accessible from both desktop sidebar and mobile Profile).

use nsh_core::LineHeight;
use nsh_core::element::input;
use nsh_core::prelude::*;

use crate::icons::{self, icon};
use crate::palette::is_m3_mobile;
use crate::services::location::split_note_content;
use crate::state::AppState;
use crate::ui::components::{card_box, ghost_btn, m3_search_bar, secondary_btn, text_field};

pub fn notes_page(state: AppState) -> AnyElement {
    let m3 = computed(is_m3_mobile);
    let search = signal(String::new());

    let filtered = computed(move || {
        let q = search.get().trim().to_lowercase();
        state
            .all_notes
            .get()
            .into_iter()
            .filter(|n| {
                q.is_empty()
                    || n.book_title
                        .as_deref()
                        .is_some_and(|t| t.to_lowercase().contains(&q))
                    || n.content.to_lowercase().contains(&q)
            })
            .collect::<Vec<_>>()
    });

    view()
        .flex_1()
        .h_full()
        .bg(move || state.palette().surface_bg(m3.get()))
        .child(dynamic(move || {
            if m3.get() {
                view()
                    .px(px(16.0))
                    .pt(px(14.0))
                    .pb(px(10.0))
                    .gap(px(12.0))
                    .child(m3_search_bar(
                        state,
                        move || search.get(),
                        move || state.t("search_placeholder").to_string(),
                        move |v: &str| search.set(v.to_string()),
                        None,
                    ))
                    .into_element()
            } else {
                view()
                    .px(px(28.0))
                    .pt(px(22.0))
                    .pb(px(14.0))
                    .border_b_1()
                    .border_color(move || state.palette().border_subtle)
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
                                text(move || state.t("notes"))
                                    .text_size(px(24.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(move || state.palette().text),
                            )
                            .child(
                                text(move || format!("{}", filtered.get().len()))
                                    .text_size(px(13.0))
                                    .text_color(move || state.palette().text_muted),
                            ),
                    )
                    .child(
                        view()
                            .w(px(240.0))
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
                                    .value(move || search.get())
                                    .placeholder(move || state.t("search_placeholder").to_string())
                                    .placeholder_color(move || state.palette().text_subtle)
                                    .text_size(px(13.0))
                                    .text_color(move || state.palette().text)
                                    .on_change(move |v: &str| search.set(v.to_string())),
                            ),
                    )
                    .into_element()
            }
        }))
        .child(
            scroll().flex_1().child(
                view()
                    .max_w(px(860.0))
                    .w_full()
                    .mx(auto())
                    .px(move || px(if m3.get() { 16.0 } else { 28.0 }))
                    .py(move || px(if m3.get() { 12.0 } else { 22.0 }))
                    .gap(px(12.0))
                    .child(dynamic(move || {
                        let notes = filtered.get();
                        if notes.is_empty() {
                            return view()
                                .py(px(64.0))
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    text(move || state.t("no_notes"))
                                        .text_size(px(17.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(move || state.palette().text),
                                )
                                .child(
                                    text(move || state.t("no_notes_hint"))
                                        .text_size(px(13.0))
                                        .text_color(move || state.palette().text_muted),
                                )
                                .into_element();
                        }

                        view()
                            .gap(px(12.0))
                            .children(notes.into_iter().map(|note| {
                                let content_str = note.content.clone();
                                let (q, body) = split_note_content(&content_str);
                                let quote = q.to_string();
                                let draft = signal(body.to_string());
                                let book_title = note
                                    .book_title
                                    .clone()
                                    .unwrap_or_else(|| "ReadWise".into());
                                let source_book = note.book_id.as_deref().and_then(|bid| {
                                    state.shelf.get().into_iter().find(|b| b.id == bid)
                                });
                                let nid_save = note.id.clone();
                                let nid_del = note.id.clone();
                                let q_save = quote.clone();

                                card_box(state)
                                    .p(px(18.0))
                                    .gap(px(10.0))
                                    .child(
                                        view()
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(10.0))
                                            .min_w(px(0.0))
                                            .child(
                                                text(format!("《{book_title}》"))
                                                    .flex_1()
                                                    .min_w(px(0.0))
                                                    .text_size(px(12.5))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(move || state.palette().accent)
                                                    .truncate(),
                                            )
                                            .when_some(source_book, |v, book| {
                                                v.child(ghost_btn(
                                                    state,
                                                    move || state.t("open_source_book"),
                                                    move || state.open_book(book.clone()),
                                                ))
                                            }),
                                    )
                                    .child(
                                        view()
                                            .pl(px(12.0))
                                            .py(px(4.0))
                                            .border_l(px(3.0))
                                            .border_color(move || state.palette().accent)
                                            .child(
                                                text(format!("“{quote}”"))
                                                    .text_size(px(13.5))
                                                    .italic()
                                                    .line_height(LineHeight::Multiple(1.5))
                                                    .text_color(move || state.palette().text_muted),
                                            ),
                                    )
                                    .child(
                                        text_field(
                                            state,
                                            move || draft.get(),
                                            move || state.t("note_placeholder").to_string(),
                                            move |v| draft.set(v.to_string()),
                                        )
                                        .multiline(true),
                                    )
                                    .child(
                                        view()
                                            .flex_row()
                                            .justify_end()
                                            .gap(px(8.0))
                                            .child(ghost_btn(
                                                state,
                                                move || state.t("delete"),
                                                move || state.delete_note(nid_del.clone()),
                                            ))
                                            .child(secondary_btn(
                                                state,
                                                move || state.t("save"),
                                                move || {
                                                    state.update_note_body(
                                                        nid_save.clone(),
                                                        q_save.clone(),
                                                        draft.get_untracked(),
                                                    );
                                                },
                                            )),
                                    )
                            }))
                            .into_element()
                    })),
            ),
        )
        .into_element()
}
