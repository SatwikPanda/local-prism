use std::rc::Rc;

use gpui::{
    AnyElement, Context, Div, Focusable, FontWeight, MouseButton, WindowControlArea, div, img,
    prelude::*, px,
};

use crate::ui::anim;
use crate::app::{
    ActiveMenu, ActiveModal, MIN_EDITOR_WIDTH, MIN_RIGHT_PANE_WIDTH, PendingAiDiff, PrismApp,
    SplitterKind, WorkspaceState, clamp_right_pane_width,
};
use crate::ui::assets::icon;
use crate::components::ai_dock::{AiDockActions, ChatTabActions, render_chat_tab_view, render_floating_ai_dock};
use crate::components::pdf_preview::{
    PdfPreviewActions, PdfPreviewViewState, PreviewInlineEditView, render_pdf_preview,
};
use crate::components::settings_panel::SettingsTab;
use crate::components::tools_panel::{ToolsPanelActions, render_tools_panel};
use crate::latex::diff::DiffLineKind;
use crate::models::{
    OpenTab, PageSize, PreviewLayout, SidebarTab, TexEngine, ZoomLevel, is_image_file,
};
use crate::ui::smooth_scroll::{SmoothScrollHandle, smooth_scroll_y};
use crate::ui::theme::{
    ACCENT_SUCCESS, ACCENT_WARNING, BG_ACTIVE, BG_APP, BG_CODE, BG_HOVER, BG_PANEL, BORDER_CODE,
    BORDER_DIVIDER, BORDER_INPUT, FONT_MONO, N50, N150, N700, N800, N900, TEXT_PRIMARY,
    TEXT_SECONDARY, TEXT_TERTIARY, TOOLS_BG, TOOLS_BG_HOVER, TOOLS_TEXT, active_tab_shadow, color,
    color_alpha, menu_shadow, radius_pill,
};
use crate::views::dashboard::menu_row;

