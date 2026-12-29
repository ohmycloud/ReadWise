//! AI Skills / Prompt Templates management page (System global prompts + Custom one-shot skills).

use nsh_core::LineHeight;
use nsh_core::prelude::*;

use crate::palette::is_m3_mobile;
use crate::state::{AppPage, AppState};
use crate::ui::components::{
    card_box, danger_btn, ghost_btn, pill_chip, primary_btn, secondary_btn, text_field,
};

pub fn skills_page(state: AppState) -> AnyElement {
    let editing_id = signal(None::<String>);
    let editing_is_system = signal(false);
    let draft_name = signal(String::new());
    let draft_content = signal(String::new());
    let draft_active = signal(true);

    let is_stacked = computed(move || window().width < px(920.0));
    let m3 = computed(is_m3_mobile);

    let reset_editor = move || {
        editing_id.set(None);
        editing_is_system.set(false);
        draft_name.set(String::new());
        draft_content.set(String::new());
        draft_active.set(true);
    };

    view()
        .flex_1()
        .h_full()
        .bg(move || state.palette().surface_bg(m3.get()))
        .child(
            view()
                .px(move || px(if m3.get() { 16.0 } else { 28.0 }))
                .py(move || px(if m3.get() { 14.0 } else { 18.0 }))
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
                        .gap(px(4.0))
                        .child(
                            text(move || state.t("skills"))
                                .text_size(px(22.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(move || state.palette().text),
                        )
                        .child(
                            text(move || state.t("skill_editor_hint"))
                                .text_size(px(12.5))
                                .text_color(move || state.palette().text_muted),
                        ),
                )
                .child(primary_btn(state, move || state.t("new_skill"), reset_editor)),
        )
        .child(
            scroll().flex_1().child(
                view()
                    .p(move || px(if m3.get() { 16.0 } else { 28.0 }))
                    .gap(px(18.0))
                    .child(dynamic(move || {
                        let stacked = is_stacked.get();
                        let list_pane = view()
                            .flex_1()
                            .min_w(px(300.0))
                            .gap(px(10.0))
                            .children(state.skills.get().into_iter().map(|skill| {
                                let preview: String = skill
                                    .content
                                    .replace('\n', " ")
                                    .chars()
                                    .take(100)
                                    .collect();
                                let is_sys = skill.is_system;
                                let is_active = skill.is_active;
                                let sid_toggle = skill.id.clone();
                                let sid_del = skill.id.clone();
                                let skill_edit = skill.clone();
                                let skill_use = skill.clone();

                                card_box(state)
                                    .p(px(16.0))
                                    .gap(px(10.0))
                                    .child(
                                        view()
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(8.0))
                                            .child(
                                                view()
                                                    .flex_row()
                                                    .items_center()
                                                    .gap(px(8.0))
                                                    .child(
                                                        text(skill.name.clone())
                                                            .text_size(px(15.0))
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(move || state.palette().text),
                                                    )
                                                    .child(
                                                        view()
                                                            .px(px(7.0))
                                                            .py(px(2.0))
                                                            .rounded(px(6.0))
                                                            .bg(move || {
                                                                let p = state.palette();
                                                                if is_sys {
                                                                    p.accent_soft
                                                                } else {
                                                                    p.field
                                                                }
                                                            })
                                                            .child(
                                                                text(move || {
                                                                    if is_sys {
                                                                        state.t("system_badge")
                                                                    } else {
                                                                        state.t("custom_badge")
                                                                    }
                                                                })
                                                                .text_size(px(11.0))
                                                                .font_weight(FontWeight::MEDIUM)
                                                                .text_color(move || {
                                                                    let p = state.palette();
                                                                    if is_sys {
                                                                        p.accent
                                                                    } else {
                                                                        p.text_muted
                                                                    }
                                                                }),
                                                            ),
                                                    ),
                                            )
                                            .child(pill_chip(
                                                state,
                                                move || {
                                                    if is_active {
                                                        state.t("enabled_on")
                                                    } else {
                                                        state.t("disabled_off")
                                                    }
                                                },
                                                is_active,
                                                move || {
                                                    state.toggle_skill(
                                                        sid_toggle.clone(),
                                                        !is_active,
                                                    );
                                                },
                                            )),
                                    )
                                    .child(
                                        text(preview)
                                            .text_size(px(12.5))
                                            .line_height(LineHeight::Multiple(1.45))
                                            .text_color(move || state.palette().text_muted)
                                            .number_of_lines(2),
                                    )
                                    .child(
                                        view()
                                            .flex_row()
                                            .flex_wrap()
                                            .gap(px(8.0))
                                            .when(!is_sys && is_active, |v| {
                                                v.child(primary_btn(
                                                    state,
                                                    move || state.t("use_next"),
                                                    move || {
                                                        state
                                                            .pending_skill
                                                            .set(Some(skill_use.clone()));
                                                        state.navigate(AppPage::Chat);
                                                    },
                                                ))
                                            })
                                            .child(secondary_btn(
                                                state,
                                                move || state.t("edit"),
                                                move || {
                                                    editing_id.set(Some(skill_edit.id.clone()));
                                                    editing_is_system.set(skill_edit.is_system);
                                                    draft_name.set(skill_edit.name.clone());
                                                    draft_content.set(skill_edit.content.clone());
                                                    draft_active.set(skill_edit.is_active);
                                                },
                                            ))
                                            .when(!is_sys, |v| {
                                                v.child(danger_btn(
                                                    state,
                                                    move || state.t("delete"),
                                                    move || state.delete_skill(sid_del.clone()),
                                                ))
                                            }),
                                    )
                            }));

                        let editor_pane = card_box(state)
                            .flex_1()
                            .min_w(px(320.0))
                            .p(px(20.0))
                            .gap(px(14.0))
                            .child(
                                text(move || {
                                    if editing_id.get().is_some() {
                                        state.t("edit")
                                    } else {
                                        state.t("new_skill")
                                    }
                                })
                                .text_size(px(16.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(move || state.palette().text),
                            )
                            .child(
                                view()
                                    .gap(px(6.0))
                                    .child(
                                        text(move || state.t("skill_name"))
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(move || state.palette().text_muted),
                                    )
                                    .child(
                                        text_field(
                                            state,
                                            move || draft_name.get(),
                                            move || state.t("skill_name_placeholder").to_string(),
                                            move |v| draft_name.set(v.to_string()),
                                        )
                                        .readonly(move || editing_is_system.get()),
                                    ),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        text(move || state.t("enable_skill"))
                                            .text_size(px(13.0))
                                            .text_color(move || state.palette().text),
                                    )
                                    .child(pill_chip(
                                        state,
                                        move || {
                                            if draft_active.get() {
                                                state.t("enabled_on")
                                            } else {
                                                state.t("disabled_off")
                                            }
                                        },
                                        move || draft_active.get(),
                                        move || draft_active.update(|v| *v = !*v),
                                    )),
                            )
                            .child(
                                view()
                                    .gap(px(6.0))
                                    .child(
                                        text(move || state.t("prompt_template"))
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(move || state.palette().text_muted),
                                    )
                                    .child(
                                        text_field(
                                            state,
                                            move || draft_content.get(),
                                            move || state.t("skill_prompt_placeholder").to_string(),
                                            move |v| draft_content.set(v.to_string()),
                                        )
                                        .multiline(true)
                                        .min_h(px(200.0)),
                                    ),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .justify_end()
                                    .gap(px(8.0))
                                    .child(ghost_btn(state, move || state.t("clear"), reset_editor))
                                    .child(primary_btn(state, move || state.t("save"), move || {
                                        state.save_skill(
                                            editing_id.get_untracked(),
                                            draft_name.get_untracked(),
                                            draft_content.get_untracked(),
                                            draft_active.get_untracked(),
                                        );
                                    })),
                            );

                        if stacked {
                            view().gap(px(20.0)).child(list_pane).child(editor_pane)
                        } else {
                            view()
                                .flex_row()
                                .items_start()
                                .gap(px(20.0))
                                .child(list_pane)
                                .child(editor_pane)
                        }
                    })),
            ),
        )
        .into_element()
}
