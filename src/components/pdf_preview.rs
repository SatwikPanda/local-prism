use std::path::Path;
use std::rc::Rc;

use gpui::{
    AnyElement, Div, ElementId, FontWeight, MouseButton, div, font, img, prelude::*, px,
};

use crate::assets::icon;
use crate::latex::compiler::{CompileResult, CompileStatus};
use crate::latex::parser::{DocBlock, InlineSpan};
use crate::models::ZoomLevel;
use crate::theme::{
    ACCENT_ERROR, ACCENT_SUCCESS, BG_APP, BG_PREVIEW, BG_PREVIEW_SURROUND, BORDER_PREVIEW,
    FONT_SERIF, N150, N200, N300, N450, N50, N600, N700, N800, N900, N950, TEXT_PRIMARY,
    TEXT_SECONDARY, color, paper_shadow, radius_pill,
};

pub struct PdfPreviewActions {
    pub on_compile: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
    pub on_toggle_compile_menu: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
    pub on_toggle_zoom_menu: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
    pub on_download_pdf: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
    pub on_toggle_more_menu: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
    pub on_rotate_ccw: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
    pub on_rotate_cw: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
    pub on_prev_page: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
    pub on_next_page: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
    pub on_go_to_pdf: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>,
}

pub fn render_pdf_preview(
    project_dir: &Path,
    compile: &CompileResult,
    zoom: ZoomLevel,
    rotation_deg: i32,
    current_page: usize,
    highlighted_heading: Option<&str>,
    actions: PdfPreviewActions,
) -> Div {
    let scale = zoom.scale_factor();
    let (status_label, status_icon, status_color) = match compile.status {
        CompileStatus::CompiledLivePreview
        | CompileStatus::CompiledExternalPdf
        | CompileStatus::Warning => ("Compiled", "check", color(ACCENT_SUCCESS)),
        CompileStatus::Error => ("Errors", "error", color(ACCENT_ERROR)),
    };

    let base_paper_w = if rotation_deg % 180 == 0 { 520.0 } else { 640.0 };
    let paper_w = (base_paper_w * scale).clamp(280.0, 1400.0);
    let page_pad = (34.0 * scale).clamp(16.0, 64.0);

    let on_compile = actions.on_compile;
    let on_toggle_compile_menu = actions.on_toggle_compile_menu;
    let on_toggle_zoom_menu = actions.on_toggle_zoom_menu;
    let on_download_pdf = actions.on_download_pdf;
    let on_toggle_more_menu = actions.on_toggle_more_menu;
    let on_rotate_ccw = actions.on_rotate_ccw;
    let on_rotate_cw = actions.on_rotate_cw;
    let on_prev_page = actions.on_prev_page;
    let on_next_page = actions.on_next_page;
    let on_go_to_pdf = actions.on_go_to_pdf;

    div()
        .relative()
        .flex()
        .flex_col()
        .size_full()
        .bg(color(BG_PREVIEW))
        .rounded(px(16.0))
        .border_1()
        .border_color(color(BORDER_PREVIEW))
        .overflow_hidden()
        // Top Toolbar
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .h(px(56.0))
                .px(px(14.0))
                .border_b_1()
                .border_color(color(BORDER_PREVIEW))
                .bg(color(BG_PREVIEW))
                // Left segmented Compiled + chevron pill
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .h(px(36.0))
                        .rounded(radius_pill())
                        .border_1()
                        .border_color(color(N150))
                        .bg(color(N50))
                        .overflow_hidden()
                        .child(
                            div()
                                .id("compile-btn")
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .h_full()
                                .px(px(12.0))
                                .cursor_pointer()
                                .hover(|s| s.bg(color(BORDER_PREVIEW)))
                                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                    on_compile(w, cx);
                                })
                                .child(icon(status_icon, 14.0, status_color))
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(color(N900))
                                        .child(status_label),
                                ),
                        )
                        .child(div().w(px(1.0)).h(px(20.0)).bg(color(N150)))
                        .child(
                            div()
                                .id("compile-menu-btn")
                                .flex()
                                .items_center()
                                .justify_center()
                                .w(px(30.0))
                                .h_full()
                                .cursor_pointer()
                                .hover(|s| s.bg(color(BORDER_PREVIEW)))
                                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                    on_toggle_compile_menu(w, cx);
                                })
                                .child(icon("chevron_down", 13.0, color(N450))),
                        ),
                )
                // Right preview controls
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .id("zoom-menu-btn")
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .h(px(32.0))
                                .px(px(10.0))
                                .rounded(px(8.0))
                                .cursor_pointer()
                                .hover(|s| s.bg(color(BORDER_PREVIEW)))
                                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                    on_toggle_zoom_menu(w, cx);
                                })
                                .child(icon("zoom_fit", 14.0, color(N450)))
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(color(N900))
                                        .child(zoom.label()),
                                )
                                .child(icon("chevron_down", 13.0, color(N450))),
                        )
                        .child(
                            div()
                                .id("download-pdf-btn")
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(32.0))
                                .rounded(radius_pill())
                                .cursor_pointer()
                                .hover(|s| s.bg(color(BORDER_PREVIEW)))
                                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                    on_download_pdf(w, cx);
                                })
                                .child(icon("download", 16.0, color(N900))),
                        )
                        .child(
                            div()
                                .id("preview-more-btn")
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(32.0))
                                .rounded(radius_pill())
                                .cursor_pointer()
                                .hover(|s| s.bg(color(BORDER_PREVIEW)))
                                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                    on_toggle_more_menu(w, cx);
                                })
                                .child(icon("more_horizontal", 16.0, color(N900))),
                        ),
                ),
        )
        // Paper canvas
        .child(
            div()
                .id("pdf-paper-scroll")
                .flex_1()
                .w_full()
                .overflow_y_scroll()
                .bg(color(BG_PREVIEW_SURROUND))
                .py(px(18.0))
                .px(px(16.0))
                .pb(px(84.0))
                .flex()
                .flex_col()
                .items_center()
                .child(
                    div()
                        .w(px(paper_w))
                        .min_h(px(640.0 * scale))
                        .p(px(page_pad))
                        .bg(color(N50))
                        .border_1()
                        .border_color(color(N150))
                        .shadow(paper_shadow())
                        .flex()
                        .flex_col()
                        .gap(px(10.0 * scale))
                        .children(
                            compile
                                .doc
                                .blocks
                                .iter()
                                .enumerate()
                                .map(|(i, b)| {
                                    render_doc_block(
                                        project_dir,
                                        b,
                                        scale,
                                        highlighted_heading,
                                        i,
                                    )
                                }),
                        ),
                ),
        )
        // Bottom floating dark pill controls
        .child(
            div()
                .absolute()
                .bottom(px(18.0))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .h(px(40.0))
                        .px(px(12.0))
                        .bg(color(BG_APP))
                        .border_1()
                        .border_color(color(N700))
                        .rounded(radius_pill())
                        .shadow(paper_shadow())
                        .child(
                            div()
                                .id("rotate-ccw")
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(28.0))
                                .rounded(radius_pill())
                                .cursor_pointer()
                                .hover(|s| s.bg(color(N800)))
                                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                    on_rotate_ccw(w, cx);
                                })
                                .child(icon("rotate_ccw", 15.0, color(TEXT_SECONDARY))),
                        )
                        .child(
                            div()
                                .id("rotate-cw")
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(28.0))
                                .rounded(radius_pill())
                                .cursor_pointer()
                                .hover(|s| s.bg(color(N800)))
                                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                    on_rotate_cw(w, cx);
                                })
                                .child(icon("rotate_cw", 15.0, color(TEXT_SECONDARY))),
                        )
                        .child(div().w(px(1.0)).h(px(16.0)).bg(color(N700)))
                        .child(
                            div()
                                .id("pdf-prev-page")
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(26.0))
                                .rounded(radius_pill())
                                .cursor_pointer()
                                .hover(|s| s.bg(color(N800)))
                                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                    on_prev_page(w, cx);
                                })
                                .child(icon("chevron_left", 14.0, color(TEXT_SECONDARY))),
                        )
                        .child(
                            div()
                                .id("go-to-pdf-btn")
                                .px(px(8.0))
                                .py(px(4.0))
                                .rounded(px(8.0))
                                .cursor_pointer()
                                .hover(|s| s.bg(color(N800)))
                                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                    on_go_to_pdf(w, cx);
                                })
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(color(TEXT_PRIMARY))
                                .child(if current_page > 1 {
                                    format!("Page {current_page}")
                                } else {
                                    "Go to PDF".to_string()
                                }),
                        )
                        .child(
                            div()
                                .id("pdf-next-page")
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(26.0))
                                .rounded(radius_pill())
                                .cursor_pointer()
                                .hover(|s| s.bg(color(N800)))
                                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                                    on_next_page(w, cx);
                                })
                                .child(icon("chevron_right", 14.0, color(TEXT_SECONDARY))),
                        ),
                ),
        )
}