pub fn render_workspace(
    app: &PrismApp,
    ws: &WorkspaceState,
    window_width: f32,
    cx: &mut Context<PrismApp>,
) -> Div {
    let project_dir = app.storage.project_dir(&ws.project.summary.id);
    let active_tab_item = ws.open_tabs.get(ws.active_tab).cloned();
    let is_chat_tab = matches!(active_tab_item, Some(OpenTab::Chat(_)));
    let active_image_file = match &active_tab_item {
        Some(OpenTab::File(f)) if is_image_file(f) => Some(f.clone()),
        _ => None,
    };

    let app_entity = cx.entity().clone();
    let right_pane_width = clamp_right_pane_width(
        ws.right_pane_width,
        window_width,
        ws.sidebar_open,
        ws.sidebar_width,
    );

    div()
        .size_full()
        .bg(color(BG_APP))
        .p(px(8.0))
        .flex()
        .flex_row()
        // 1. Left Sidebar
        .when(ws.sidebar_open && !ws.preview_fullscreen, |d| {
            d.child(render_left_sidebar(app, ws, cx)).child(
                div()
                    .id("left-splitter")
                    .w(px(8.0))
                    .h_full()
                    .cursor_col_resize()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            if let crate::app::AppScreen::Workspace(w) = &mut this.screen {
                                w.dragging_splitter = Some(SplitterKind::Left);
                            }
                            cx.notify();
                        }),
                    ),
            )
        })
        // 2. Center Pane (Editor / Image Viewer / Chat Tab)
        .when(!ws.preview_fullscreen, |d| {
            d.child(
                div()
                    .flex_1()
                    .min_w(px(MIN_EDITOR_WIDTH))
                    .h_full()
                    .bg(color(BG_CODE))
                    .rounded(px(16.0))
                    .border_1()
                    .border_color(color(BORDER_CODE))
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    // Center Top Tab Bar
                    .child(render_editor_tab_bar(ws, cx))
                    // Center Body
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .w_full()
                            .overflow_hidden()
                            .child(if let Some(chat_id) = match &active_tab_item {
                                Some(OpenTab::Chat(id)) => Some(id.clone()),
                                _ => None,
                            } {
                                let msgs = ws
                                    .project
                                    .meta
                                    .chats
                                    .iter()
                                    .find(|c| c.id == chat_id)
                                    .map(|c| c.messages.clone())
                                    .unwrap_or_default();
                                let is_loading =
                                    ws.ai_pending_chat_id.as_deref() == Some(chat_id.as_str());
                                let model_badge = app.settings.active_model_label();
                                let cid1 = chat_id.clone();
                                let cid2 = chat_id.clone();
                                let e1 = app_entity.clone();
                                let e2 = app_entity.clone();
                                let e3 = app_entity.clone();
                                let e4 = app_entity.clone();
                                render_chat_tab_view(
                                    &msgs,
                                    &ws.chat_tab_input,
                                    &model_badge,
                                    app.ai_configured,
                                    is_loading,
                                    app.smooth_scrolls.get("chat-messages-scroll"),
                                    ChatTabActions {
                                        on_review_paper: Rc::new(move |_, cx| {
                                            let cid = cid1.clone();
                                            e1.update(cx, |this, cx| {
                                                this.send_chat_message(
                                                    &cid,
                                                    "Review this LaTeX paper for clarity, structure, mathematical notation, and LaTeX issues, and suggest concrete improvements.",
                                                    cx,
                                                );
                                            });
                                        }),
                                        on_submit: Rc::new(move |_, cx| {
                                            let cid = cid2.clone();
                                            e2.update(cx, |this, cx| {
                                                this.submit_active_chat_tab(&cid, cx);
                                            });
                                        }),
                                        on_attach: Rc::new(move |_, cx| {
                                            e3.update(cx, |this, cx| {
                                                this.show_toast(
                                                    "Open any project .tex file in a tab to include it as AI context",
                                                    cx,
                                                );
                                            });
                                        }),
                                        on_open_ai_settings: Rc::new(move |w, cx| {
                                            e4.update(cx, |this, cx| {
                                                this.open_settings(SettingsTab::Models, w, cx);
                                            });
                                        }),
                                    },
                                    cx,
                                )
                            } else if let Some(img_name) = active_image_file {
                                let full_path = project_dir.join(&img_name);
                                div()
                                    .size_full()
                                    .bg(color(BG_CODE))
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .justify_center()
                                    .gap(px(12.0))
                                    .p(px(24.0))
                                    .when(full_path.exists(), |d| {
                                        d.child(
                                            div()
                                                .max_w(px(520.0))
                                                .max_h(px(520.0))
                                                .rounded(px(12.0))
                                                .overflow_hidden()
                                                .border_1()
                                                .border_color(color(BORDER_DIVIDER))
                                                .child(img(full_path).size(px(420.0))),
                                        )
                                    })
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .text_color(color(TEXT_TERTIARY))
                                            .child(img_name),
                                    )
                            } else if let Some(diff) = ws.pending_ai_diff.as_ref().filter(|d| {
                                matches!(&active_tab_item, Some(OpenTab::File(f)) if f == &d.file_name)
                            }) {
                                render_inline_diff_view(
                                    diff,
                                    app.smooth_scrolls.get("ai-diff-scroll"),
                                    cx,
                                )
                            } else {
                                div().size_full().child(ws.editor.clone())
                            })
                            // Floating Bottom AI Dock (shown on code/file tabs, not chat tabs)
                            .when(!is_chat_tab, |d| {
                                let model_badge = app.settings.active_model_label();
                                let dock_wrap = div()
                                    .absolute()
                                    .left(px(16.0))
                                    .right(px(16.0))
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(8.0))
                                    .when_some(ws.pending_ai_diff.as_ref(), |col, diff| {
                                        col.child(render_floating_diff_action_bar(diff, cx))
                                    })
                                    .when(ws.pending_ai_diff.is_none() && ws.ai_dock_busy, |col| {
                                        col.child(
                                            div()
                                                .px(px(12.0))
                                                .py(px(6.0))
                                                .rounded(radius_pill())
                                                .bg(color(BG_APP))
                                                .border_1()
                                                .border_color(color(BORDER_DIVIDER))
                                                .occlude()
                                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                    cx.stop_propagation();
                                                })
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(8.0))
                                                .child(icon("sparkles", 13.0, color(TEXT_SECONDARY)))
                                                .child(
                                                    div()
                                                        .text_size(px(12.0))
                                                        .text_color(color(TEXT_SECONDARY))
                                                        .child("Generating LaTeX changes..."),
                                                ),
                                        )
                                    })
                                    .when(ws.pending_ai_diff.is_none() && !ws.ai_dock_busy, |col| {
                                        col.when_some(ws.ai_dock_status.as_ref(), |c, msg| {
                                            c.child(render_floating_status_card(msg, cx))
                                        })
                                    })
                                    .child(render_floating_ai_dock(
                                        &ws.dock_input,
                                        &model_badge,
                                        app.ai_configured,
                                        ws.ai_dock_busy,
                                        AiDockActions {
                                            on_submit_prompt: {
                                                let e = app_entity.clone();
                                                Rc::new(move |w, cx| {
                                                    e.update(cx, |this, cx| {
                                                        this.submit_dock_prompt(w, cx);
                                                    });
                                                })
                                            },
                                            on_attach: {
                                                let e = app_entity.clone();
                                                Rc::new(move |_, cx| {
                                                    e.update(cx, |this, cx| {
                                                        this.show_toast(
                                                            "Active .tex file & diagnostics are included automatically when enabled in Settings",
                                                            cx,
                                                        );
                                                    });
                                                })
                                            },
                                            on_open_ai_settings: {
                                                let e = app_entity.clone();
                                                Rc::new(move |w, cx| {
                                                    e.update(cx, |this, cx| {
                                                        this.open_settings(SettingsTab::Models, w, cx);
                                                    });
                                                })
                                            },
                                        },
                                        cx,
                                    ));
                                d.child(anim::slide_from_bottom_abs(
                                    "ws-ai-dock-anim",
                                    220,
                                    12.0,
                                    14.0,
                                    dock_wrap,
                                ))
                            }),
                    ),
            )
        })
        // Right Splitter
        .when(!ws.preview_fullscreen, |d| {
            d.child(
                div()
                    .id("right-splitter")
                    .w(px(8.0))
                    .h_full()
                    .cursor_col_resize()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            if let crate::app::AppScreen::Workspace(w) = &mut this.screen {
                                w.dragging_splitter = Some(SplitterKind::Right);
                            }
                            cx.notify();
                        }),
                    ),
            )
        })
        // 3. Right Pane (PDF Preview OR Tools Panel)
        .child(anim::fade_in(
            (
                "ws-right-pane-anim",
                (ws.tools_open as usize) * 2 + (ws.preview_fullscreen as usize),
            ),
            180,
            div()
                .when(ws.preview_fullscreen, |d| {
                    d.flex_1().min_w(px(MIN_RIGHT_PANE_WIDTH))
                })
                .when(!ws.preview_fullscreen, |d| {
                    d.w(px(right_pane_width))
                        .min_w(px(MIN_RIGHT_PANE_WIDTH))
                        .flex_shrink_0()
                })
                .h_full()
                .child(if ws.tools_open && !ws.preview_fullscreen {
                    let filter = ws.comment_filter;
                    let q = ws
                        .comment_search_input
                        .read(cx)
                        .text()
                        .trim()
                        .to_ascii_lowercase();
                    let filtered_comments: Vec<_> = ws
                        .project
                        .meta
                        .comments
                        .iter()
                        .filter(|c| match filter {
                            crate::models::CommentFilter::All => true,
                            crate::models::CommentFilter::Open => !c.resolved,
                            crate::models::CommentFilter::Resolved => c.resolved,
                        })
                        .filter(|c| {
                            q.is_empty()
                                || c.body.to_ascii_lowercase().contains(&q)
                                || c.file.to_ascii_lowercase().contains(&q)
                        })
                        .cloned()
                        .collect();

                    render_tools_panel(
                        ws.tools_tab,
                        &ws.stats,
                        &ws.project.meta.versions,
                        &filtered_comments,
                        ws.comment_filter,
                        &ws.comment_search_input,
                        &ws.comment_draft_input,
                        true,
                        &ws.compile_result.diagnostics,
                        app.smooth_scrolls.get("tools-body"),
                        ToolsPanelActions {
                            on_select_tab: {
                                let e = app_entity.clone();
                                Rc::new(move |tab, _, cx| {
                                    e.update(cx, |this, cx| {
                                        if let crate::app::AppScreen::Workspace(w) = &mut this.screen {
                                            w.tools_tab = tab;
                                        }
                                        cx.notify();
                                    });
                                })
                            },
                            on_create_snapshot: {
                                let e = app_entity.clone();
                                Rc::new(move |_, cx| {
                                    e.update(cx, |this, cx| this.create_workspace_snapshot(cx));
                                })
                            },
                            on_restore_snapshot: {
                                let e = app_entity.clone();
                                Rc::new(move |vid, window, cx| {
                                    e.update(cx, |this, cx| {
                                        this.restore_workspace_snapshot(&vid, window, cx);
                                    });
                                })
                            },
                            on_cycle_comment_filter: {
                                let e = app_entity.clone();
                                Rc::new(move |_, cx| {
                                    e.update(cx, |this, cx| {
                                        if let crate::app::AppScreen::Workspace(w) = &mut this.screen {
                                            w.comment_filter = match w.comment_filter {
                                                crate::models::CommentFilter::All => {
                                                    crate::models::CommentFilter::Open
                                                }
                                                crate::models::CommentFilter::Open => {
                                                    crate::models::CommentFilter::Resolved
                                                }
                                                crate::models::CommentFilter::Resolved => {
                                                    crate::models::CommentFilter::All
                                                }
                                            };
                                        }
                                        cx.notify();
                                    });
                                })
                            },
                            on_add_comment: {
                                let e = app_entity.clone();
                                Rc::new(move |_, cx| {
                                    e.update(cx, |this, cx| this.add_workspace_comment(cx));
                                })
                            },
                            on_toggle_comment_resolved: {
                                let e = app_entity.clone();
                                Rc::new(move |cid, _, cx| {
                                    e.update(cx, |this, cx| {
                                        this.toggle_comment_resolved(&cid, cx);
                                    });
                                })
                            },
                            on_jump_to_line: {
                                let e = app_entity.clone();
                                Rc::new(move |line, window, cx| {
                                    e.update(cx, |this, cx| {
                                        this.jump_editor_to_line(line, window, cx);
                                    });
                                })
                            },
                            on_fix_all_ai: {
                                let e = app_entity.clone();
                                Rc::new(move |window, cx| {
                                    e.update(cx, |this, cx| this.trigger_ai_fix_all(window, cx));
                                })
                            },
                            on_fix_one_ai: {
                                let e = app_entity.clone();
                                Rc::new(move |diag, window, cx| {
                                    e.update(cx, |this, cx| {
                                        this.trigger_ai_fix_one(&diag, window, cx);
                                    });
                                })
                            },
                        },
                    )
                } else {
                    let preview_pane_width = if ws.preview_fullscreen {
                        (window_width - 16.0).max(MIN_RIGHT_PANE_WIDTH)
                    } else {
                        right_pane_width
                    };
                    let search_q = ws.pdf_search_input.read(cx).text().to_string();
                    let (desired_zoom_key, _) = ws.compute_preview_zoom_key(window_width, cx);
                    let rendered_snapshot = ws
                        .preview_render_cache
                        .find_best_for_display(&desired_zoom_key);
                    render_pdf_preview(
                        &project_dir,
                        &ws.compile_result,
                        PdfPreviewViewState {
                            zoom: ws.zoom,
                            rotation_deg: ws.rotation_deg,
                            current_page: ws.current_page,
                            highlighted_heading: ws.highlighted_heading.as_deref(),
                            pane_width: preview_pane_width,
                            preview_fullscreen: ws.preview_fullscreen,
                            page_size: ws.page_size,
                            preview_layout: ws.preview_layout,
                            cached_pages: &ws.cached_pages,
                            search_open: ws.pdf_search_open,
                            search_input: &ws.pdf_search_input,
                            search_query: &search_q,
                            search_match_idx: ws.pdf_search_match_idx,
                            cached_total_matches: Some(if ws.pdf_search_open {
                                ws.cached_search_matches
                            } else {
                                0
                            }),
                            blur_config: ws.preview_blur_config,
                            blur_cache: &ws.preview_blur_cache,
                            rendered_snapshot,
                            scroll_x: ws.pdf_scroll_x,
                            scroll_y: ws.pdf_scroll_y,
                            viewport_size: ws.pdf_viewport_size.clone(),
                            page_placements: ws.pdf_page_placements.clone(),
                            selection_highlights: ws
                                .pdf_selection_rects
                                .as_ref()
                                .map(|(p, r)| (*p, r.as_slice()))
                                .or_else(|| {
                                    ws.active_preview_edit
                                        .as_ref()
                                        .map(|e| (e.page_idx, e.selection_rects_logical.as_slice()))
                                }),
                            inline_edit: ws.active_preview_edit.as_ref().map(|e| {
                                PreviewInlineEditView {
                                    page_idx: e.page_idx,
                                    anchor_rect_logical: e.anchor_rect_logical,
                                    input: &ws.preview_edit_input,
                                }
                            }),
                        },
                        PdfPreviewActions {
                            on_toggle_page_style_menu: {
                                let e = app_entity.clone();
                                Rc::new(move |_, cx| {
                                    e.update(cx, |this, cx| {
                                        this.toggle_menu(ActiveMenu::PageStyleOptions, cx);
                                    });
                                })
                            },
                            on_toggle_fullscreen: {
                                let e = app_entity.clone();
                                Rc::new(move |_, cx| {
                                    e.update(cx, |this, cx| {
                                        if let crate::app::AppScreen::Workspace(w) = &mut this.screen
                                        {
                                            w.preview_fullscreen = !w.preview_fullscreen;
                                        }
                                        cx.notify();
                                    });
                                })
                            },
                            on_refresh_pdf: {
                                let e = app_entity.clone();
                                Rc::new(move |window, cx| {
                                    e.update(cx, |this, cx| this.refresh_pdf_preview(window, cx));
                                })
                            },
                            on_download_pdf: {
                                let e = app_entity.clone();
                                Rc::new(move |_, cx| {
                                    e.update(cx, |this, cx| this.download_current_pdf(cx));
                                })
                            },
                            on_toggle_more_menu: {
                                let e = app_entity.clone();
                                Rc::new(move |_, cx| {
                                    e.update(cx, |this, cx| {
                                        this.toggle_menu(ActiveMenu::PreviewMoreOptions, cx);
                                    });
                                })
                            },
                            on_rotate_ccw: {
                                let e = app_entity.clone();
                                Rc::new(move |_, cx| {
                                    e.update(cx, |this, cx| {
                                        if let crate::app::AppScreen::Workspace(w) = &mut this.screen
                                        {
                                            w.rotation_deg = (w.rotation_deg + 270) % 360;
                                        }
                                        cx.notify();
                                    });
                                })
                            },
                            on_rotate_cw: {
                                let e = app_entity.clone();
                                Rc::new(move |_, cx| {
                                    e.update(cx, |this, cx| {
                                        if let crate::app::AppScreen::Workspace(w) = &mut this.screen
                                        {
                                            w.rotation_deg = (w.rotation_deg + 90) % 360;
                                        }
                                        cx.notify();
                                    });
                                })
                            },
                            on_zoom_out: {
                                let e = app_entity.clone();
                                Rc::new(move |_, cx| {
                                    e.update(cx, |this, cx| {
                                        if let crate::app::AppScreen::Workspace(w) = &mut this.screen
                                        {
                                            w.zoom = zoom_step(w.zoom, false);
                                        }
                                        cx.notify();
                                    });
                                })
                            },
                            on_zoom_reset: {
                                let e = app_entity.clone();
                                Rc::new(move |_, cx| {
                                    e.update(cx, |this, cx| {
                                        if let crate::app::AppScreen::Workspace(w) = &mut this.screen
                                        {
                                            w.zoom = ZoomLevel::Fit;
                                        }
                                        cx.notify();
                                    });
                                })
                            },
                            on_zoom_in: {
                                let e = app_entity.clone();
                                Rc::new(move |_, cx| {
                                    e.update(cx, |this, cx| {
                                        if let crate::app::AppScreen::Workspace(w) = &mut this.screen
                                        {
                                            w.zoom = zoom_step(w.zoom, true);
                                        }
                                        cx.notify();
                                    });
                                })
                            },
                            on_toggle_search: {
                                let e = app_entity.clone();
                                Rc::new(move |window, cx| {
                                    e.update(cx, |this, cx| {
                                        if let crate::app::AppScreen::Workspace(w) = &mut this.screen
                                        {
                                            w.pdf_search_open = !w.pdf_search_open;
                                            if w.pdf_search_open {
                                                window.focus(&w.pdf_search_input.focus_handle(cx));
                                            }
                                        }
                                        cx.notify();
                                    });
                                })
                            },
                            on_search_prev: {
                                let e = app_entity.clone();
                                Rc::new(move |_, cx| {
                                    e.update(cx, |this, cx| {
                                        let total = match &mut this.screen {
                                            crate::app::AppScreen::Workspace(w) => {
                                                w.ensure_preview_caches(cx);
                                                w.cached_search_matches
                                            }
                                            _ => 0,
                                        };
                                        if let crate::app::AppScreen::Workspace(w) = &mut this.screen
                                            && total > 0
                                        {
                                            let cur = w.pdf_search_match_idx % total;
                                            w.pdf_search_match_idx = (cur + total - 1) % total;
                                        }
                                        cx.notify();
                                    });
                                })
                            },
                            on_search_next: {
                                let e = app_entity.clone();
                                Rc::new(move |_, cx| {
                                    e.update(cx, |this, cx| {
                                        let total = match &mut this.screen {
                                            crate::app::AppScreen::Workspace(w) => {
                                                w.ensure_preview_caches(cx);
                                                w.cached_search_matches
                                            }
                                            _ => 0,
                                        };
                                        if let crate::app::AppScreen::Workspace(w) = &mut this.screen
                                            && total > 0
                                        {
                                            w.pdf_search_match_idx =
                                                (w.pdf_search_match_idx + 1) % total;
                                        }
                                        cx.notify();
                                    });
                                })
                            },
                            on_search_close: {
                                let e = app_entity.clone();
                                Rc::new(move |_, cx| {
                                    e.update(cx, |this, cx| {
                                        if let crate::app::AppScreen::Workspace(w) = &mut this.screen
                                        {
                                            w.pdf_search_open = false;
                                        }
                                        cx.notify();
                                    });
                                })
                            },
                            on_prev_page: {
                                let e = app_entity.clone();
                                Rc::new(move |window, cx| {
                                    e.update(cx, |this, cx| {
                                        this.step_preview_page(-1, window, cx);
                                    });
                                })
                            },
                            on_next_page: {
                                let e = app_entity.clone();
                                Rc::new(move |window, cx| {
                                    e.update(cx, |this, cx| {
                                        this.step_preview_page(1, window, cx);
                                    });
                                })
                            },
                            on_go_to_pdf: {
                                let e = app_entity.clone();
                                Rc::new(move |_, cx| {
                                    e.update(cx, |this, cx| this.sync_editor_to_pdf(cx));
                                })
                            },
                            on_scroll_wheel_preview: {
                                let e = app_entity.clone();
                                Rc::new(move |event, window, cx| {
                                    e.update(cx, |this, cx| {
                                        this.on_preview_scroll_wheel(event, window, cx);
                                    });
                                })
                            },
                            on_preview_page_mouse_down: {
                                let e = app_entity.clone();
                                Rc::new(move |page_idx, ev, window, cx| {
                                    e.update(cx, |this, cx| {
                                        this.on_preview_page_mouse_down(page_idx, ev, window, cx);
                                    });
                                })
                            },
                            on_commit_preview_edit: {
                                let e = app_entity.clone();
                                Rc::new(move |_, cx| {
                                    e.update(cx, |this, cx| this.commit_preview_edit(cx));
                                })
                            },
                            on_cancel_preview_edit: {
                                let e = app_entity.clone();
                                Rc::new(move |_, cx| {
                                    e.update(cx, |this, cx| this.cancel_preview_edit(cx));
                                })
                            },
                        },
                    )
                }),
        ))
}

