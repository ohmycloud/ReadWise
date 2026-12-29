//! Standalone AI Chat page & Docked Reader AI Side Panel sharing live streaming SSE state,
//! rich Markdown rendering via `nsh_base::text_view`, one-shot custom skill pill, and Stop/New Chat.

use nsh_base::{MarkdownOptions, text_view};
use nsh_core::LineHeight;
use nsh_core::element::input;
use nsh_core::prelude::*;

use crate::icons::{self, icon};
use crate::palette::is_m3_mobile;
use crate::services::reading_aids::extract_citation_numbers;
use crate::state::{AppPage, AppState};
use crate::ui::components::{danger_btn, ghost_btn, icon_btn, primary_btn, secondary_btn};

pub fn chat_page(state: AppState) -> AnyElement {
    let draft = signal(String::new());
    let m3 = computed(is_m3_mobile);

    view()
        .flex_1()
        .h_full()
        .bg(move || state.palette().surface_bg(m3.get()))
        // Header
        .child(
            view()
                .px(move || px(if m3.get() { 16.0 } else { 28.0 }))
                .py(move || px(if m3.get() { 12.0 } else { 16.0 }))
                .border_b_1()
                .border_color(move || state.palette().border_subtle)
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(3.0))
                        .child(
                            text(move || state.t("chat"))
                                .text_size(px(22.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(move || state.palette().text),
                        )
                        .child(
                            text(move || backend_badge_text(state))
                                .text_size(px(12.0))
                                .text_color(move || state.palette().text_muted)
                                .truncate(),
                        ),
                )
                .child(secondary_btn(state, move || state.t("new_chat"), move || {
                    state.start_new_chat();
                })),
        )
        // Message list
        .child(chat_messages_scroll(state, false))
        // Composer footer
        .child(chat_composer_bar(state, draft, false))
        .into_element()
}

/// Docked Reader AI Side Panel (380px on desktop, full width M3 surface on compact mobile).
pub fn reader_ai_side_panel(state: AppState, is_compact: Memo<bool>) -> View {
    let draft = signal(String::new());

    view()
        .w(move || {
            if is_compact.get() {
                window().width
            } else {
                px(380.0)
            }
        })
        .h_full()
        .bg(move || {
            let p = state.palette();
            if is_compact.get() {
                p.m3.surface
            } else {
                p.sidebar
            }
        })
        .border_l_1()
        .border_color(move || state.palette().border_subtle)
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .px(px(16.0))
                .py(px(11.0))
                .border_b_1()
                .border_color(move || state.palette().border_subtle)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(7.0))
                        .child(icon(icons::SPARKLES, 15.0, move || {
                            AdaptiveColor::from(state.palette().accent)
                        }))
                        .child(
                            text(move || state.t("reader_ai"))
                                .text_size(px(14.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(move || state.palette().text),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .child(ghost_btn(state, move || state.t("new_chat"), move || {
                            state.start_new_chat();
                        }))
                        .child(icon_btn(state, icons::CLOSE, 15.0, false, move || {
                            state.reader_ai_open.set(false);
                        })),
                ),
        )
        .child(chat_messages_scroll(state, true))
        .child(chat_composer_bar(state, draft, true))
}

fn backend_badge_text(state: AppState) -> String {
    if let Some(local) = state.local_ai_session.get() {
        if state.is_english() {
            format!("Local llama.cpp · 127.0.0.1:{}", local.port)
        } else {
            format!("本地模型就绪 · 127.0.0.1:{}", local.port)
        }
    } else {
        let cfg = state.ai_settings.get();
        if cfg.model.trim().is_empty() {
            state.t("ai_not_configured").into()
        } else {
            format!("{} · {}", cfg.model, cfg.endpoint)
        }
    }
}

