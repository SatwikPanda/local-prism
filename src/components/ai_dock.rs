use std::rc::Rc;

use gpui::{App, Div, Entity, Focusable, FontWeight, MouseButton, Window, div, prelude::*, px};

use crate::ui::anim;
use crate::ui::assets::icon;
use crate::components::text_input::TextInput;
use crate::models::{
    ChatMessage, ChatRole,
};
use crate::ui::smooth_scroll::{SmoothScrollHandle, smooth_scroll_y};
use crate::ui::theme::{
    BG_APP, BG_CODE, BG_PANEL, BORDER_DIVIDER, N50, N700, N800, N900, TEXT_PRIMARY, TEXT_SECONDARY,
    TEXT_TERTIARY, color, color_alpha, dock_shadow, radius_pill,
};

pub struct AiDockActions {
    pub on_submit_prompt: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_attach: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_open_ai_settings: Rc<dyn Fn(&mut Window, &mut App)>,
}

/// Floating bottom AI dock rendered over the LaTeX code editor.
pub fn render_floating_ai_dock(
    input: &Entity<TextInput>,
    model_badge: &str,
    has_api_key: bool,
    is_busy: bool,
    actions: AiDockActions,
    cx: &App,
) -> Div {
    let on_attach = actions.on_attach;
    let on_submit = actions.on_submit_prompt;
    let on_settings = actions.on_open_ai_settings;
    let input_focus = input.focus_handle(cx);
    let input_focus_outer = input_focus.clone();
    let badge_label = model_badge.to_string();

    div()
        .w_full()
        .max_w(px(620.0))
        .p(px(6.0))
        .rounded(px(22.0))
        .bg(color_alpha(0xffffff1a))
        .border_1()
        .border_color(color_alpha(0xffffff24))
        .shadow(dock_shadow())
        // Occlude hit-testing against LatexCodeEditor behind this floating card
        // and prevent mouse/wheel events from falling through to the editor.
        .occlude()
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            window.focus(&input_focus_outer);
        })
        .on_mouse_up(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .on_scroll_wheel(|_, _, cx| {
            cx.stop_propagation();
        })
        .child(
            div()
                .w_full()
                .min_h(px(92.0))
                .px(px(14.0))
                .py(px(12.0))
                .rounded(px(16.0))
                .bg(color(BG_APP))
                .border_1()
                .border_color(color(BORDER_DIVIDER))
                .flex()
                .flex_col()
                .justify_between()
                .gap(px(10.0))
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    window.focus(&input_focus);
                })
                .child(div().w_full().child(input.clone()))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .id("dock-attach-btn")
                                        .size(px(30.0))
                                        .rounded(radius_pill())
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(color(N700)))
                                        .active(|s| s.opacity(0.75))
                                        .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                            cx.stop_propagation();
                                            on_attach(w, cx);
                                        })
                                        .child(icon("plus", 16.0, color(TEXT_SECONDARY))),
                                )
                                .child(
                                    div()
                                        .id("dock-ai-model-pill")
                                        .h(px(26.0))
                                        .px(px(10.0))
                                        .rounded(radius_pill())
                                        .bg(color(BG_PANEL))
                                        .border_1()
                                        .border_color(color(BORDER_DIVIDER))
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(6.0))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(color(N800)))
                                        .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                            cx.stop_propagation();
                                            on_settings(w, cx);
                                        })
                                        .child(icon(
                                            if has_api_key { "sparkles" } else { "lock" },
                                            12.0,
                                            color(if has_api_key {
                                                TEXT_SECONDARY
                                            } else {
                                                0xe5a93c
                                            }),
                                        ))
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(color(if has_api_key {
                                                    TEXT_SECONDARY
                                                } else {
                                                    0xe5a93c
                                                }))
                                                .child(if has_api_key {
                                                    badge_label
                                                } else {
                                                    "Configure AI model".to_string()
                                                }),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .id("dock-send-btn")
                                .size(px(32.0))
                                .rounded(radius_pill())
                                .bg(color(if is_busy { N700 } else { N50 }))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .when(!is_busy, |d| {
                                    d.hover(|s| s.bg(color(0xe2e2e2)))
                                        .active(|s| s.opacity(0.75))
                                })
                                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                    cx.stop_propagation();
                                    if !is_busy {
                                        on_submit(w, cx);
                                    }
                                })
                                .child(icon(
                                    if is_busy { "sparkles" } else { "arrow_up" },
                                    16.0,
                                    color(if is_busy { TEXT_PRIMARY } else { N900 }),
                                )),
                        ),
                ),
        )
}

pub struct ChatTabActions {
    pub on_review_paper: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_submit: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_attach: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_open_ai_settings: Rc<dyn Fn(&mut Window, &mut App)>,
}