fn render_doc_block(
    project_dir: &Path,
    block: &DocBlock,
    scale: f32,
    highlighted_heading: Option<&str>,
    idx: usize,
) -> AnyElement {
    let body_fs = (9.5 * scale).clamp(7.5, 20.0);
    match block {
        DocBlock::Heading { title, level, .. } => {
            let fs = if *level == 1 {
                (13.0 * scale).clamp(10.0, 26.0)
            } else {
                (11.0 * scale).clamp(9.0, 22.0)
            };
            let is_highlighted = highlighted_heading
                .map(|h| h.trim_start_matches('*').eq_ignore_ascii_case(title.trim()))
                .unwrap_or(false);
            div()
                .id(ElementId::Name(format!("doc-h-{idx}").into()))
                .mt(px(4.0 * scale))
                .px(if is_highlighted { px(4.0) } else { px(0.0) })
                .rounded(px(4.0))
                .when(is_highlighted, |d| d.bg(color(0xfff4cc)))
                .font(font(FONT_SERIF))
                .text_size(px(fs))
                .font_weight(FontWeight::BOLD)
                .text_color(color(N950))
                .child(title.clone())
                .into_any_element()
        }
        DocBlock::Paragraph(spans) => {
            let text = spans
                .iter()
                .map(|s| match s {
                    InlineSpan::Text(t) => t.clone(),
                    InlineSpan::Bold(t) => t.clone(),
                    InlineSpan::Italic(t) => t.clone(),
                    InlineSpan::Math(m) => m.clone(),
                    InlineSpan::LatexLogo => "LaTeX".to_string(),
                })
                .collect::<Vec<_>>()
                .join("");
            div()
                .font(font(FONT_SERIF))
                .text_size(px(body_fs))
                .line_height(px(body_fs * 1.45))
                .text_color(color(0x1b1c1e))
                .child(text)
                .into_any_element()
        }
        DocBlock::DisplayMath(expr) => div()
            .w_full()
            .py(px(4.0 * scale))
            .flex()
            .justify_center()
            .font(font(FONT_SERIF))
            .text_size(px(body_fs * 1.05))
            .text_color(color(N950))
            .child(expr.clone())
            .into_any_element(),
        DocBlock::Table(rows) => div()
            .w_full()
            .flex()
            .justify_center()
            .py(px(4.0 * scale))
            .child(
                div()
                    .border_1()
                    .border_color(color(N950))
                    .flex()
                    .flex_col()
                    .children(rows.iter().enumerate().map(|(r_i, row)| {
                        div()
                            .flex()
                            .flex_row()
                            .when(r_i > 0, |d| d.border_t_1().border_color(color(N950)))
                            .children(row.iter().enumerate().map(|(c_i, cell)| {
                                div()
                                    .w(px(24.0 * scale))
                                    .h(px(20.0 * scale))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(c_i > 0, |d| d.border_l_1().border_color(color(N950)))
                                    .font(font(FONT_SERIF))
                                    .text_size(px(body_fs * 0.9))
                                    .text_color(color(N950))
                                    .child(cell.clone())
                            }))
                    })),
            )
            .into_any_element(),
        DocBlock::MultiCols { cols, blocks } => {
            let col_count = (*cols).max(1);
            let split = blocks.len().div_ceil(col_count);
            let mut columns: Vec<&[DocBlock]> = Vec::new();
            let mut offset = 0;
            for _ in 0..col_count {
                let end = (offset + split).min(blocks.len());
                columns.push(&blocks[offset..end]);
                offset = end;
            }
            div()
                .w_full()
                .flex()
                .flex_row()
                .gap(px(16.0 * scale))
                .children(columns.into_iter().enumerate().map(|(c_idx, slice)| {
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(7.0 * scale))
                        .children(slice.iter().enumerate().map(|(b_idx, b)| {
                            render_doc_block(
                                project_dir,
                                b,
                                scale,
                                highlighted_heading,
                                idx * 100 + c_idx * 30 + b_idx,
                            )
                        }))
                }))
                .into_any_element()
        }
        DocBlock::MinipageRow(cols) => div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.0 * scale))
            .children(cols.iter().enumerate().map(|(c_idx, col_blocks)| {
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.0 * scale))
                    .children(col_blocks.iter().enumerate().map(|(b_idx, b)| {
                        render_doc_block(
                            project_dir,
                            b,
                            scale,
                            highlighted_heading,
                            idx * 100 + c_idx * 10 + b_idx,
                        )
                    }))
            }))
            .into_any_element(),
        DocBlock::Image { path } => {
            let full = project_dir.join(path);
            if full.exists() {
                div()
                    .w(px(92.0 * scale))
                    .h(px(92.0 * scale))
                    .border_1()
                    .border_color(color(N200))
                    .overflow_hidden()
                    .child(img(full).size_full())
                    .into_any_element()
            } else {
                div()
                    .px(px(8.0))
                    .py(px(6.0))
                    .border_1()
                    .border_color(color(N300))
                    .text_size(px(body_fs * 0.85))
                    .text_color(color(N600))
                    .child(format!("[Image: {path}]"))
                    .into_any_element()
            }
        }
        DocBlock::TikzCd { .. } => render_tikzcd_preview(scale).into_any_element(),
    }
}

/// Clean schematic rendering of the TikZ-CD commutative diagram in GPUI layout.
fn render_tikzcd_preview(scale: f32) -> Div {
    let fs = (8.0 * scale).clamp(6.5, 16.0);
    div()
        .w(px(96.0 * scale))
        .p(px(4.0 * scale))
        .flex()
        .flex_col()
        .gap(px(4.0 * scale))
        .font(font(FONT_SERIF))
        .text_size(px(fs))
        .text_color(color(N950))
        .child(
            div()
                .flex()
                .flex_row()
                .justify_between()
                .child("E")
                .child("↘ p₂")
                .child(""),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .justify_between()
                .child("  p₁↘")
                .child("A×B →π₂")
                .child("B"),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .justify_between()
                .child("     ↓π₁")
                .child("")
                .child("↓g"),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .justify_between()
                .child("     A")
                .child("→ f")
                .child("C"),
        )
}