fn chat_messages_scroll(state: AppState, compact: bool) -> Scroll {
    let pad_x = if compact { 14.0 } else { 28.0 };
    scroll().flex_1().child(
        view()
            .max_w(px(if compact { 380.0 } else { 820.0 }))
            .w_full()
            .mx(auto())
            .px(px(pad_x))
            .py(px(18.0))
            .gap(px(12.0))
            .child(dynamic(move || {
                let msgs = state.chat_messages.get();
                let streaming = state.chat_streaming.get();
                let is_streaming = state.chat_is_streaming.get();
                let thinking = state.chat_thinking.get();

                if msgs.is_empty() && !is_streaming {
                    let ai_ready = state.local_ai_session.get().is_some()
                        || !state.ai_settings.get().model.trim().is_empty();
                    return view()
                        .py(px(56.0))
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            view()
                                .w(px(48.0))
                                .h(px(48.0))
                                .rounded(px(14.0))
                                .bg(move || state.palette().accent_soft)
                                .items_center()
                                .justify_center()
                                .child(icon(icons::SPARKLES, 22.0, move || {
                                    AdaptiveColor::from(state.palette().accent)
                                })),
                        )
                        .child(
                            text(move || {
                                if ai_ready {
                                    state.t("reader_ai_hint")
                                } else {
                                    state.t("ai_not_configured")
                                }
                            })
                            .text_size(px(13.5))
                            .text_color(move || state.palette().text_muted)
                            .text_center(),
                        )
                        .when(!ai_ready, |v| {
                            v.child(
                                view().mt(px(4.0)).child(secondary_btn(
                                    state,
                                    move || state.t("settings"),
                                    move || {
                                        state.reader_ai_open.set(false);
                                        state.navigate(AppPage::Settings);
                                    },
                                )),
                            )
                        })
                        .into_element();
                }

                let mut col = view().gap(px(12.0));
                for m in msgs {
                    if m.is_user {
                        col = col.child(
                            view().w_full().items_end().child(
                                view()
                                    .max_w(percentage(0.85))
                                    .px(px(14.0))
                                    .py(px(10.0))
                                    .rounded(px(14.0))
                                    .bg(move || state.palette().accent)
                                    .child(
                                        text(m.text)
                                            .text_size(px(13.5))
                                            .line_height(LineHeight::Multiple(1.5))
                                            .text_color(move || state.palette().accent_fg),
                                    ),
                            ),
                        );
                    } else {
                        col = col.child(assistant_bubble(state, m.text, false));
                    }
                }

                if is_streaming {
                    if thinking && streaming.is_empty() {
                        col = col.child(
                            view()
                                .px(px(14.0))
                                .py(px(10.0))
                                .rounded(px(12.0))
                                .bg(move || state.palette().card)
                                .border_1()
                                .border_color(move || state.palette().border_subtle)
                                .child(
                                    text(move || state.t("model_thinking"))
                                        .text_size(px(13.0))
                                        .italic()
                                        .text_color(move || state.palette().accent),
                                ),
                        );
                    } else {
                        let display = if streaming.is_empty() {
                            state.t("generating").to_string()
                        } else {
                            streaming
                        };
                        col = col.child(assistant_bubble(state, display, true));
                    }
                }

                col.into_element()
            })),
    )
}

