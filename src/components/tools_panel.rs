use std::rc::Rc;

use gpui::{Div, Entity, FontWeight, MouseButton, WindowControlArea, div, prelude::*, px};

use crate::ui::anim;
use crate::ui::assets::icon;
use crate::components::text_input::TextInput;
use crate::models::{
    CommentFilter, CommentItem, DiagnosticItem, DiagnosticSeverity, DocumentStats, ToolsTab,
    VersionSnapshot, format_relative_long,
};
use crate::ui::smooth_scroll::{SmoothScrollHandle, smooth_scroll_y};
use crate::ui::theme::{
    ACCENT_ERROR, ACCENT_WARNING, AVATAR_RED, BG_APP, BG_PANEL, BORDER_DIVIDER, BORDER_INPUT, N50,
    N600, N700, N800, TEXT_PRIMARY, TEXT_SECONDARY, TEXT_TERTIARY, color, color_alpha, radius_pill,
};

pub struct ToolsPanelActions {
    pub on_select_tab: Rc<dyn Fn(ToolsTab, &mut gpui::Window, &mut gpui::App)>,
    pub on_create_snapshot: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
    pub on_restore_snapshot: Rc<dyn Fn(String, &mut gpui::Window, &mut gpui::App)>,
    pub on_cycle_comment_filter: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
    pub on_add_comment: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
    pub on_toggle_comment_resolved: Rc<dyn Fn(String, &mut gpui::Window, &mut gpui::App)>,
    pub on_jump_to_line: Rc<dyn Fn(usize, &mut gpui::Window, &mut gpui::App)>,
    pub on_fix_all_ai: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
    pub on_fix_one_ai: Rc<dyn Fn(DiagnosticItem, &mut gpui::Window, &mut gpui::App)>,
}

#[allow(clippy::too_many_arguments)]
pub fn render_tools_panel(
    active_tab: ToolsTab,
    stats: &DocumentStats,
    versions: &[VersionSnapshot],
    comments: &[CommentItem],
    comment_filter: CommentFilter,
    comment_search_input: &Entity<TextInput>,
    comment_draft_input: &Entity<TextInput>,
    show_add_comment: bool,
    diagnostics: &[DiagnosticItem],
    scroller: SmoothScrollHandle,
    actions: ToolsPanelActions,
) -> Div {
    let on_select_tab = actions.on_select_tab;
    let tab_items = [
        (ToolsTab::ProjectInfo, "Project Info"),
        (ToolsTab::Versions, "Versions"),
        (ToolsTab::Comments, "Comments"),
        (ToolsTab::Logs, "Logs"),
    ];

    let body: Div = match active_tab {
        ToolsTab::ProjectInfo => render_project_info(stats),
        ToolsTab::Versions => render_versions(
            versions,
            actions.on_create_snapshot,
            actions.on_restore_snapshot,
        ),
        ToolsTab::Comments => render_comments(
            comments,
            comment_filter,
            comment_search_input,
            comment_draft_input,
            show_add_comment,
            actions.on_cycle_comment_filter,
            actions.on_add_comment,
            actions.on_toggle_comment_resolved,
            actions.on_jump_to_line,
        ),
        ToolsTab::Logs => render_logs(
            diagnostics,
            actions.on_jump_to_line,
            actions.on_fix_all_ai,
            actions.on_fix_one_ai,
        ),
    };

    div()
        .flex()
        .flex_col()
        .size_full()
        .bg(color(BG_APP))
        .rounded(px(16.0))
        .border_1()
        .border_color(color(BORDER_DIVIDER))
        .overflow_hidden()
        // Tab bar
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(14.0))
                .h(px(56.0))
                .pl(px(16.0))
                .pr(px(126.0))
                .border_b_1()
                .border_color(color(BORDER_DIVIDER))
                .children(tab_items.into_iter().enumerate().map(|(idx, (tab, label))| {
                    let is_active = tab == active_tab;
                    let cb = on_select_tab.clone();
                    div()
                        .id(("tools-tab", idx))
                        .relative()
                        .h_full()
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                            cb(tab, w, cx);
                        })
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(if is_active {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .text_color(if is_active {
                                    color(TEXT_PRIMARY)
                                } else {
                                    color(TEXT_TERTIARY)
                                })
                                .child(label),
                        )
                        .when(is_active, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .bottom_0()
                                    .left_0()
                                    .right_0()
                                    .h(px(2.0))
                                    .bg(color(TEXT_PRIMARY)),
                            )
                        })
                }))
                .child(
                    div()
                        .flex_1()
                        .h_full()
                        .window_control_area(WindowControlArea::Drag),
                ),
        )
        .child(
            smooth_scroll_y(
                "tools-body",
                scroller,
                div().child(anim::slide_up_fade(
                    ("tools-body-anim", active_tab as usize),
                    160,
                    8.0,
                    body,
                )),
            )
            .flex_1(),
        )
}

