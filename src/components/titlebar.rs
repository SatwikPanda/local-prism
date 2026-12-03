use gpui::{Div, Window, WindowControlArea, div, prelude::*, px};

use crate::assets::icon;
use crate::theme::{BG_APP, N100, N200, color, color_alpha};

pub const TITLEBAR_HEIGHT: f32 = 32.0;

pub fn render_titlebar(window: &Window) -> Div {
    let is_maximized = window.is_maximized();

    let min_btn = div()
        .id("window-minimize")
        .w(px(46.0))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .window_control_area(WindowControlArea::Min)
        .hover(|s| s.bg(color_alpha(0xffffff14)))
        .active(|s| s.bg(color_alpha(0xffffff0c)))
        .child(icon("window_minimize", 11.0, color(N200)));

    #[cfg(not(target_os = "windows"))]
    let min_btn = min_btn.on_click(|_, window, _| window.minimize_window());

    let max_btn = div()
        .id("window-maximize")
        .w(px(46.0))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .window_control_area(WindowControlArea::Max)
        .hover(|s| s.bg(color_alpha(0xffffff14)))
        .active(|s| s.bg(color_alpha(0xffffff0c)))
        .child(icon(
            if is_maximized {
                "window_restore"
            } else {
                "window_maximize"
            },
            11.0,
            color(N200),
        ));

    #[cfg(not(target_os = "windows"))]
    let max_btn = max_btn.on_click(|_, window, _| window.zoom_window());

    let close_btn = div()
        .id("window-close")
        .w(px(46.0))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .window_control_area(WindowControlArea::Close)
        .hover(|s| s.bg(color(0xc42b1c)))
        .active(|s| s.bg(color(0x9e2115)))
        .child(icon("window_close", 11.0, color(N100)));

    #[cfg(not(target_os = "windows"))]
    let close_btn = close_btn.on_click(|_, window, _| window.remove_window());

    div()
        .h(px(TITLEBAR_HEIGHT))
        .w_full()
        .flex_shrink_0()
        .bg(color(BG_APP))
        .flex()
        .flex_row()
        .items_center()
        .child(
            div()
                .flex_1()
                .h_full()
                .when(!is_maximized, |d| d.pt(px(4.0)))
                .child(div().size_full().window_control_area(WindowControlArea::Drag)),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .h_full()
                .flex_shrink_0()
                .child(min_btn)
                .child(max_btn)
                .child(close_btn),
        )
}