fn assistant_bubble(state: AppState, markdown: String, streaming: bool) -> View {
    let mut opts = MarkdownOptions::default();
    opts.streaming = streaming;
    let citations = if !streaming && state.reader_book.get_untracked().is_some() {
        extract_citation_numbers(&markdown)
    } else {
        Vec::new()
    };
    let has_citations = !citations.is_empty();

    view()
        .w_full()
        .px(px(15.0))
        .py(px(12.0))
        .rounded(px(14.0))
        .bg(move || state.palette().card)
        .border_1()
        .border_color(move || state.palette().border_subtle)
        .gap(px(10.0))
        .child(
            text_view()
                .markdown(SharedString::from(markdown))
                .options(opts)
                .selectable(true),
        )
        .when(has_citations, |v| {
            v.child(
                view()
                    .pt(px(8.0))
                    .border_t_1()
                    .border_color(move || state.palette().border_subtle)
                    .gap(px(6.0))
                    .child(
                        text(move || state.t("source_citations"))
                            .text_size(px(11.0))
                            .text_color(move || state.palette().text_subtle),
                    )
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .gap(px(6.0))
                            .children(citations.into_iter().map(|sec_num| {
                                view()
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .rounded(px(999.0))
                                    .bg(move || state.palette().accent_soft)
                                    .border_1()
                                    .border_color(move || state.palette().accent.opacity(0.3))
                                    .hover(|s| s.opacity(0.82))
                                    .cursor(Cursor::Pointer)
                                    .on_press(move || {
                                        let ch = state.chapter_idx.get_untracked();
                                        state.goto_chapter_block(ch, sec_num.saturating_sub(1));
                                    })
                                    .child(
                                        text(format!("§{sec_num}"))
                                            .text_size(px(11.5))
                                            .font_family(crate::palette::MONO_FONT_FAMILY)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(move || state.palette().accent),
                                    )
                            })),
                    ),
            )
        })
}