fn render_left_sidebar(
    app: &PrismApp,
    ws: &WorkspaceState,
    cx: &mut Context<PrismApp>,
) -> AnyElement {
    let _ = app;
    let file_q = ws.file_search_input.read(cx).text().trim().to_ascii_lowercase();
    let active_file_name = match ws.open_tabs.get(ws.active_tab) {
        Some(OpenTab::File(f)) => Some(f.clone()),
        _ => None,
    };

    let sidebar_div = div()
        .h_full()
        .bg(color(BG_APP))
        .flex()
        .flex_col()
        .justify_between()
        .px(px(6.0))
        .py(px(4.0))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .overflow_hidden()
                // Top Row: Prism Logo (Back to Dashboard) + Sidebar collapse button
                .child(
                    div()
                        .h(px(36.0))
                        .px(px(6.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .id("ws-go-home")
                                .size(px(32.0))
                                .rounded(px(8.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(color(N800)))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.go_to_dashboard(cx);
                                    }),
                                )
                                .child(icon("prism_logo", 20.0, color(TEXT_PRIMARY))),
                        )
                        .child(
                            div()
                                .flex_1()
                                .h_full()
                                .window_control_area(WindowControlArea::Drag),
                        )
                        .child(
                            div()
                                .id("ws-collapse-sidebar")
                                .size(px(32.0))
                                .rounded(px(8.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(color(N800)))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        if let crate::app::AppScreen::Workspace(w) = &mut this.screen
                                        {
                                            w.sidebar_open = false;
                                        }
                                        cx.notify();
                                    }),
                                )
                                .child(icon("sidebar_toggle", 16.0, color(TEXT_SECONDARY))),
                        ),
                )
                // Project Selector Dropdown ("New Project ⌄")
                .child(
                    div()
                        .id("project-selector-btn")
                        .h(px(36.0))
                        .px(px(12.0))
                        .rounded(px(12.0))
                        .bg(color(BG_PANEL))
                        .border_1()
                        .border_color(color(BORDER_DIVIDER))
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .cursor_pointer()
                        .hover(|s| s.border_color(color(BORDER_INPUT)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.toggle_menu(ActiveMenu::ProjectMenu, cx);
                            }),
                        )
                        .child(
                            div()
                                .text_size(px(13.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(color(TEXT_PRIMARY))
                                .child(ws.project.summary.name.clone()),
                        )
                        .child(icon("chevron_down", 14.0, color(TEXT_SECONDARY))),
                )
                // Files / Chats Tabs + Search & + Icons
                .child(
                    div()
                        .h(px(36.0))
                        .px(px(6.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .border_b_1()
                        .border_color(color(BORDER_DIVIDER))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(16.0))
                                .h_full()
                                .child(
                                    div()
                                        .id("sidebar-tab-files")
                                        .relative()
                                        .h_full()
                                        .flex()
                                        .items_center()
                                        .cursor_pointer()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                if let crate::app::AppScreen::Workspace(w) =
                                                    &mut this.screen
                                                {
                                                    w.sidebar_tab = SidebarTab::Files;
                                                }
                                                cx.notify();
                                            }),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(13.0))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(if ws.sidebar_tab == SidebarTab::Files {
                                                    color(TEXT_PRIMARY)
                                                } else {
                                                    color(TEXT_TERTIARY)
                                                })
                                                .child("Files"),
                                        )
                                        .when(ws.sidebar_tab == SidebarTab::Files, |d| {
                                            d.child(
                                                div()
                                                    .absolute()
                                                    .bottom_0()
                                                    .left_0()
                                                    .right_0()
                                                    .h(px(2.0))
                                                    .bg(color(TEXT_PRIMARY)),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .id("sidebar-tab-chats")
                                        .relative()
                                        .h_full()
                                        .flex()
                                        .items_center()
                                        .cursor_pointer()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                if let crate::app::AppScreen::Workspace(w) =
                                                    &mut this.screen
                                                {
                                                    w.sidebar_tab = SidebarTab::Chats;
                                                }
                                                cx.notify();
                                            }),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(13.0))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(if ws.sidebar_tab == SidebarTab::Chats {
                                                    color(TEXT_PRIMARY)
                                                } else {
                                                    color(TEXT_TERTIARY)
                                                })
                                                .child("Chats"),
                                        )
                                        .when(ws.sidebar_tab == SidebarTab::Chats, |d| {
                                            d.child(
                                                div()
                                                    .absolute()
                                                    .bottom_0()
                                                    .left_0()
                                                    .right_0()
                                                    .h(px(2.0))
                                                    .bg(color(TEXT_PRIMARY)),
                                            )
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .id("sidebar-search-toggle")
                                        .size(px(28.0))
                                        .rounded(px(8.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(color(N800)))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, window, cx| {
                                                if let crate::app::AppScreen::Workspace(w) =
                                                    &mut this.screen
                                                {
                                                    w.file_search_open = !w.file_search_open;
                                                    if w.file_search_open {
                                                        window.focus(&w.file_search_input.focus_handle(cx));
                                                    }
                                                }
                                                cx.notify();
                                            }),
                                        )
                                        .child(icon("search", 14.0, color(TEXT_SECONDARY))),
                                )
                                .child(
                                    div()
                                        .id("sidebar-add-btn")
                                        .size(px(28.0))
                                        .rounded(px(8.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(color(N800)))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, window, cx| {
                                                let tab = match &this.screen {
                                                    crate::app::AppScreen::Workspace(w) => w.sidebar_tab,
                                                    _ => return,
                                                };
                                                if tab == SidebarTab::Chats {
                                                    this.open_new_chat_tab(window, cx);
                                                } else if let crate::app::AppScreen::Workspace(w) =
                                                    &mut this.screen
                                                {
                                                    w.new_file_open = !w.new_file_open;
                                                    if w.new_file_open {
                                                        window.focus(&w.new_file_input.focus_handle(cx));
                                                    }
                                                    cx.notify();
                                                }
                                            }),
                                        )
                                        .child(icon("plus", 14.0, color(TEXT_SECONDARY))),
                                ),
                        ),
                )
                // Optional File Search Input
                .when(ws.file_search_open, |d| {
                    d.child(anim::slide_down_fade(
                        "ws-file-search-anim",
                        150,
                        6.0,
                        div()
                            .h(px(34.0))
                            .px(px(10.0))
                            .rounded(px(10.0))
                            .bg(color(BG_PANEL))
                            .border_1()
                            .border_color(color(BORDER_INPUT))
                            .flex()
                            .items_center()
                            .child(ws.file_search_input.clone()),
                    ))
                })
                // Optional New File Inline Input
                .when(ws.new_file_open && ws.sidebar_tab == SidebarTab::Files, |d| {
                    d.child(anim::slide_down_fade(
                        "ws-new-file-anim",
                        150,
                        6.0,
                        div()
                            .h(px(34.0))
                            .px(px(10.0))
                            .rounded(px(10.0))
                            .bg(color(BG_PANEL))
                            .border_1()
                            .border_color(color(TEXT_SECONDARY))
                            .flex()
                            .items_center()
                            .child(ws.new_file_input.clone()),
                    ))
                })
                // Sidebar Body (Files Tree + Outline OR Chats List)
                .child(anim::fade_in(
                    ("ws-sidebar-tab-anim", ws.sidebar_tab as usize),
                    150,
                    match ws.sidebar_tab {
                    SidebarTab::Files => div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .justify_between()
                        .overflow_hidden()
                        .child(
                            smooth_scroll_y(
                                "file-tree-scroll",
                                app.smooth_scrolls.get("file-tree-scroll"),
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .children(
                                        ws.project
                                            .files
                                            .iter()
                                            .filter(|f| {
                                                file_q.is_empty()
                                                    || f.to_ascii_lowercase().contains(&file_q)
                                            })
                                            .enumerate()
                                            .map(|(idx, fname)| {
                                                let is_active =
                                                    active_file_name.as_deref() == Some(fname.as_str());
                                                let fname_open = fname.clone();
                                                div()
                                                    .id(("file-item", idx))
                                                    .h(px(34.0))
                                                    .px(px(12.0))
                                                    .rounded(px(10.0))
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .gap(px(8.0))
                                                    .cursor_pointer()
                                                    .when(is_active, |d| d.bg(color(BG_ACTIVE)))
                                                    .when(!is_active, |d| {
                                                        d.hover(|s| s.bg(color(BG_HOVER)))
                                                    })
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(move |this, _, window, cx| {
                                                            this.open_file_tab(
                                                                &fname_open,
                                                                window,
                                                                cx,
                                                            );
                                                        }),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(13.0))
                                                            .font_weight(if is_active {
                                                                FontWeight::MEDIUM
                                                            } else {
                                                                FontWeight::NORMAL
                                                            })
                                                            .text_color(if is_active {
                                                                color(TEXT_PRIMARY)
                                                            } else {
                                                                color(TEXT_SECONDARY)
                                                            })
                                                            .child(fname.clone()),
                                                    )
                                            }),
                                    ),
                            )
                            .flex_1(),
                        )
                        // Outline section pinned above footer
                        .child(
                            div()
                                .pt(px(8.0))
                                .border_t_1()
                                .border_color(color(BORDER_DIVIDER))
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .id("outline-toggle")
                                        .h(px(30.0))
                                        .px(px(6.0))
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(6.0))
                                        .cursor_pointer()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                if let crate::app::AppScreen::Workspace(w) =
                                                    &mut this.screen
                                                {
                                                    w.outline_open = !w.outline_open;
                                                }
                                                cx.notify();
                                            }),
                                        )
                                        .child(icon(
                                            if ws.outline_open {
                                                "chevron_down"
                                            } else {
                                                "chevron_right"
                                            },
                                            13.0,
                                            color(TEXT_SECONDARY),
                                        ))
                                        .child(
                                            div()
                                                .text_size(px(13.0))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(color(TEXT_PRIMARY))
                                                .child("Outline"),
                                        ),
                                )
                                .when(ws.outline_open, |d| {
                                    d.child(anim::slide_down_fade(
                                        "ws-outline-anim",
                                        160,
                                        6.0,
                                        div().child(
                                            smooth_scroll_y(
                                                "outline-list",
                                                app.smooth_scrolls.get("outline-list"),
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(2.0))
                                                    .children(ws.outline.iter().enumerate().map(
                                                        |(idx, entry)| {
                                                            let line = entry.line;
                                                            let indent =
                                                                px(16.0 + (entry.level as f32 - 1.0) * 10.0);
                                                            div()
                                                                .id(("outline-entry", idx))
                                                                .h(px(26.0))
                                                                .pl(indent)
                                                                .pr(px(8.0))
                                                                .rounded(px(6.0))
                                                                .flex()
                                                                .items_center()
                                                                .cursor_pointer()
                                                                .hover(|s| s.bg(color(BG_HOVER)))
                                                                .on_mouse_down(
                                                                    MouseButton::Left,
                                                                    cx.listener(move |this, _, window, cx| {
                                                                        this.jump_editor_to_line(
                                                                            line, window, cx,
                                                                        );
                                                                    }),
                                                                )
                                                                .text_size(px(12.0))
                                                                .text_color(color(TEXT_TERTIARY))
                                                                .child(entry.title.clone())
                                                        },
                                                    )),
                                            )
                                            .max_h(px(160.0)),
                                        ),
                                    ))
                                }),
                        ),
                    SidebarTab::Chats => div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .pt(px(6.0))
                        .child(
                            div()
                                .id("sidebar-new-chat-pill")
                                .h(px(38.0))
                                .rounded(radius_pill())
                                .bg(color(N50))
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_center()
                                .gap(px(8.0))
                                .cursor_pointer()
                                .hover(|s| s.bg(color(N150)))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        this.open_new_chat_tab(window, cx);
                                    }),
                                )
                                .child(icon("plus_circle", 15.0, color(N900)))
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(color(N900))
                                        .child("New chat"),
                                ),
                        )
                        .child(
                            smooth_scroll_y(
                                "chats-list-scroll",
                                app.smooth_scrolls.get("chats-list-scroll"),
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .children(ws.project.meta.chats.iter().enumerate().map(
                                        |(idx, thread)| {
                                            let tid = thread.id.clone();
                                            let is_active = matches!(
                                                ws.open_tabs.get(ws.active_tab),
                                                Some(OpenTab::Chat(id)) if id == &thread.id
                                            );
                                            div()
                                                .id(("chat-thread-row", idx))
                                                .h(px(34.0))
                                                .px(px(10.0))
                                                .rounded(px(10.0))
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(8.0))
                                                .cursor_pointer()
                                                .when(is_active, |d| d.bg(color(BG_ACTIVE)))
                                                .when(!is_active, |d| {
                                                    d.hover(|s| s.bg(color(BG_HOVER)))
                                                })
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _, window, cx| {
                                                        this.open_existing_chat_tab(
                                                            &tid, window, cx,
                                                        );
                                                    }),
                                                )
                                                .child(icon("chat_agent", 14.0, color(TEXT_SECONDARY)))
                                                .child(
                                                    div()
                                                        .text_size(px(12.5))
                                                        .text_color(color(TEXT_PRIMARY))
                                                        .child(thread.title.clone()),
                                                )
                                        },
                                    )),
                            )
                            .flex_1(),
                        ),
                })),
        )
        // Settings menu button in left sidebar
        .child(
            div()
                .id("ws-sidebar-settings-btn")
                .h(px(34.0))
                .px(px(8.0))
                .rounded(px(9.0))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .hover(|s| s.bg(color(BG_HOVER)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        cx.stop_propagation();
                        this.open_settings(SettingsTab::General, window, cx);
                    }),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(icon("settings", 14.0, color(TEXT_SECONDARY)))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(color(TEXT_PRIMARY))
                                .child("Settings"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(5.0))
                        .child(
                            div()
                                .size(px(6.0))
                                .rounded(radius_pill())
                                .bg(color(if app.ai_configured {
                                    ACCENT_SUCCESS
                                } else {
                                    ACCENT_WARNING
                                })),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(color(TEXT_TERTIARY))
                                .child(if app.ai_configured {
                                    app.settings.ai_provider.short_label()
                                } else {
                                    "Setup AI"
                                }),
                        ),
                ),
        )
        // Bottom Footer Bar (TeX engine badge + Duplicate pill button)
        .child(
            div()
                .h(px(38.0))
                .px(px(6.0))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(color(TEXT_TERTIARY))
                        .child(ws.project.summary.tex_engine.label()),
                )
                .child(
                    div()
                        .id("ws-duplicate-btn")
                        .h(px(28.0))
                        .px(px(12.0))
                        .rounded(radius_pill())
                        .bg(color(BG_PANEL))
                        .border_1()
                        .border_color(color(BORDER_DIVIDER))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(color(BG_ACTIVE)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| {
                                this.duplicate_current_project(window, cx);
                            }),
                        )
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color(TEXT_PRIMARY))
                        .child("Duplicate"),
                ),
        );
    anim::expand_width_fade("ws-sidebar-anim", 200, ws.sidebar_width, sidebar_div)
}