/// Center-pane full Chat Tab view.
pub fn render_chat_tab_view(
    messages: &[ChatMessage],
    input: &Entity<TextInput>,
    model_badge: &str,
    has_api_key: bool,
    is_loading: bool,
    scroller: SmoothScrollHandle,
    actions: ChatTabActions,
    cx: &App,
) -> Div {
    let on_review = actions.on_review_paper;
    let on_attach = actions.on_attach;
    let on_submit = actions.on_submit;
    let on_settings = actions.on_open_ai_settings;
    let input_focus = input.focus_handle(cx);
    let badge_for_msgs = model_badge.to_string();
    let badge_for_footer = model_badge.to_string();

    div()
        .size_full()
        .bg(color(BG_CODE))
        .flex()
        .flex_col()
        .justify_between()
        .p(px(18.0))
        // Body: either empty "Ready when you are!" or message thread
        .child(if messages.is_empty() {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(22.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(TEXT_PRIMARY))
                        .child("Ready when you are!"),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(color(TEXT_SECONDARY))
                        .child(if has_api_key {
                            format!("Connected to {}", badge_for_msgs)
                        } else {
                            "Configure your AI provider in Settings -> Models to chat".to_string()
                        }),
                )
                .into_any_element()
        } else {
            smooth_scroll_y(
                "chat-messages-scroll",
                scroller,
                div()
                    .px(px(12.0))
                    .py(px(8.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .children(messages.iter().enumerate().map(|(idx, m)| {
                        let is_user = m.role == ChatRole::User;
                        let assistant_label = badge_for_msgs.clone();
                        let msg_div = div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .justify_start()
                            .when(is_user, |d| d.justify_end())
                            .child(
                                div()
                                    .max_w(px(600.0))
                                    .px(px(14.0))
                                    .py(px(10.0))
                                    .rounded(px(14.0))
                                    .bg(if is_user { color(N700) } else { color(BG_PANEL) })
                                    .border_1()
                                    .border_color(color(BORDER_DIVIDER))
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .when(!is_user, |d| {
                                        d.child(
                                            div()
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(6.0))
                                                .child(icon("sparkles", 12.0, color(TEXT_SECONDARY)))
                                                .child(
                                                    div()
                                                        .text_size(px(11.0))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(color(TEXT_TERTIARY))
                                                        .child(assistant_label),
                                                ),
                                        )
                                    })
                                    .child(
                                        div()
                                            .text_size(px(13.5))
                                            .line_height(px(20.0))
                                            .text_color(color(TEXT_PRIMARY))
                                            .child(m.content.clone()),
                                    ),
                            );
                        anim::slide_up_fade(("chat-msg-anim", idx), 180, 8.0, msg_div)
                    }))
                    .when(is_loading, |d| {
                        d.child(
                            div().w_full().flex().flex_row().justify_start().child(
                                div()
                                    .px(px(14.0))
                                    .py(px(10.0))
                                    .rounded(px(14.0))
                                    .bg(color(BG_PANEL))
                                    .border_1()
                                    .border_color(color(BORDER_DIVIDER))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(icon("sparkles", 13.0, color(TEXT_SECONDARY)))
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .text_color(color(TEXT_SECONDARY))
                                            .child("Thinking..."),
                                    ),
                            ),
                        )
                    }),
            )
            .flex_1()
            .into_any_element()
        })
        // Bottom composer + suggestion chip
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.0))
                .when(messages.is_empty(), |d| {
                    let on_review = on_review.clone();
                    d.child(
                        div()
                            .id("review-paper-chip")
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .px(px(14.0))
                            .py(px(8.0))
                            .rounded(radius_pill())
                            .bg(color(N800))
                            .border_1()
                            .border_color(color(BORDER_DIVIDER))
                            .cursor_pointer()
                            .hover(|s| s.bg(color(N700)))
                            .active(|s| s.opacity(0.75))
                            .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                cx.stop_propagation();
                                on_review(w, cx);
                            })
                            .child(icon("sparkles", 14.0, color(TEXT_PRIMARY)))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Review paper"),
                            ),
                    )
                })
                .child(
                    div()
                        .w_full()
                        .min_h(px(102.0))
                        .px(px(14.0))
                        .py(px(12.0))
                        .rounded(px(18.0))
                        .bg(color(BG_APP))
                        .border_1()
                        .border_color(color(BORDER_DIVIDER))
                        .flex()
                        .flex_col()
                        .justify_between()
                        .gap(px(12.0))
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            cx.stop_propagation();
                            window.focus(&input_focus);
                        })
                        .child(div().w_full().child(input.clone()))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .id("chat-attach-btn")
                                                .size(px(30.0))
                                                .rounded(radius_pill())
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .cursor_pointer()
                                                .hover(|s| s.bg(color(N700)))
                                                .active(|s| s.opacity(0.75))
                                                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                                    cx.stop_propagation();
                                                    on_attach(w, cx);
                                                })
                                                .child(icon("plus", 16.0, color(TEXT_SECONDARY))),
                                        )
                                        .child(
                                            div()
                                                .id("chat-ai-model-pill")
                                                .h(px(26.0))
                                                .px(px(10.0))
                                                .rounded(radius_pill())
                                                .bg(color(BG_PANEL))
                                                .border_1()
                                                .border_color(color(BORDER_DIVIDER))
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(6.0))
                                                .cursor_pointer()
                                                .hover(|s| s.bg(color(N800)))
                                                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                                    cx.stop_propagation();
                                                    on_settings(w, cx);
                                                })
                                                .child(icon(
                                                    if has_api_key { "sparkles" } else { "lock" },
                                                    12.0,
                                                    color(if has_api_key {
                                                        TEXT_SECONDARY
                                                    } else {
                                                        0xe5a93c
                                                    }),
                                                ))
                                                .child(
                                                    div()
                                                        .text_size(px(11.5))
                                                        .text_color(color(if has_api_key {
                                                            TEXT_SECONDARY
                                                        } else {
                                                            0xe5a93c
                                                        }))
                                                        .child(if has_api_key {
                                                            badge_for_footer
                                                        } else {
                                                            "Configure AI model".to_string()
                                                        }),
                                                ),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("chat-send-btn")
                                        .size(px(32.0))
                                        .rounded(radius_pill())
                                        .bg(color(N50))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(color(0xe2e2e2)))
                                        .active(|s| s.opacity(0.75))
                                        .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                            cx.stop_propagation();
                                            on_submit(w, cx);
                                        })
                                        .child(icon("arrow_up", 16.0, color(N900))),
                                ),
                        ),
                ),
        )
}
