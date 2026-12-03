use std::ops::Range;
use std::path::Path;
use std::rc::Rc;

use gpui::{
    AnyElement, Div, ElementId, FontStyle, FontWeight, HighlightStyle, Hsla, MouseButton,
    StrikethroughStyle, StyledText, UnderlineStyle, div, font, img, prelude::*, px,
};

use crate::assets::icon;
use crate::latex::compiler::CompileResult;
use crate::latex::parser::{ColAlign, DocBlock, DocStyle, InlineSpan, ListBullet};
use crate::models::ZoomLevel;
use crate::theme::{
    BG_APP, BG_PREVIEW, BG_PREVIEW_SURROUND, BORDER_PREVIEW, FONT_MONO, FONT_SERIF, N150, N200,
    N300, N450, N50, N600, N700, N800, N900, N950, TEXT_PRIMARY, TEXT_SECONDARY, color,
    color_alpha, paper_shadow, radius_pill,
};

pub struct PdfPreviewActions {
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
    pane_width: f32,
    actions: PdfPreviewActions,
) -> Div {
    let base_paper_w = if rotation_deg % 180 == 0 {
        520.0
    } else {
        660.0
    };
    let avail_w = (pane_width - 36.0).max(220.0);
    let (paper_w, scale) = match zoom {
        ZoomLevel::Fit => {
            let max_fit = if rotation_deg % 180 == 0 {
                680.0
            } else {
                880.0
            };
            let w = avail_w.min(max_fit);
            let s = (w / base_paper_w).clamp(0.45, 2.0);
            (w, s)
        }
        ZoomLevel::Percent(_) => {
            let s = zoom.scale_factor();
            let w = (base_paper_w * s).clamp(220.0, 1600.0);
            (w, s)
        }
    };
    let paper_min_h = if rotation_deg % 180 == 0 {
        paper_w * 1.294
    } else {
        paper_w / 1.294
    };

    let doc_style = &compile.doc.style;
    let pad_x = ((doc_style.margin_left / 54.0) * 34.0 * scale).clamp(12.0, 64.0);
    let pad_y = ((doc_style.margin_top / 54.0) * 34.0 * scale).clamp(12.0, 64.0);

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
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_end()
                .h(px(56.0))
                .px(px(14.0))
                .border_b_1()
                .border_color(color(BORDER_PREVIEW))
                .bg(color(BG_PREVIEW))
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
        .child(
            div()
                .id("pdf-paper-scroll")
                .flex_1()
                .w_full()
                .min_w_0()
                .min_h_0()
                .overflow_scroll()
                .bg(color(BG_PREVIEW_SURROUND))
                .py(px(18.0))
                .px(px(16.0))
                .pb(px(84.0))
                .flex()
                .flex_col()
                .when(paper_w <= avail_w, |d| d.items_center())
                .child(
                    div()
                        .w(px(paper_w))
                        .min_h(px(paper_min_h))
                        .flex_shrink_0()
                        .overflow_hidden()
                        .px(px(pad_x))
                        .py(px(pad_y))
                        .bg(color(N50))
                        .border_1()
                        .border_color(color(N150))
                        .shadow(paper_shadow())
                        .flex()
                        .flex_col()
                        .gap(px(5.0 * scale))
                        .children(compile.doc.blocks.iter().enumerate().map(|(i, b)| {
                            render_doc_block(
                                project_dir,
                                b,
                                doc_style,
                                scale,
                                highlighted_heading,
                                i,
                                false,
                                false,
                            )
                        })),
                ),
        )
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

fn span_size_scale(span: &InlineSpan) -> f32 {
    match span {
        InlineSpan::Run { size_scale, .. } => *size_scale,
        InlineSpan::Link { size_scale, .. } => *size_scale,
        _ => 1.0,
    }
}

fn render_styled_spans(
    spans: &[InlineSpan],
    base_color: Hsla,
    force_italic: bool,
    hidelinks: bool,
) -> StyledText {
    let mut full_text = String::new();
    let mut highlights: Vec<(Range<usize>, HighlightStyle)> = Vec::new();

    for span in spans {
        let start = full_text.len();
        match span {
            InlineSpan::Text(t) => {
                full_text.push_str(t);
                if force_italic && !t.is_empty() {
                    highlights.push((
                        start..full_text.len(),
                        HighlightStyle {
                            font_style: Some(FontStyle::Italic),
                            ..Default::default()
                        },
                    ));
                }
            }
            InlineSpan::Bold(t) => {
                full_text.push_str(t);
                if !t.is_empty() {
                    highlights.push((
                        start..full_text.len(),
                        HighlightStyle {
                            font_weight: Some(FontWeight::BOLD),
                            font_style: if force_italic {
                                Some(FontStyle::Italic)
                            } else {
                                None
                            },
                            ..Default::default()
                        },
                    ));
                }
            }
            InlineSpan::Italic(t) => {
                full_text.push_str(t);
                if !t.is_empty() {
                    highlights.push((
                        start..full_text.len(),
                        HighlightStyle {
                            font_style: Some(FontStyle::Italic),
                            ..Default::default()
                        },
                    ));
                }
            }
            InlineSpan::BoldItalic(t) => {
                full_text.push_str(t);
                if !t.is_empty() {
                    highlights.push((
                        start..full_text.len(),
                        HighlightStyle {
                            font_weight: Some(FontWeight::BOLD),
                            font_style: Some(FontStyle::Italic),
                            ..Default::default()
                        },
                    ));
                }
            }
            InlineSpan::Run {
                text,
                bold,
                italic,
                small_caps,
                ..
            } => {
                let display = if *small_caps {
                    text.to_uppercase()
                } else {
                    text.clone()
                };
                full_text.push_str(&display);
                let effective_italic = *italic || force_italic;
                if !display.is_empty() && (*bold || effective_italic) {
                    highlights.push((
                        start..full_text.len(),
                        HighlightStyle {
                            font_weight: if *bold { Some(FontWeight::BOLD) } else { None },
                            font_style: if effective_italic {
                                Some(FontStyle::Italic)
                            } else {
                                None
                            },
                            ..Default::default()
                        },
                    ));
                }
            }
            InlineSpan::Code(t) => {
                full_text.push_str(t);
                if !t.is_empty() {
                    highlights.push((
                        start..full_text.len(),
                        HighlightStyle {
                            background_color: Some(color_alpha(0x00000012)),
                            color: Some(color(0x1e293b)),
                            ..Default::default()
                        },
                    ));
                }
            }
            InlineSpan::Underline(t) => {
                full_text.push_str(t);
                if !t.is_empty() {
                    highlights.push((
                        start..full_text.len(),
                        HighlightStyle {
                            underline: Some(UnderlineStyle {
                                thickness: px(1.0),
                                color: Some(base_color),
                                wavy: false,
                            }),
                            ..Default::default()
                        },
                    ));
                }
            }
            InlineSpan::Strikethrough(t) => {
                full_text.push_str(t);
                if !t.is_empty() {
                    highlights.push((
                        start..full_text.len(),
                        HighlightStyle {
                            strikethrough: Some(StrikethroughStyle {
                                thickness: px(1.0),
                                color: Some(base_color),
                            }),
                            ..Default::default()
                        },
                    ));
                }
            }
            InlineSpan::SmallCaps(t) => {
                full_text.push_str(t);
                if !t.is_empty() {
                    highlights.push((
                        start..full_text.len(),
                        HighlightStyle {
                            font_weight: Some(FontWeight::MEDIUM),
                            ..Default::default()
                        },
                    ));
                }
            }
            InlineSpan::Link { label, .. } => {
                full_text.push_str(label);
                if !label.is_empty() && !hidelinks {
                    highlights.push((
                        start..full_text.len(),
                        HighlightStyle {
                            color: Some(color(0x1d4ed8)),
                            underline: Some(UnderlineStyle {
                                thickness: px(1.0),
                                color: Some(color(0x1d4ed8)),
                                wavy: false,
                            }),
                            ..Default::default()
                        },
                    ));
                }
            }
            InlineSpan::Math(m) => {
                full_text.push_str(m);
                if !m.is_empty() {
                    highlights.push((
                        start..full_text.len(),
                        HighlightStyle {
                            font_style: Some(FontStyle::Italic),
                            color: Some(color(N950)),
                            ..Default::default()
                        },
                    ));
                }
            }
            InlineSpan::Superscript(t) | InlineSpan::Subscript(t) => {
                full_text.push_str(t);
            }
            InlineSpan::LatexLogo => {
                full_text.push_str("LaTeX");
            }
            InlineSpan::LineBreak => {
                full_text.push('\n');
            }
        }
    }

    StyledText::new(full_text).with_highlights(highlights)
}

fn split_spans_by_line(spans: &[InlineSpan]) -> Vec<Vec<InlineSpan>> {
    let mut lines = Vec::new();
    let mut cur = Vec::new();
    for s in spans {
        if matches!(s, InlineSpan::LineBreak) {
            lines.push(std::mem::take(&mut cur));
        } else {
            cur.push(s.clone());
        }
    }
    if !cur.is_empty() || lines.is_empty() {
        lines.push(cur);
    }
    lines
}

#[allow(clippy::too_many_arguments)]
fn render_doc_block(
    project_dir: &Path,
    block: &DocBlock,
    doc_style: &DocStyle,
    scale: f32,
    highlighted_heading: Option<&str>,
    idx: usize,
    force_italic: bool,
    centered: bool,
) -> AnyElement {
    let body_fs = (doc_style.base_font_size * 0.92 * scale).clamp(6.8, 20.0);
    let body_color = color(0x1b1c1e);

    match block {
        DocBlock::TitleBlock {
            title,
            author,
            date,
        } => {
            let title_fs = (15.5 * scale).clamp(11.0, 32.0);
            let sub_fs = (10.0 * scale).clamp(7.5, 20.0);
            div()
                .w_full()
                .min_w_0()
                .py(px(6.0 * scale))
                .mb(px(4.0 * scale))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.0 * scale))
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .text_center()
                        .font(font(FONT_SERIF))
                        .text_size(px(title_fs))
                        .font_weight(FontWeight::BOLD)
                        .text_color(color(N950))
                        .child(render_styled_spans(title, color(N950), false, doc_style.hidelinks)),
                )
                .when_some(author.as_ref(), |d, a| {
                    d.child(
                        div()
                            .w_full()
                            .min_w_0()
                            .text_center()
                            .font(font(FONT_SERIF))
                            .text_size(px(sub_fs))
                            .text_color(color(0x2d2f33))
                            .child(render_styled_spans(a, color(0x2d2f33), false, doc_style.hidelinks)),
                    )
                })
                .when_some(date.as_ref(), |d, dt| {
                    d.child(
                        div()
                            .w_full()
                            .min_w_0()
                            .text_center()
                            .font(font(FONT_SERIF))
                            .text_size(px(sub_fs * 0.92))
                            .text_color(color(N600))
                            .child(render_styled_spans(dt, color(N600), false, doc_style.hidelinks)),
                    )
                })
                .into_any_element()
        }
        DocBlock::Centered(inner) => div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(3.0 * scale))
            .children(inner.iter().enumerate().map(|(i, b)| {
                render_doc_block(
                    project_dir,
                    b,
                    doc_style,
                    scale,
                    highlighted_heading,
                    idx * 100 + i,
                    force_italic,
                    true,
                )
            }))
            .into_any_element(),
        DocBlock::Abstract(inner) => div()
            .w_full()
            .min_w_0()
            .px(px(18.0 * scale))
            .py(px(6.0 * scale))
            .flex()
            .flex_col()
            .gap(px(5.0 * scale))
            .child(
                div()
                    .w_full()
                    .text_center()
                    .font(font(FONT_SERIF))
                    .text_size(px(body_fs * 0.98))
                    .font_weight(FontWeight::BOLD)
                    .text_color(color(N950))
                    .child("Abstract"),
            )
            .children(inner.iter().enumerate().map(|(i, b)| {
                render_doc_block(
                    project_dir,
                    b,
                    doc_style,
                    scale * 0.95,
                    highlighted_heading,
                    idx * 100 + i,
                    false,
                    false,
                )
            }))
            .into_any_element(),
        DocBlock::Heading {
            title,
            spans,
            number,
            level,
            ..
        } => {
            let fs = match *level {
                0 => (body_fs * 1.55).clamp(11.0, 30.0),
                1 => (body_fs * 1.25).clamp(9.5, 24.0),
                2 => (body_fs * 1.12).clamp(8.5, 22.0),
                _ => (body_fs * 1.02).clamp(8.0, 20.0),
            };
            let is_highlighted = highlighted_heading
                .map(|h| h.trim_start_matches('*').eq_ignore_ascii_case(title.trim()))
                .unwrap_or(false);

            let mut display_spans = Vec::new();
            if let Some(num) = number {
                display_spans.push(InlineSpan::Text(format!("{num}  ")));
            }
            display_spans.extend(spans.iter().cloned());

            let has_rule = doc_style.section_has_rule && *level == 1;

            div()
                .id(ElementId::Name(format!("doc-h-{idx}").into()))
                .w_full()
                .min_w_0()
                .mt(px(4.0 * scale))
                .px(if is_highlighted { px(4.0) } else { px(0.0) })
                .rounded(px(4.0))
                .when(is_highlighted, |d| d.bg(color(0xfff4cc)))
                .flex()
                .flex_col()
                .gap(px(2.0 * scale))
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .font(font(FONT_SERIF))
                        .text_size(px(fs))
                        .font_weight(FontWeight::BOLD)
                        .text_color(color(N950))
                        .child(render_styled_spans(
                            &display_spans,
                            color(N950),
                            false,
                            doc_style.hidelinks,
                        )),
                )
                .when(has_rule, |d| d.child(div().w_full().h(px(1.0)).bg(color(N950))))
                .into_any_element()
        }
        DocBlock::Paragraph(spans) => {
            let has_mixed_sizes = spans
                .iter()
                .any(|s| (span_size_scale(s) - 1.0).abs() > 0.01);
            if has_mixed_sizes || centered {
                let lines = split_spans_by_line(spans);
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0 * scale))
                    .children(lines.into_iter().map(|line_spans| {
                        let line_scale = line_spans
                            .iter()
                            .map(span_size_scale)
                            .fold(1.0f32, |acc, s| if (s - 1.0).abs() > 0.01 { s.max(acc) } else { acc });
                        // If every span in this line is smaller than 1.0, use the max of their scales
                        let all_smaller = !line_spans.is_empty()
                            && line_spans.iter().all(|s| span_size_scale(s) < 1.0);
                        let effective_scale = if all_smaller {
                            line_spans.iter().map(span_size_scale).fold(0.0f32, f32::max)
                        } else {
                            line_scale
                        };
                        let fs = (body_fs * effective_scale).clamp(6.2, 34.0);
                        div()
                            .w_full()
                            .min_w_0()
                            .when(centered, |d| d.text_center())
                            .font(font(FONT_SERIF))
                            .text_size(px(fs))
                            .line_height(px(fs * 1.32))
                            .text_color(body_color)
                            .child(render_styled_spans(
                                &line_spans,
                                body_color,
                                force_italic,
                                doc_style.hidelinks,
                            ))
                    }))
                    .into_any_element()
            } else {
                div()
                    .w_full()
                    .min_w_0()
                    .font(font(FONT_SERIF))
                    .text_size(px(body_fs))
                    .line_height(px(body_fs * 1.38))
                    .text_color(body_color)
                    .child(render_styled_spans(
                        spans,
                        body_color,
                        force_italic,
                        doc_style.hidelinks,
                    ))
                    .into_any_element()
            }
        }
        DocBlock::DisplayMath { lines, number } => div()
            .w_full()
            .min_w_0()
            .py(px(4.0 * scale))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0 * scale))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(2.0 * scale))
                    .children(lines.iter().map(|line| {
                        div()
                            .max_w_full()
                            .min_w_0()
                            .font(font(FONT_SERIF))
                            .text_size(px(body_fs * 1.05))
                            .text_color(color(N950))
                            .child(line.clone())
                    })),
            )
            .when_some(*number, |d, num| {
                d.child(
                    div()
                        .flex_shrink_0()
                        .font(font(FONT_SERIF))
                        .text_size(px(body_fs * 0.95))
                        .text_color(color(N600))
                        .child(format!("({num})")),
                )
            })
            .into_any_element(),
        DocBlock::List {
            bullet,
            compact,
            indent_pt,
            items,
            ..
        } => {
            let pad_left = (*indent_pt * 0.7 * scale).clamp(0.0, 28.0);
            let item_gap = if *compact { 1.5 * scale } else { 3.5 * scale };
            div()
                .w_full()
                .min_w_0()
                .pl(px(pad_left))
                .flex()
                .flex_col()
                .gap(px(item_gap))
                .children(items.iter().enumerate().map(|(item_idx, item)| {
                    let marker_el = if let Some(lbl) = &item.label {
                        Some(
                            div()
                                .flex_shrink_0()
                                .font(font(FONT_SERIF))
                                .text_size(px(body_fs))
                                .font_weight(FontWeight::BOLD)
                                .text_color(body_color)
                                .child(render_styled_spans(
                                    lbl,
                                    body_color,
                                    false,
                                    doc_style.hidelinks,
                                )),
                        )
                    } else {
                        match bullet {
                            ListBullet::None => None,
                            ListBullet::Bullet => Some(
                                div()
                                    .flex_shrink_0()
                                    .min_w(px(10.0 * scale))
                                    .font(font(FONT_SERIF))
                                    .text_size(px(body_fs))
                                    .text_color(body_color)
                                    .child("•"),
                            ),
                            ListBullet::Dash => Some(
                                div()
                                    .flex_shrink_0()
                                    .min_w(px(10.0 * scale))
                                    .font(font(FONT_SERIF))
                                    .text_size(px(body_fs))
                                    .text_color(body_color)
                                    .child("–"),
                            ),
                            ListBullet::Asterisk => Some(
                                div()
                                    .flex_shrink_0()
                                    .min_w(px(10.0 * scale))
                                    .font(font(FONT_SERIF))
                                    .text_size(px(body_fs))
                                    .text_color(body_color)
                                    .child("*"),
                            ),
                            ListBullet::Numbered => Some(
                                div()
                                    .flex_shrink_0()
                                    .min_w(px(14.0 * scale))
                                    .font(font(FONT_SERIF))
                                    .text_size(px(body_fs))
                                    .text_color(body_color)
                                    .child(format!("{}.", item_idx + 1)),
                            ),
                            ListBullet::Custom(s) => Some(
                                div()
                                    .flex_shrink_0()
                                    .font(font(FONT_SERIF))
                                    .text_size(px(body_fs))
                                    .text_color(body_color)
                                    .child(s.clone()),
                            ),
                        }
                    };

                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .flex_row()
                        .items_start()
                        .when(marker_el.is_some(), |d| d.gap(px(5.0 * scale)))
                        .when_some(marker_el, |d, m| d.child(m))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(if *compact { 1.5 * scale } else { 3.0 * scale }))
                                .children(item.blocks.iter().enumerate().map(|(b_idx, b)| {
                                    render_doc_block(
                                        project_dir,
                                        b,
                                        doc_style,
                                        scale,
                                        highlighted_heading,
                                        idx * 1000 + item_idx * 20 + b_idx,
                                        force_italic,
                                        false,
                                    )
                                })),
                        )
                }))
                .into_any_element()
        }
        DocBlock::Quote(inner) => div()
            .w_full()
            .min_w_0()
            .pl(px(12.0 * scale))
            .pr(px(8.0 * scale))
            .py(px(3.0 * scale))
            .border_l_2()
            .border_color(color(N300))
            .flex()
            .flex_col()
            .gap(px(4.0 * scale))
            .children(inner.iter().enumerate().map(|(i, b)| {
                render_doc_block(
                    project_dir,
                    b,
                    doc_style,
                    scale,
                    highlighted_heading,
                    idx * 100 + i,
                    true,
                    false,
                )
            }))
            .into_any_element(),
        DocBlock::Verbatim(raw) => div()
            .w_full()
            .min_w_0()
            .p(px(8.0 * scale))
            .rounded(px(4.0))
            .bg(color(0xf4f4f5))
            .border_1()
            .border_color(color(0xe4e4e7))
            .overflow_hidden()
            .font(font(FONT_MONO))
            .text_size(px((body_fs * 0.88).clamp(6.5, 16.0)))
            .line_height(px(body_fs * 1.35))
            .text_color(color(0x18181b))
            .child(raw.clone())
            .into_any_element(),
        DocBlock::Theorem {
            kind,
            number,
            title,
            italic_body,
            qed,
            blocks,
        } => {
            let mut header = kind.clone();
            if let Some(n) = number {
                header.push_str(&format!(" {n}"));
            }
            if let Some(t) = title
                && !t.is_empty()
            {
                header.push_str(&format!(" ({t})"));
            }
            header.push('.');

            div()
                .w_full()
                .min_w_0()
                .my(px(2.0 * scale))
                .pl(px(10.0 * scale))
                .py(px(4.0 * scale))
                .border_l_2()
                .border_color(color(N600))
                .flex()
                .flex_col()
                .gap(px(4.0 * scale))
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .font(font(FONT_SERIF))
                        .text_size(px(body_fs))
                        .font_weight(FontWeight::BOLD)
                        .text_color(color(N950))
                        .child(header),
                )
                .children(blocks.iter().enumerate().map(|(i, b)| {
                    render_doc_block(
                        project_dir,
                        b,
                        doc_style,
                        scale,
                        highlighted_heading,
                        idx * 100 + i,
                        *italic_body,
                        false,
                    )
                }))
                .when(*qed, |d| {
                    d.child(
                        div()
                            .w_full()
                            .flex()
                            .justify_end()
                            .font(font(FONT_SERIF))
                            .text_size(px(body_fs))
                            .text_color(color(N950))
                            .child("□"),
                    )
                })
                .into_any_element()
        }
        DocBlock::Table {
            rows,
            col_alignments,
            has_vertical_borders,
            spread_fill,
        } => {
            let col_count = rows
                .iter()
                .map(|r| r.cells.len())
                .max()
                .unwrap_or(1)
                .max(col_alignments.len())
                .max(1);
            if *spread_fill && !*has_vertical_borders && col_count == 2 {
                return div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(1.5 * scale))
                    .children(rows.iter().map(|row| {
                        let left_spans = row.cells.first().cloned().unwrap_or_default();
                        let right_spans = row.cells.get(1).cloned().unwrap_or_default();
                        let left_scale = left_spans
                            .iter()
                            .map(span_size_scale)
                            .fold(1.0f32, f32::min);
                        let right_scale = right_spans
                            .iter()
                            .map(span_size_scale)
                            .fold(1.0f32, f32::min);
                        div()
                            .w_full()
                            .min_w_0()
                            .flex()
                            .flex_row()
                            .items_baseline()
                            .justify_between()
                            .gap(px(8.0 * scale))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font(font(FONT_SERIF))
                                    .text_size(px((body_fs * left_scale).clamp(6.2, 20.0)))
                                    .text_color(color(N950))
                                    .child(render_styled_spans(
                                        &left_spans,
                                        color(N950),
                                        false,
                                        doc_style.hidelinks,
                                    )),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .font(font(FONT_SERIF))
                                    .text_size(px((body_fs * right_scale).clamp(6.2, 20.0)))
                                    .text_color(color(N950))
                                    .child(render_styled_spans(
                                        &right_spans,
                                        color(N950),
                                        false,
                                        doc_style.hidelinks,
                                    )),
                            )
                    }))
                    .into_any_element();
            }

            div()
                .w_full()
                .min_w_0()
                .py(px(4.0 * scale))
                .flex()
                .justify_center()
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .when(*has_vertical_borders, |d| {
                            d.border_l_1().border_r_1().border_color(color(N950))
                        })
                        .flex()
                        .flex_col()
                        .children(rows.iter().enumerate().map(|(r_i, row)| {
                            div()
                                .w_full()
                                .min_w_0()
                                .flex()
                                .flex_row()
                                .when(row.top_rule || (r_i == 0 && *has_vertical_borders), |d| {
                                    d.border_t_1().border_color(color(N950))
                                })
                                .when(row.bottom_rule, |d| {
                                    d.border_b_1().border_color(color(N950))
                                })
                                .children((0..col_count).map(|c_i| {
                                    let cell_spans = row
                                        .cells
                                        .get(c_i)
                                        .cloned()
                                        .unwrap_or_default();
                                    let align = col_alignments
                                        .get(c_i)
                                        .copied()
                                        .unwrap_or(ColAlign::Center);
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .px(px(5.0 * scale))
                                        .py(px(3.5 * scale))
                                        .flex()
                                        .items_center()
                                        .when(align == ColAlign::Left, |d| d.justify_start())
                                        .when(align == ColAlign::Center, |d| d.justify_center())
                                        .when(align == ColAlign::Right, |d| d.justify_end())
                                        .when(*has_vertical_borders && c_i > 0, |d| {
                                            d.border_l_1().border_color(color(N950))
                                        })
                                        .font(font(FONT_SERIF))
                                        .text_size(px(body_fs * 0.9))
                                        .text_color(color(N950))
                                        .child(render_styled_spans(
                                            &cell_spans,
                                            color(N950),
                                            false,
                                            doc_style.hidelinks,
                                        ))
                                }))
                        })),
                )
                .into_any_element()
        }
        DocBlock::Caption { label, spans } => {
            let mut full = vec![InlineSpan::Bold(format!("{label}: "))];
            full.extend(spans.iter().cloned());
            div()
                .w_full()
                .min_w_0()
                .flex()
                .justify_center()
                .px(px(12.0 * scale))
                .font(font(FONT_SERIF))
                .text_size(px(body_fs * 0.9))
                .text_color(color(N600))
                .child(render_styled_spans(
                    &full,
                    color(N600),
                    false,
                    doc_style.hidelinks,
                ))
                .into_any_element()
        }
        DocBlock::Rule => div()
            .w_full()
            .h(px(1.0))
            .my(px(4.0 * scale))
            .bg(color(N300))
            .into_any_element(),
        DocBlock::VSpace(pt) => div()
            .w_full()
            .h(px((*pt * 0.7 * scale).clamp(1.0, 24.0)))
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
                .min_w_0()
                .flex()
                .flex_row()
                .items_start()
                .gap(px(14.0 * scale))
                .children(columns.into_iter().enumerate().map(|(c_idx, slice)| {
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(6.5 * scale))
                        .children(slice.iter().enumerate().map(|(b_idx, b)| {
                            render_doc_block(
                                project_dir,
                                b,
                                doc_style,
                                scale,
                                highlighted_heading,
                                idx * 100 + c_idx * 30 + b_idx,
                                force_italic,
                                false,
                            )
                        }))
                }))
                .into_any_element()
        }
        DocBlock::MinipageRow(cols) => div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0 * scale))
            .children(cols.iter().enumerate().map(|(c_idx, col_blocks)| {
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.0 * scale))
                    .children(col_blocks.iter().enumerate().map(|(b_idx, b)| {
                        render_doc_block(
                            project_dir,
                            b,
                            doc_style,
                            scale,
                            highlighted_heading,
                            idx * 100 + c_idx * 10 + b_idx,
                            force_italic,
                            false,
                        )
                    }))
            }))
            .into_any_element(),
        DocBlock::Image { path } => {
            let full = project_dir.join(path);
            if full.exists() {
                div()
                    .w_full()
                    .min_w_0()
                    .max_w(px(260.0 * scale))
                    .max_h(px(200.0 * scale))
                    .flex()
                    .justify_center()
                    .border_1()
                    .border_color(color(N200))
                    .overflow_hidden()
                    .child(img(full).max_w_full().max_h(px(198.0 * scale)))
                    .into_any_element()
            } else {
                div()
                    .w_full()
                    .min_w_0()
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
        DocBlock::TikzCd { rows, arrows, .. } => {
            render_tikzcd_preview(rows, arrows, scale).into_any_element()
        }
    }
}