fn render_editor_tab_bar(ws: &WorkspaceState, cx: &mut Context<PrismApp>) -> Div {
    div()
        .h(px(56.0))
        .px(px(12.0))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        // Left: optional expand sidebar + `+` New chat tab + open tabs
        .child(
            div()
                .flex_1()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .overflow_hidden()
                .when(!ws.sidebar_open, |d| {
                    d.child(
                        div()
                            .id("ws-expand-sidebar")
                            .size(px(32.0))
                            .rounded(px(8.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(color(N800)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    if let crate::app::AppScreen::Workspace(w) = &mut this.screen {
                                        w.sidebar_open = true;
                                    }
                                    cx.notify();
                                }),
                            )
                            .child(icon("sidebar_toggle", 15.0, color(TEXT_SECONDARY))),
                    )
                })
                .child(
                    div()
                        .id("new-chat-tab-btn")
                        .size(px(32.0))
                        .rounded(radius_pill())
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(color(N800)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| {
                                this.open_new_chat_tab(window, cx);
                            }),
                        )
                        .child(icon("plus_circle", 16.0, color(TEXT_SECONDARY))),
                )
                .children(ws.open_tabs.iter().enumerate().map(|(idx, tab)| {
                    let is_active = idx == ws.active_tab;
                    let (label, icon_name) = match tab {
                        OpenTab::File(f) => (
                            f.clone(),
                            if is_image_file(f) {
                                "file_image"
                            } else {
                                "file_tex"
                            },
                        ),
                        OpenTab::Chat(id) => (
                            ws.project
                                .meta
                                .chats
                                .iter()
                                .find(|c| c.id == *id)
                                .map(|c| c.title.clone())
                                .unwrap_or_else(|| "New chat".to_string()),
                            "chat_agent",
                        ),
                    };
                    div()
                        .id(("editor-tab", idx))
                        .h(px(36.0))
                        .px(px(12.0))
                        .rounded(px(12.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .cursor_pointer()
                        .when(is_active, |d| {
                            d.bg(color(BG_PANEL))
                                .border_1()
                                .border_color(color(TEXT_PRIMARY))
                                .shadow(active_tab_shadow())
                        })
                        .when(!is_active, |d| {
                            d.border_1()
                                .border_color(color(BG_CODE))
                                .hover(|s| s.bg(color(BG_PANEL)))
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                this.activate_tab(idx, window, cx);
                            }),
                        )
                        .child(icon(
                            icon_name,
                            14.0,
                            if is_active {
                                color(TEXT_PRIMARY)
                            } else {
                                color(TEXT_TERTIARY)
                            },
                        ))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(if is_active {
                                    FontWeight::MEDIUM
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if is_active {
                                    color(TEXT_PRIMARY)
                                } else {
                                    color(TEXT_TERTIARY)
                                })
                                .child(label),
                        )
                        .when(ws.open_tabs.len() > 1, |d| {
                            d.child(
                                div()
                                    .id(("close-tab", idx))
                                    .size(px(18.0))
                                    .rounded(radius_pill())
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .hover(|s| s.bg(color(N700)))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            this.close_tab(idx, window, cx);
                                        }),
                                    )
                                    .child(icon("close", 11.0, color(TEXT_TERTIARY))),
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
        // Right: Tools / Close × pill button
        .child(
            div()
                .id("tools-toggle-btn")
                .h(px(36.0))
                .px(px(14.0))
                .rounded(px(12.0))
                .bg(color(TOOLS_BG))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .cursor_pointer()
                .hover(|s| s.bg(color(TOOLS_BG_HOVER)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        if let crate::app::AppScreen::Workspace(w) = &mut this.screen {
                            w.tools_open = !w.tools_open;
                            w.preview_fullscreen = false;
                        }
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color(TOOLS_TEXT))
                        .child(if ws.tools_open { "Close" } else { "Tools" }),
                )
                .child(icon(
                    if ws.tools_open { "close" } else { "tools_grid" },
                    14.0,
                    color(TOOLS_TEXT),
                )),
        )
}

pub fn render_workspace_overlays(
    app: &PrismApp,
    ws: &WorkspaceState,
    window_width: f32,
    cx: &mut Context<PrismApp>,
) -> Option<AnyElement> {
    let menu = app.open_menu.as_ref()?;
    let right_pane_width = clamp_right_pane_width(
        ws.right_pane_width,
        window_width,
        ws.sidebar_open,
        ws.sidebar_width,
    );
    match menu {
        ActiveMenu::ProjectMenu => {
            let pid = ws.project.summary.id.clone();
            let pname = ws.project.summary.name.clone();
            let pid_del = pid.clone();
            let pid_ren = pid.clone();
            Some(anim::slide_from_top_abs(
                "ws-menu-project",
                150,
                94.0,
                8.0,
                div()
                    .absolute()
                    .left(px(14.0))
                    .w(px(236.0))
                    .p(px(6.0))
                    .rounded(px(16.0))
                    .bg(color(BG_PANEL))
                    .border_1()
                    .border_color(color(BORDER_DIVIDER))
                    .shadow(menu_shadow())
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(menu_row("Rename", "pencil", cx.listener(move |this, _, w, cx| {
                        this.open_modal(ActiveModal::RenameProject(pid_ren.clone()), &pname, w, cx);
                    })))
                    .child(menu_row("Delete", "trash", cx.listener(move |this, _, _, cx| {
                        this.open_menu = None;
                        this.delete_project(&pid_del, cx);
                    })))
                    .child(menu_row("Duplicate", "copy", cx.listener(|this, _, w, cx| {
                        this.open_menu = None;
                        this.duplicate_current_project(w, cx);
                    })))
                    .child(menu_row("Export (folder)", "download", cx.listener(|this, _, w, cx| {
                        this.open_export_modal(w, cx);
                    })))
                    .child(div().my(px(4.0)).h(px(1.0)).bg(color(BORDER_DIVIDER)))
                    .child(menu_row("pdfLaTeX", "sparkles", cx.listener(|this, _, _, cx| {
                        this.set_engine(TexEngine::PdfLaTeX, cx);
                    })))
                    .child(menu_row("XeLaTeX", "sparkles", cx.listener(|this, _, _, cx| {
                        this.set_engine(TexEngine::XeLaTeX, cx);
                    })))
                    .child(menu_row("LuaLaTeX", "sparkles", cx.listener(|this, _, _, cx| {
                        this.set_engine(TexEngine::LuaLaTeX, cx);
                    }))),
            ))
        }
        ActiveMenu::PageStyleOptions => {
            let layouts = [PreviewLayout::Segmented, PreviewLayout::Continuous];
            let sizes = [
                PageSize::Letter,
                PageSize::A4,
                PageSize::A3,
                PageSize::A5,
                PageSize::Legal,
            ];
            Some(anim::slide_from_top_abs(
                "ws-menu-pagestyle",
                150,
                68.0,
                8.0,
                div()
                    .absolute()
                    .when(ws.preview_fullscreen, |d| d.left(px(22.0)))
                    .when(!ws.preview_fullscreen, |d| {
                        d.right(px((right_pane_width - 230.0).max(16.0)))
                    })
                    .w(px(228.0))
                    .p(px(6.0))
                    .rounded(px(16.0))
                    .bg(color(N50))
                    .border_1()
                    .border_color(color(N150))
                    .shadow(menu_shadow())
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(4.0))
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(color(0x737373))
                            .child("VIEW MODE"),
                    )
                    .children(layouts.into_iter().enumerate().map(|(idx, layout)| {
                        let active = ws.preview_layout == layout;
                        div()
                            .id(("layout-opt", idx))
                            .h(px(32.0))
                            .px(px(10.0))
                            .rounded(px(10.0))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .cursor_pointer()
                            .hover(|s| s.bg(color(0xf1f1f1)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    if let crate::app::AppScreen::Workspace(w) = &mut this.screen {
                                        w.preview_layout = layout;
                                        w.current_page = 1;
                                    }
                                    this.open_menu = None;
                                    cx.notify();
                                }),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(color(N900))
                                    .child(layout.label()),
                            )
                            .when(active, |d| d.child(icon("check", 13.0, color(N900))))
                    }))
                    .child(div().my(px(4.0)).h(px(1.0)).bg(color(N150)))
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(4.0))
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(color(0x737373))
                            .child("PAGE SIZE"),
                    )
                    .children(sizes.into_iter().enumerate().map(|(idx, size)| {
                        let active = ws.page_size == size;
                        div()
                            .id(("pagesize-opt", idx))
                            .h(px(34.0))
                            .px(px(10.0))
                            .rounded(px(10.0))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .cursor_pointer()
                            .hover(|s| s.bg(color(0xf1f1f1)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    if let crate::app::AppScreen::Workspace(w) = &mut this.screen {
                                        w.page_size = size;
                                        w.current_page = 1;
                                    }
                                    this.open_menu = None;
                                    cx.notify();
                                }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .text_color(color(N900))
                                            .child(size.label()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(color(0x737373))
                                            .child(size.subtitle()),
                                    ),
                            )
                            .when(active, |d| d.child(icon("check", 13.0, color(N900))))
                    })),
            ))
        }
        ActiveMenu::PreviewMoreOptions => Some(anim::slide_from_top_abs(
            "ws-menu-preview-more",
            150,
            68.0,
            8.0,
            div()
                .absolute()
                .right(px(130.0))
                .w(px(210.0))
                .p(px(6.0))
                .rounded(px(16.0))
                .bg(color(N50))
                .border_1()
                .border_color(color(N150))
                .shadow(menu_shadow())
                .flex()
                .flex_col()
                .gap(px(2.0))
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .id("more-fullscreen")
                        .h(px(34.0))
                        .px(px(12.0))
                        .rounded(px(10.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .cursor_pointer()
                        .hover(|s| s.bg(color(0xf1f1f1)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                if let crate::app::AppScreen::Workspace(w) = &mut this.screen {
                                    w.preview_fullscreen = !w.preview_fullscreen;
                                }
                                this.open_menu = None;
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .text_size(px(13.0))
                                .text_color(color(N900))
                                .child(if ws.preview_fullscreen {
                                    "Exit fullscreen"
                                } else {
                                    "Fullscreen"
                                }),
                        )
                        .child(div().text_size(px(12.0)).text_color(color(0x737373)).child("F11")),
                )
                .child(
                    div()
                        .id("more-export")
                        .h(px(34.0))
                        .px(px(12.0))
                        .rounded(px(10.0))
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(color(0xf1f1f1)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, w, cx| {
                                cx.stop_propagation();
                                this.open_export_modal(w, cx);
                            }),
                        )
                        .text_size(px(13.0))
                        .text_color(color(N900))
                        .child("Export project files"),
                ),
        )),
        _ => None,
    }
}