fn render_project_info(stats: &DocumentStats) -> Div {
    let cards: [(&str, usize); 8] = [
        ("Words", stats.words),
        ("Words in Text", stats.words_in_text),
        ("Words in Headers", stats.words_in_headers),
        ("Words outside text", stats.words_outside_text),
        ("Number of headers", stats.num_headers),
        ("Number of figures", stats.num_figures),
        ("Number of math inlines", stats.num_math_inlines),
        ("Number of math displayed", stats.num_math_displayed),
    ];

    let mut rows: Vec<Vec<(&str, usize)>> = Vec::new();
    for chunk in cards.chunks(3) {
        rows.push(chunk.to_vec());
    }

    div()
        .p(px(18.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .text_size(px(16.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(TEXT_PRIMARY))
                .child("Summary"),
        )
        .children(rows.into_iter().map(|row| {
            let missing = 3usize.saturating_sub(row.len());
            div()
                .flex()
                .flex_row()
                .gap(px(10.0))
                .children(row.into_iter().map(|(label, val)| {
                    div()
                        .flex_1()
                        .min_h(px(86.0))
                        .p(px(12.0))
                        .bg(color(BG_PANEL))
                        .border_1()
                        .border_color(color(BORDER_DIVIDER))
                        .rounded(px(12.0))
                        .flex()
                        .flex_col()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(color(TEXT_TERTIARY))
                                .child(label),
                        )
                        .child(
                            div()
                                .text_size(px(20.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(color(TEXT_PRIMARY))
                                .child(val.to_string()),
                        )
                }))
                .children((0..missing).map(|_| div().flex_1()))
        }))
}

fn render_versions(
    versions: &[VersionSnapshot],
    on_create_snapshot: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
    on_restore_snapshot: Rc<dyn Fn(String, &mut gpui::Window, &mut gpui::App)>,
) -> Div {
    let count = versions.len();
    let date_label = versions
        .first()
        .map(|v| v.created_at.format("%b %-d, %Y").to_string())
        .unwrap_or_else(|| "Today".to_string());

    div()
        .p(px(18.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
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
                                .text_size(px(16.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(color(TEXT_PRIMARY))
                                .child("Versions"),
                        )
                        .child(icon("info", 14.0, color(TEXT_TERTIARY))),
                )
                .child(
                    div()
                        .id("new-snapshot-btn")
                        .px(px(12.0))
                        .py(px(6.0))
                        .rounded(radius_pill())
                        .bg(color(BG_PANEL))
                        .border_1()
                        .border_color(color(N700))
                        .cursor_pointer()
                        .hover(|s| s.bg(color(N700)))
                        .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                            on_create_snapshot(w, cx);
                        })
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color(TEXT_PRIMARY))
                        .child("+ Snapshot"),
                ),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(color(TEXT_TERTIARY))
                .child(date_label),
        )
        .children(versions.iter().enumerate().map(|(idx, v)| {
            let vid = v.id.clone();
            let restore_cb = on_restore_snapshot.clone();
            div()
                .p(px(12.0))
                .bg(color(BG_PANEL))
                .border_1()
                .border_color(color(BORDER_DIVIDER))
                .rounded(px(12.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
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
                                        .px(px(6.0))
                                        .py(px(2.0))
                                        .rounded(px(6.0))
                                        .bg(color(N700))
                                        .text_size(px(11.0))
                                        .text_color(color(TEXT_SECONDARY))
                                        .child(format!("v{}", v.number)),
                                )
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(color(TEXT_PRIMARY))
                                        .child(v.label.clone()),
                                ),
                        )
                        .child(
                            div()
                                .id(("restore-ver", idx))
                                .px(px(10.0))
                                .py(px(4.0))
                                .rounded(radius_pill())
                                .bg(color(N700))
                                .cursor_pointer()
                                .hover(|s| s.bg(color(N600)))
                                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                    restore_cb(vid.clone(), w, cx);
                                })
                                .text_size(px(11.5))
                                .text_color(color(TEXT_PRIMARY))
                                .child("Restore"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(color(TEXT_TERTIARY))
                                .child(format_relative_long(v.created_at)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .size(px(18.0))
                                        .rounded(radius_pill())
                                        .bg(color(AVATAR_RED))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(10.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(color(N50))
                                        .child("Y"),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(color(TEXT_SECONDARY))
                                        .child(v.author.clone()),
                                ),
                        ),
                )
        }))
        .child(
            div()
                .pt(px(8.0))
                .text_size(px(12.0))
                .text_color(color(TEXT_TERTIARY))
                .child(format!("Showing {count} of {count} versions")),
        )
}

