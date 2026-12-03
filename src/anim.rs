use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, Div, ElementId, Styled, ease_out_quint, prelude::*, px,
};

pub fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t.clamp(0.0, 1.0)
}

#[inline(never)]
pub fn fade_in(id: impl Into<ElementId>, duration_ms: u64, el: Div) -> AnyElement {
    el.with_animation(
        id,
        Animation::new(Duration::from_millis(duration_ms)).with_easing(ease_out_quint()),
        |this, t| this.opacity(t),
    )
    .into_any_element()
}

#[inline(never)]
pub fn slide_up_fade(
    id: impl Into<ElementId>,
    duration_ms: u64,
    offset_px: f32,
    el: Div,
) -> AnyElement {
    el.with_animation(
        id,
        Animation::new(Duration::from_millis(duration_ms)).with_easing(ease_out_quint()),
        move |this, t| this.opacity(t).mt(px(lerp(offset_px, 0.0, t))),
    )
    .into_any_element()
}

#[inline(never)]
pub fn slide_down_fade(
    id: impl Into<ElementId>,
    duration_ms: u64,
    offset_px: f32,
    el: Div,
) -> AnyElement {
    el.with_animation(
        id,
        Animation::new(Duration::from_millis(duration_ms)).with_easing(ease_out_quint()),
        move |this, t| this.opacity(t).mt(px(lerp(-offset_px, 0.0, t))),
    )
    .into_any_element()
}

#[inline(never)]
pub fn slide_from_top_abs(
    id: impl Into<ElementId>,
    duration_ms: u64,
    target_top_px: f32,
    slide_px: f32,
    el: Div,
) -> AnyElement {
    el.with_animation(
        id,
        Animation::new(Duration::from_millis(duration_ms)).with_easing(ease_out_quint()),
        move |this, t| {
            this.top(px(lerp(target_top_px - slide_px, target_top_px, t)))
                .opacity(t)
        },
    )
    .into_any_element()
}

#[inline(never)]
pub fn slide_from_bottom_abs(
    id: impl Into<ElementId>,
    duration_ms: u64,
    target_bottom_px: f32,
    slide_px: f32,
    el: Div,
) -> AnyElement {
    el.with_animation(
        id,
        Animation::new(Duration::from_millis(duration_ms)).with_easing(ease_out_quint()),
        move |this, t| {
            this.bottom(px(lerp(target_bottom_px - slide_px, target_bottom_px, t)))
                .opacity(t)
        },
    )
    .into_any_element()
}

#[inline(never)]
pub fn expand_width_fade(
    id: impl Into<ElementId>,
    duration_ms: u64,
    target_w: f32,
    el: Div,
) -> AnyElement {
    el.overflow_hidden()
        .with_animation(
            id,
            Animation::new(Duration::from_millis(duration_ms)).with_easing(ease_out_quint()),
            move |this, t| this.w(px(target_w * (0.3 + 0.7 * t))).opacity(t),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lerp_interpolates_endpoints_and_midpoint() {
        assert!((lerp(10.0, 30.0, 0.0) - 10.0).abs() < 1e-6);
        assert!((lerp(10.0, 30.0, 0.5) - 20.0).abs() < 1e-6);
        assert!((lerp(10.0, 30.0, 1.0) - 30.0).abs() < 1e-6);
        assert!((lerp(10.0, 30.0, -0.5) - 10.0).abs() < 1e-6);
        assert!((lerp(10.0, 30.0, 1.5) - 30.0).abs() < 1e-6);
    }

    #[test]
    fn ease_out_quint_stays_in_unit_range() {
        let ease = ease_out_quint();
        assert!((ease(0.0) - 0.0).abs() < 1e-6);
        assert!((ease(1.0) - 1.0).abs() < 1e-6);
        for i in 0..=20 {
            let v = ease(i as f32 / 20.0);
            assert!((0.0..=1.0).contains(&v), "out of range: {v}");
        }
    }
}