pub fn zoom_step(current: ZoomLevel, zoom_in: bool) -> ZoomLevel {
    let steps = [50, 75, 100, 150, 200, 300, 400];
    let cur_pct = match current {
        ZoomLevel::Fit => 100,
        ZoomLevel::Percent(p) => p,
    };
    if zoom_in {
        let next = steps.iter().copied().find(|&s| s > cur_pct).unwrap_or(400);
        ZoomLevel::Percent(next)
    } else {
        let prev = steps
            .iter()
            .rev()
            .copied()
            .find(|&s| s < cur_pct)
            .unwrap_or(50);
        ZoomLevel::Percent(prev)
    }
}

fn render_inline_diff_view(
    diff: &PendingAiDiff,
    scroller: SmoothScrollHandle,
    cx: &mut Context<PrismApp>,
) -> Div {
    let added = diff.added_lines;
    let removed = diff.removed_lines;
    let summary = diff.summary.clone();
    let file_name = diff.file_name.clone();
    let mono_font = FONT_MONO;

    div()
        .size_full()
        .bg(color(BG_CODE))
        .flex()
        .flex_col()
        .overflow_hidden()
        // Diff header bar
        .child(
            div()
                .w_full()
                .px(px(16.0))
                .py(px(10.0))
                .bg(color(BG_PANEL))
                .border_b_1()
                .border_color(color(BORDER_DIVIDER))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .child(icon("sparkles", 13.0, color(TEXT_SECONDARY)))
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(color(TEXT_PRIMARY))
                                        .child(format!("Proposed changes to {file_name}")),
                                )
                                .child(
                                    div()
                                        .px(px(7.0))
                                        .py(px(2.0))
                                        .rounded(radius_pill())
                                        .bg(color_alpha(0x2ea0432e))
                                        .text_size(px(11.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(color(0x56d364))
                                        .child(format!("+{added}")),
                                )
                                .child(
                                    div()
                                        .px(px(7.0))
                                        .py(px(2.0))
                                        .rounded(radius_pill())
                                        .bg(color_alpha(0xf851492e))
                                        .text_size(px(11.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(color(0xff7b72))
                                        .child(format!("-{removed}")),
                                ),
                        )
                        .when(!summary.trim().is_empty(), |d| {
                            d.child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(color(TEXT_SECONDARY))
                                    .child(summary),
                            )
                        }),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .id("diff-header-reject-btn")
                                .h(px(28.0))
                                .px(px(12.0))
                                .rounded(px(8.0))
                                .bg(color(N800))
                                .border_1()
                                .border_color(color(BORDER_DIVIDER))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(color(N700)))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.reject_pending_ai_diff(cx);
                                    }),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(color(TEXT_PRIMARY))
                                        .child("No, Discard"),
                                ),
                        )
                        .child(
                            div()
                                .id("diff-header-accept-btn")
                                .h(px(28.0))
                                .px(px(12.0))
                                .rounded(px(8.0))
                                .bg(color(0x238636))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(color(0x2ea043)))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.accept_pending_ai_diff(cx);
                                    }),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(color(0xffffff))
                                        .child("Yes, Apply"),
                                ),
                        ),
                ),
        )
        // Smooth-scrollable line diff body
        .child(
            smooth_scroll_y(
                "ai-diff-scroll",
                scroller,
                div()
                    .pt(px(8.0))
                    .pb(px(184.0))
                    .flex()
                    .flex_col()
                    .children(diff.diff_lines.iter().enumerate().map(|(idx, line)| {
                        let (row_bg, gutter_accent, marker, marker_color, text_col) =
                            match line.kind {
                                DiffLineKind::Removed => (
                                    color_alpha(0xff3d2f24),
                                    color(0xff5c52),
                                    "-",
                                    color(0xff7b72),
                                    color(0xffc9c4),
                                ),
                                DiffLineKind::Added => (
                                    color_alpha(0x009f2028),
                                    color(0x3fb950),
                                    "+",
                                    color(0x56d364),
                                    color(0xb3f0be),
                                ),
                                DiffLineKind::Context => (
                                    color(BG_CODE),
                                    color(BG_CODE),
                                    " ",
                                    color(TEXT_TERTIARY),
                                    color(TEXT_SECONDARY),
                                ),
                            };
                        let old_num = line
                            .old_line
                            .map(|n| format!("{n:>4}"))
                            .unwrap_or_else(|| "    ".to_string());
                        let new_num = line
                            .new_line
                            .map(|n| format!("{n:>4}"))
                            .unwrap_or_else(|| "    ".to_string());
                        let display_text = if line.text.is_empty() {
                            " ".to_string()
                        } else {
                            line.text.clone()
                        };

                        div()
                            .id(("diff-line", idx))
                            .w_full()
                            .min_h(px(21.0))
                            .px(px(12.0))
                            .py(px(1.5))
                            .bg(row_bg)
                            .border_l_2()
                            .border_color(gutter_accent)
                            .font_family(mono_font)
                            .text_size(px(12.5))
                            .line_height(px(18.0))
                            .flex()
                            .flex_row()
                            .items_start()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .w(px(74.0))
                                    .flex()
                                    .flex_row()
                                    .justify_between()
                                    .text_color(color(TEXT_TERTIARY))
                                    .child(old_num)
                                    .child(new_num),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .w(px(14.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(marker_color)
                                    .child(marker),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_color(text_col)
                                    .child(display_text),
                            )
                    })),
            )
            .flex_1(),
        )
}