#[allow(clippy::too_many_arguments)]
fn render_comments(
    comments: &[CommentItem],
    filter: CommentFilter,
    search_input: &Entity<TextInput>,
    draft_input: &Entity<TextInput>,
    show_add_comment: bool,
    on_cycle_filter: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
    on_add_comment: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
    on_toggle_resolved: Rc<dyn Fn(String, &mut gpui::Window, &mut gpui::App)>,
    on_jump_to_line: Rc<dyn Fn(usize, &mut gpui::Window, &mut gpui::App)>,
) -> Div {
    let _ = show_add_comment;
    div()
        .p(px(18.0))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .id("comments-filter-btn")
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                            on_cycle_filter(w, cx);
                        })
                        .child(
                            div()
                                .text_size(px(15.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(color(TEXT_PRIMARY))
                                .child(filter.label()),
                        )
                        .child(icon("chevron_down", 14.0, color(TEXT_SECONDARY))),
                )
                .child(
                    div()
                        .id("add-comment-btn")
                        .px(px(12.0))
                        .py(px(5.0))
                        .rounded(radius_pill())
                        .bg(color(BG_PANEL))
                        .border_1()
                        .border_color(color(N700))
                        .cursor_pointer()
                        .hover(|s| s.bg(color(N700)))
                        .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                            on_add_comment(w, cx);
                        })
                        .text_size(px(12.0))
                        .text_color(color(TEXT_PRIMARY))
                        .child("+ Add"),
                ),
        )
        // Search pill input
        .child(
            div()
                .h(px(36.0))
                .px(px(12.0))
                .rounded(radius_pill())
                .bg(color(BG_PANEL))
                .border_1()
                .border_color(color(BORDER_INPUT))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(icon("search", 14.0, color(TEXT_TERTIARY)))
                .child(div().flex_1().child(search_input.clone())),
        )
        // Quick comment composer on current line
        .child(
            div()
                .p(px(10.0))
                .rounded(px(12.0))
                .bg(color(BG_PANEL))
                .border_1()
                .border_color(color(BORDER_DIVIDER))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(div().flex_1().child(draft_input.clone())),
        )
        .when(comments.is_empty(), |d| {
            d.child(
                div()
                    .py(px(28.0))
                    .flex()
                    .justify_center()
                    .text_size(px(12.5))
                    .text_color(color(TEXT_TERTIARY))
                    .child("No comments yet. Type above and press Enter to add one."),
            )
        })
        .children(comments.iter().enumerate().map(|(idx, c)| {
            let cid = c.id.clone();
            let line_no = c.line;
            let toggle_cb = on_toggle_resolved.clone();
            let jump_cb = on_jump_to_line.clone();
            div()
                .p(px(12.0))
                .bg(color(BG_PANEL))
                .border_1()
                .border_color(color(BORDER_DIVIDER))
                .rounded(px(12.0))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .id(("comment-jump", idx))
                                .cursor_pointer()
                                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                    jump_cb(line_no, w, cx);
                                })
                                .text_size(px(11.5))
                                .text_color(color(TEXT_TERTIARY))
                                .child(format!("{}:{}", c.file, c.line)),
                        )
                        .child(
                            div()
                                .id(("comment-resolve", idx))
                                .px(px(8.0))
                                .py(px(2.0))
                                .rounded(radius_pill())
                                .bg(color(N700))
                                .cursor_pointer()
                                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                    toggle_cb(cid.clone(), w, cx);
                                })
                                .text_size(px(11.0))
                                .text_color(color(TEXT_SECONDARY))
                                .child(if c.resolved { "Reopen" } else { "Resolve" }),
                        ),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(color(TEXT_PRIMARY))
                        .child(c.body.clone()),
                )
        }))
}