fn chat_composer_bar(state: AppState, draft: Signal<String>, compact: bool) -> View {
    let pad_x = if compact { 12.0 } else { 28.0 };
    let slash_open = signal(false);
    let show_slash_menu = computed(move || {
        compact && (slash_open.get() || draft.get().trim_start().starts_with('/'))
    });

    view()
        .px(px(pad_x))
        .py(px(12.0))
        .border_t_1()
        .border_color(move || state.palette().border_subtle)
        .bg(move || state.palette().sidebar)
        .gap(px(8.0))
        // Pinned `[§N]` passage quote from Focus Mode (`Tab`)
        .child(when(
            move || compact && state.ai_prefill_quote.get().is_some(),
            move || {
                let (sec, quote) = state.ai_prefill_quote.get().unwrap_or((1, String::new()));
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .py(px(7.0))
                    .rounded(px(9.0))
                    .bg(move || state.palette().card)
                    .border_1()
                    .border_color(move || state.palette().accent.opacity(0.35))
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                text(format!("§{sec}"))
                                    .text_size(px(11.0))
                                    .font_family(crate::palette::MONO_FONT_FAMILY)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(move || state.palette().accent),
                            )
                            .child(
                                text(quote)
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .text_size(px(12.0))
                                    .text_color(move || state.palette().text_muted)
                                    .truncate(),
                            ),
                    )
                    .child(icon_btn(state, icons::CLOSE, 13.0, false, move || {
                        state.ai_prefill_quote.set(None);
                    }))
            },
        ))
        // Reader AI `/` Slash Skills palette (Torto-inspired chapter-aware skills with `[§N]` citations)
        .child(when(show_slash_menu, move || {
            let custom_skills: Vec<_> = state
                .skills
                .get()
                .into_iter()
                .filter(|s| !s.is_system && s.is_active && !s.content.trim().is_empty())
                .take(4)
                .collect();

            view()
                .p(px(8.0))
                .rounded(px(11.0))
                .bg(move || state.palette().card)
                .border_1()
                .border_color(move || state.palette().border)
                .gap(px(4.0))
                .child(
                    text(move || state.t("slash_commands"))
                        .px(px(6.0))
                        .pb(px(2.0))
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || state.palette().text_subtle),
                )
                .child(slash_skill_row(
                    state,
                    move || state.t("slash_summarize"),
                    move || state.t("slash_summarize_desc"),
                    move || {
                        slash_open.set(false);
                        draft.set(String::new());
                        let title = state.t("slash_summarize").to_string();
                        let instr = if state.is_english() {
                            "Summarize the main arguments and takeaways of this chapter cleanly with bullet points."
                        } else {
                            "请用清晰的结构化要点总结当前章节的核心论点与关键结论。"
                        };
                        state.send_reader_slash_command(title, instr.into());
                    },
                ))
                .child(slash_skill_row(
                    state,
                    move || state.t("slash_explain"),
                    move || state.t("slash_explain_desc"),
                    move || {
                        slash_open.set(false);
                        draft.set(String::new());
                        let title = state.t("slash_explain").to_string();
                        let instr = if state.is_english() {
                            "Break down the key concepts, terminology, formulas, and reasoning steps in this passage."
                        } else {
                            "请深入拆解本段/本章的核心概念、专业术语、公式与论证逻辑，用通俗易懂的例子辅助说明。"
                        };
                        state.send_reader_slash_command(title, instr.into());
                    },
                ))
                .child(slash_skill_row(
                    state,
                    move || state.t("slash_quiz"),
                    move || state.t("slash_quiz_desc"),
                    move || {
                        slash_open.set(false);
                        draft.set(String::new());
                        let title = state.t("slash_quiz").to_string();
                        let instr = if state.is_english() {
                            "Generate 3 active-recall comprehension questions based on this chapter, with collapsible/brief answers referencing [§N]."
                        } else {
                            "请基于当前章节生成 3 道高质量主动回忆测验题，并在末尾给出简明参考答案。"
                        };
                        state.send_reader_slash_command(title, instr.into());
                    },
                ))
                .children(custom_skills.into_iter().map(|sk| {
                    let cmd_name = format!("/{}", sk.name);
                    let preview: String = sk.content.trim().chars().take(48).collect();
                    let sk_content = sk.content.clone();
                    let cmd_disp = cmd_name.clone();
                    slash_skill_row(
                        state,
                        cmd_name,
                        preview,
                        move || {
                            slash_open.set(false);
                            draft.set(String::new());
                            state.send_reader_slash_command(cmd_disp.clone(), sk_content.clone());
                        },
                    )
                }))
        }))
        // One-shot pending skill pill
        .child(when(
            move || state.pending_skill.get().is_some(),
            move || {
                let name = state
                    .pending_skill
                    .get()
                    .map(|s| s.name)
                    .unwrap_or_default();
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px(px(10.0))
                    .py(px(6.0))
                    .rounded(px(9.0))
                    .bg(move || state.palette().accent_soft)
                    .child(
                        text(format!("✦ {name}"))
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(move || state.palette().accent),
                    )
                    .child(ghost_btn(
                        state,
                        move || state.t("cancel_template"),
                        move || state.pending_skill.set(None),
                    ))
            },
        ))
        // Status line
        .child(when(
            move || !state.chat_status.get().is_empty(),
            move || {
                text(move || state.chat_status.get())
                    .text_size(px(11.5))
                    .text_color(move || state.palette().text_subtle)
            },
        ))
        // Input + `/` Slash button + Send / Stop
        .child(
            view()
                .max_w(px(if compact { 380.0 } else { 820.0 }))
                .w_full()
                .mx(auto())
                .flex_row()
                .items_end()
                .gap(px(8.0))
                .when(compact, |v| {
                    v.child(
                        view()
                            .w(px(34.0))
                            .h(px(36.0))
                            .rounded(px(10.0))
                            .items_center()
                            .justify_center()
                            .bg(move || {
                                if show_slash_menu.get() {
                                    state.palette().accent_soft
                                } else {
                                    state.palette().field
                                }
                            })
                            .border_1()
                            .border_color(move || {
                                if show_slash_menu.get() {
                                    state.palette().accent.opacity(0.45)
                                } else {
                                    state.palette().border
                                }
                            })
                            .hover(|s| s.opacity(0.84))
                            .cursor(Cursor::Pointer)
                            .on_press(move || slash_open.update(|o| *o = !*o))
                            .child(
                                text("/")
                                    .text_size(px(14.5))
                                    .font_family(crate::palette::MONO_FONT_FAMILY)
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(move || {
                                        let p = state.palette();
                                        if show_slash_menu.get() {
                                            p.accent
                                        } else {
                                            p.text_muted
                                        }
                                    }),
                            ),
                    )
                })
                .child(
                    input()
                        .flex_1()
                        .value(move || draft.get())
                        .placeholder(move || state.t("chat_placeholder").to_string())
                        .placeholder_color(move || state.palette().text_subtle)
                        .px(px(12.0))
                        .py(px(9.0))
                        .rounded(px(10.0))
                        .bg(move || state.palette().field)
                        .border_1()
                        .border_color(move || state.palette().border)
                        .text_size(px(13.5))
                        .text_color(move || state.palette().text)
                        .on_change(move |v: &str| draft.set(v.to_string()))
                        .on_submit(move |v: &str| {
                            let msg = v.trim().to_string();
                            if !msg.is_empty() {
                                slash_open.set(false);
                                draft.set(String::new());
                                dispatch_reader_or_chat(state, msg, compact);
                            }
                        }),
                )
                .child(dynamic(move || {
                    if state.chat_is_streaming.get() {
                        danger_btn(state, move || state.t("stop"), move || {
                            state.stop_chat_stream();
                        })
                        .into_element()
                    } else {
                        primary_btn(state, move || state.t("send"), move || {
                            let msg = draft.get_untracked().trim().to_string();
                            if !msg.is_empty() {
                                slash_open.set(false);
                                draft.set(String::new());
                                dispatch_reader_or_chat(state, msg, compact);
                            }
                        })
                        .into_element()
                    }
                })),
        )
}

