use std::rc::Rc;

use gpui::{Div, Entity, FontWeight, MouseButton, div, prelude::*, px};

use crate::anim;
use crate::assets::icon;
use crate::components::text_input::TextInput;
use crate::models::{ChatMessage, ChatRole};
use crate::theme::{
    BG_APP, BG_CODE, BG_PANEL, BORDER_DIVIDER, N50, N700, N800, N900, TEXT_PRIMARY, TEXT_SECONDARY,
    TEXT_TERTIARY, color, color_alpha, dock_shadow, radius_pill,
};

pub struct AiDockActions {
    pub on_dismiss_welcome: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
    pub on_submit_prompt: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
    pub on_placeholder_attach: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
    pub on_placeholder_voice: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
}

/// Floating bottom AI dock rendered over the LaTeX code editor (matches live Prism).
pub fn render_floating_ai_dock(
    show_welcome: bool,
    input: &Entity<TextInput>,
    actions: AiDockActions,
) -> Div {
    let on_dismiss = actions.on_dismiss_welcome;
    let on_attach = actions.on_placeholder_attach;
    let on_voice = actions.on_placeholder_voice;
    let on_submit = actions.on_submit_prompt;

    div()
        .w_full()
        .max_w(px(680.0))
        .p(px(6.0))
        .rounded(px(24.0))
        .bg(color_alpha(0xffffff22))
        .border_1()
        .border_color(color_alpha(0xffffff26))
        .shadow(dock_shadow())
        .flex()
        .flex_col()
        .gap(px(6.0))
        .when(show_welcome, |d| {
            let on_dismiss = on_dismiss.clone();
            d.child(
                div()
                    .px(px(12.0))
                    .pt(px(8.0))
                    .pb(px(4.0))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Welcome to Prism!"),
                            )
                            .child(
                                div()
                                    .id("dismiss-welcome-btn")
                                    .size(px(22.0))
                                    .rounded(radius_pill())
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(color_alpha(0xffffff1a)))
                                    .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                        on_dismiss(w, cx);
                                    })
                                    .child(icon("close", 13.0, color(TEXT_SECONDARY))),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .line_height(px(17.0))
                            .text_color(color(TEXT_SECONDARY))
                            .child("Prism helps you write and refine LaTeX\u{2014}and supports your research with explanations, proofs, citations, and summaries. Ask it anything, upload images, or switch to voice mode and just talk."),
                    ),
            )
        })
        // Inner dark composer box
        .child(
            div()
                .w_full()
                .min_h(px(100.0))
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
                .child(div().w_full().child(input.clone()))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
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
                                    on_attach(w, cx);
                                })
                                .child(icon("plus", 16.0, color(TEXT_SECONDARY))),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .id("dock-voice-btn")
                                        .size(px(30.0))
                                        .rounded(radius_pill())
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(color(N700)))
                                        .active(|s| s.opacity(0.75))
                                        .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                            on_voice(w, cx);
                                        })
                                        .child(icon("waveform", 16.0, color(TEXT_SECONDARY))),
                                )
                                .child(
                                    div()
                                        .id("dock-send-btn")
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
                                            on_submit(w, cx);
                                        })
                                        .child(icon("arrow_up", 16.0, color(N900))),
                                ),
                        ),
                ),
        )
}

pub struct ChatTabActions {
    pub on_review_paper: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
    pub on_submit: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
    pub on_attach: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
}

/// Center-pane full Chat Tab (matches live Prism `+` New chat view).
pub fn render_chat_tab_view(
    messages: &[ChatMessage],
    input: &Entity<TextInput>,
    actions: ChatTabActions,
) -> Div {
    let on_review = actions.on_review_paper;
    let on_attach = actions.on_attach;
    let on_submit = actions.on_submit;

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
                .child(
                    div()
                        .text_size(px(22.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(TEXT_PRIMARY))
                        .child("Ready when you are!"),
                )
                .into_any_element()
        } else {
            div()
                .id("chat-messages-scroll")
                .flex_1()
                .overflow_y_scroll()
                .px(px(12.0))
                .py(px(8.0))
                .flex()
                .flex_col()
                .gap(px(14.0))
                .children(messages.iter().enumerate().map(|(idx, m)| {
                    let is_user = m.role == ChatRole::User;
                    let msg_div = div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .justify_start()
                        .when(is_user, |d| d.justify_end())
                        .child(
                            div()
                                .max_w(px(560.0))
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
                                                    .child("Prism AI (Placeholder)"),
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
                        .child(div().w_full().child(input.clone()))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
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
                                            on_attach(w, cx);
                                        })
                                        .child(icon("plus", 16.0, color(TEXT_SECONDARY))),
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
                                            on_submit(w, cx);
                                        })
                                        .child(icon("arrow_up", 16.0, color(N900))),
                                ),
                        ),
                ),
        )
}

pub fn make_placeholder_ai_reply(prompt: &str) -> String {
    let trimmed = prompt.trim();
    if trimmed.eq_ignore_ascii_case("Review paper") {
        "AI Placeholder — In the full OpenAI Prism experience, this reviews your LaTeX sections, math notation, clarity, and structure. Local AI inference is not connected here; this chat thread demonstrates the Prism AI workflow locally.".to_string()
    } else {
        format!(
            "AI Placeholder — Received: \"{trimmed}\".\n\nLocal Prism keeps all AI panels, chat tabs, and \"Fix with AI\" actions interactive as placeholders without requiring an OpenAI login or API key."
        )
    }
}