fn render_logs(
    diagnostics: &[DiagnosticItem],
    on_jump_to_line: Rc<dyn Fn(usize, &mut gpui::Window, &mut gpui::App)>,
    on_fix_all_ai: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
    on_fix_one_ai: Rc<dyn Fn(DiagnosticItem, &mut gpui::Window, &mut gpui::App)>,
) -> Div {
    div()
        .p(px(18.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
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
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(15.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(color(TEXT_PRIMARY))
                                .child("Warnings and Errors"),
                        )
                        .child(icon("chevron_down", 14.0, color(TEXT_SECONDARY))),
                )
                .child(
                    div()
                        .id("fix-all-ai-btn")
                        .px(px(12.0))
                        .py(px(6.0))
                        .rounded(radius_pill())
                        .bg(color(N800))
                        .border_1()
                        .border_color(color(N700))
                        .cursor_pointer()
                        .hover(|s| s.bg(color(N700)))
                        .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                            on_fix_all_ai(w, cx);
                        })
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color(TEXT_PRIMARY))
                        .child("Fix all with AI"),
                ),
        )
        .when(diagnostics.is_empty(), |d| {
            d.child(
                div()
                    .p(px(14.0))
                    .rounded(px(12.0))
                    .bg(color(BG_PANEL))
                    .border_1()
                    .border_color(color(BORDER_DIVIDER))
                    .text_size(px(13.0))
                    .text_color(color(TEXT_SECONDARY))
                    .child("No warnings or errors detected."),
            )
        })
        .children(diagnostics.iter().enumerate().map(|(idx, diag)| {
            let line_no = diag.line;
            let diag_clone = diag.clone();
            let jump_cb = on_jump_to_line.clone();
            let fix_cb = on_fix_one_ai.clone();
            let (icon_name, icon_col) = match diag.severity {
                DiagnosticSeverity::Warning => ("warning", color(ACCENT_WARNING)),
                DiagnosticSeverity::Error => ("error", color(ACCENT_ERROR)),
            };
            div()
                .p(px(14.0))
                .rounded(px(14.0))
                .bg(color(BG_PANEL))
                .border_1()
                .border_color(color(BORDER_DIVIDER))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_row()
                        .items_start()
                        .gap(px(10.0))
                        .child(div().pt(px(2.0)).child(icon(icon_name, 16.0, icon_col)))
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(color(TEXT_PRIMARY))
                                        .child(diag.message.clone()),
                                )
                                .child(
                                    div()
                                        .id(("diag-jump", idx))
                                        .cursor_pointer()
                                        .hover(|s| s.text_color(color(TEXT_PRIMARY)))
                                        .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                            jump_cb(line_no, w, cx);
                                        })
                                        .text_size(px(12.0))
                                        .text_color(color(TEXT_TERTIARY))
                                        .child(format!("{}:{}", diag.file, diag.line)),
                                ),
                        ),
                )
                .child(
                    div()
                        .id(("fix-one-ai", idx))
                        .px(px(12.0))
                        .py(px(6.0))
                        .rounded(radius_pill())
                        .bg(color(N700))
                        .cursor_pointer()
                        .hover(|s| s.bg(color_alpha(0xffffff28)))
                        .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                            fix_cb(diag_clone.clone(), w, cx);
                        })
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color(TEXT_PRIMARY))
                        .child("Fix with AI"),
                )
        }))
}