fn dispatch_reader_or_chat(state: AppState, msg: String, compact: bool) {
    if compact && msg.starts_with('/') {
        let lower = msg.to_ascii_lowercase();
        if lower == "/总结" || lower == "/summarize" || lower.starts_with("/总结 ") || lower.starts_with("/summarize ") {
            let instr = if state.is_english() {
                "Summarize the main arguments and takeaways of this chapter cleanly with bullet points."
            } else {
                "请用清晰的结构化要点总结当前章节的核心论点与关键结论。"
            };
            state.send_reader_slash_command(msg, instr.into());
            return;
        }
        if lower == "/精解" || lower == "/explain" || lower.starts_with("/精解 ") || lower.starts_with("/explain ") {
            let instr = if state.is_english() {
                "Break down the key concepts, terminology, formulas, and reasoning steps in this passage."
            } else {
                "请深入拆解本段/本章的核心概念、专业术语、公式与论证逻辑，用通俗易懂的例子辅助说明。"
            };
            state.send_reader_slash_command(msg, instr.into());
            return;
        }
        if lower == "/考我" || lower == "/quiz" || lower.starts_with("/考我 ") || lower.starts_with("/quiz ") {
            let instr = if state.is_english() {
                "Generate 3 active-recall comprehension questions based on this chapter, with brief answers referencing [§N]."
            } else {
                "请基于当前章节生成 3 道高质量主动回忆测验题，并在末尾给出简明参考答案。"
            };
            state.send_reader_slash_command(msg, instr.into());
            return;
        }
    }
    state.send_chat_message(msg, compact);
}

fn slash_skill_row(
    state: AppState,
    cmd: impl IntoReactive<SharedString> + 'static,
    desc: impl IntoReactive<SharedString> + 'static,
    on_click: impl Fn() + 'static,
) -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .px(px(8.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .hover(|s| s.opacity(0.84))
        .cursor(Cursor::Pointer)
        .on_press(on_click)
        .child(
            text(cmd)
                .text_size(px(12.5))
                .font_family(crate::palette::MONO_FONT_FAMILY)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || state.palette().accent),
        )
        .child(
            text(desc)
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(11.5))
                .text_color(move || state.palette().text_muted)
                .truncate(),
        )
}