fn dir_to_arrow_glyph(dir: &str) -> &'static str {
    match dir.trim() {
        "r" | "rr" => "→",
        "l" | "ll" => "←",
        "d" | "dd" => "↓",
        "u" | "uu" => "↑",
        "dr" | "drr" | "ddr" => "↘",
        "dl" | "dll" | "ddl" => "↙",
        "ur" | "urr" | "uur" => "↗",
        "ul" | "ull" | "uul" => "↖",
        _ => "→",
    }
}

fn render_tikzcd_preview(
    rows: &[Vec<String>],
    arrows: &[(usize, usize, String, String)],
    scale: f32,
) -> Div {
    let fs = (7.8 * scale).clamp(6.0, 15.0);
    if rows.is_empty() {
        return div()
            .w_full()
            .min_w_0()
            .p(px(4.0 * scale))
            .font(font(FONT_SERIF))
            .text_size(px(fs))
            .text_color(color(N600))
            .child("[tikzcd diagram]");
    }

    let max_cols = rows.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
    div()
        .w_full()
        .min_w_0()
        .p(px(4.0 * scale))
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(px(3.0 * scale))
        .font(font(FONT_SERIF))
        .text_size(px(fs))
        .text_color(color(N950))
        .children(rows.iter().enumerate().map(|(r_i, row)| {
            div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(2.0 * scale))
                .children((0..max_cols).map(|c_i| {
                    let node_txt = row.get(c_i).map(String::as_str).unwrap_or("");
                    let cell_arrows: Vec<String> = arrows
                        .iter()
                        .filter(|(ar, ac, _, _)| *ar == r_i && *ac == c_i)
                        .map(|(_, _, dir, lbl)| {
                            let glyph = dir_to_arrow_glyph(dir);
                            if lbl.is_empty() {
                                glyph.to_string()
                            } else {
                                format!("{glyph}{lbl}")
                            }
                        })
                        .collect();
                    let label = if cell_arrows.is_empty() {
                        node_txt.to_string()
                    } else if node_txt.is_empty() {
                        cell_arrows.join(" ")
                    } else {
                        format!("{node_txt} {}", cell_arrows.join(" "))
                    };
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .justify_center()
                        .child(label)
                }))
        }))
}