fn render_floating_diff_action_bar(diff: &PendingAiDiff, cx: &mut Context<PrismApp>) -> Div {
    let summary = diff.summary.clone();
    let file_name = diff.file_name.clone();
    let added = diff.added_lines;
    let removed = diff.removed_lines;

    div()
        .w_full()
        .max_w(px(620.0))
        .px(px(14.0))
        .py(px(10.0))
        .rounded(px(14.0))
        .bg(color(BG_APP))
        .border_1()
        .border_color(color(BORDER_DIVIDER))
        .shadow(menu_shadow())
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color(TEXT_PRIMARY))
                        .child(format!("Apply AI changes to {file_name}? (+{added} / -{removed})")),
                )
                .when(!summary.trim().is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(px(11.5))
                            .text_color(color(TEXT_SECONDARY))
                            .child(summary),
                    )
                }),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .id("dock-diff-no-btn")
                        .h(px(28.0))
                        .px(px(12.0))
                        .rounded(radius_pill())
                        .bg(color(N800))
                        .border_1()
                        .border_color(color(BORDER_DIVIDER))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(color(N700)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.reject_pending_ai_diff(cx);
                            }),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(color(TEXT_PRIMARY))
                                .child("No"),
                        ),
                )
                .child(
                    div()
                        .id("dock-diff-yes-btn")
                        .h(px(28.0))
                        .px(px(14.0))
                        .rounded(radius_pill())
                        .bg(color(0x238636))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(color(0x2ea043)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.accept_pending_ai_diff(cx);
                            }),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(color(0xffffff))
                                .child("Yes"),
                        ),
                ),
        )
}

fn render_floating_status_card(msg: &str, cx: &mut Context<PrismApp>) -> Div {
    div()
        .w_full()
        .max_w(px(620.0))
        .px(px(14.0))
        .py(px(10.0))
        .rounded(px(14.0))
        .bg(color(BG_APP))
        .border_1()
        .border_color(color(BORDER_DIVIDER))
        .shadow(menu_shadow())
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .flex()
        .flex_row()
        .items_start()
        .justify_between()
        .gap(px(10.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(12.0))
                .line_height(px(17.0))
                .text_color(color(TEXT_SECONDARY))
                .child(msg.to_string()),
        )
        .child(
            div()
                .id("dock-status-dismiss")
                .size(px(22.0))
                .rounded(radius_pill())
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(color(N800)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.dismiss_ai_dock_status(cx);
                    }),
                )
                .child(icon("close", 12.0, color(TEXT_TERTIARY))),
        )
}
