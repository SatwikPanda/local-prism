use std::sync::OnceLock;

use gpui::{BoxShadow, Hsla, Pixels, point, px, rgb, rgba};

pub const FONT_UI_DEFAULT: &str = "DM Sans";
pub const FONT_MONO: &str = "Consolas";
pub const FONT_SERIF: &str = "Georgia";

static UI_FONT_FAMILY: OnceLock<String> = OnceLock::new();

pub fn resolve_ui_font_family(available_fonts: &[String]) -> String {
    for candidate in ["DM Sans", "DM Sans 14pt", "DM Sans 9pt"] {
        if let Some(found) = available_fonts.iter().find(|name| name.as_str() == candidate) {
            return found.clone();
        }
    }
    if let Some(found) = available_fonts
        .iter()
        .find(|name| name.to_ascii_lowercase().starts_with("dm sans"))
    {
        return found.clone();
    }
    FONT_UI_DEFAULT.to_string()
}

pub fn init_ui_font_family(available_fonts: &[String]) {
    let _ = UI_FONT_FAMILY.set(resolve_ui_font_family(available_fonts));
}

pub fn ui_font_family() -> &'static str {
    UI_FONT_FAMILY
        .get()
        .map(String::as_str)
        .unwrap_or(FONT_UI_DEFAULT)
}

// Neutral palette (from live https://prism.openai.com/)
pub const N50: u32 = 0xffffff;
pub const N100: u32 = 0xf1f1f1;
pub const N150: u32 = 0xe2e2e2;
pub const N200: u32 = 0xcacbcc;
pub const N300: u32 = 0xaeafb1;
pub const N400: u32 = 0x8b9094;
pub const N450: u32 = 0x737373;
pub const N500: u32 = 0x4e5355;
pub const N600: u32 = 0x3a3f41;
pub const N700: u32 = 0x28292a;
pub const N750: u32 = 0x222324;
pub const N800: u32 = 0x1d1e1f;
pub const N900: u32 = 0x151617;
pub const N950: u32 = 0x000000;

// Semantic surfaces
pub const BG_APP: u32 = N900;
pub const BG_CODE: u32 = N950;
pub const BG_PANEL: u32 = N800;
pub const BG_ACTIVE: u32 = N700;
pub const BG_HOVER: u32 = N750;
pub const BG_PREVIEW: u32 = N50;
pub const BG_PREVIEW_SURROUND: u32 = 0xf5f5f7;
pub const BORDER_PREVIEW: u32 = N100;
pub const BORDER_CODE: u32 = N800;
pub const BORDER_DIVIDER: u32 = N700;
pub const BORDER_INPUT: u32 = N600;

// Tools pill button (brand deep navy + cyan)
pub const TOOLS_BG: u32 = 0x001348;
pub const TOOLS_BG_HOVER: u32 = 0x092a74;
pub const TOOLS_TEXT: u32 = 0xade8f0;

// Text colors
pub const TEXT_PRIMARY: u32 = N50;
pub const TEXT_SECONDARY: u32 = N300;
pub const TEXT_TERTIARY: u32 = N400;
pub const TEXT_PLACEHOLDER: u32 = N450;
pub const TEXT_EDITOR_HINT: u32 = N500;

// Status & accents
pub const ACCENT_WARNING: u32 = 0xffb200;
pub const ACCENT_ERROR: u32 = 0xff3d2f;
#[allow(dead_code)]
pub const ACCENT_SUCCESS: u32 = 0x009f20;
pub const AVATAR_RED: u32 = 0xe62315;

// LaTeX Monaco syntax colors
pub const SYNTAX_PLAIN: u32 = 0xe2e2e2;
pub const SYNTAX_COMMAND: u32 = 0xe8b85c;
pub const SYNTAX_MATH: u32 = 0xc98bdb;
pub const SYNTAX_COMMENT: u32 = 0x888888;
pub const SYNTAX_OPTION: u32 = 0xa3d9c2;
pub const SYNTAX_DELIM: u32 = 0xdcdcdc;

#[inline]
pub fn color(hex: u32) -> Hsla {
    rgb(hex).into()
}

#[inline]
pub fn color_alpha(hex_rgba: u32) -> Hsla {
    rgba(hex_rgba).into()
}

pub fn menu_shadow() -> Vec<BoxShadow> {
    vec![
        BoxShadow {
            color: rgba(0x0000005c).into(),
            offset: point(px(0.0), px(1.0)),
            blur_radius: px(2.0),
            spread_radius: px(0.0),
        },
        BoxShadow {
            color: rgba(0x0000006b).into(),
            offset: point(px(0.0), px(8.0)),
            blur_radius: px(16.0),
            spread_radius: px(0.0),
        },
    ]
}

pub fn dock_shadow() -> Vec<BoxShadow> {
    vec![
        BoxShadow {
            color: rgba(0x0000008c).into(),
            offset: point(px(0.0), px(10.0)),
            blur_radius: px(30.0),
            spread_radius: px(0.0),
        },
        BoxShadow {
            color: rgba(0x00000059).into(),
            offset: point(px(0.0), px(2.0)),
            blur_radius: px(10.0),
            spread_radius: px(0.0),
        },
    ]
}

pub fn active_tab_shadow() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: rgba(0xffffff2e).into(),
        offset: point(px(0.0), px(0.0)),
        blur_radius: px(12.0),
        spread_radius: px(0.0),
    }]
}

pub fn paper_shadow() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: rgba(0x0000001c).into(),
        offset: point(px(0.0), px(4.0)),
        blur_radius: px(18.0),
        spread_radius: px(0.0),
    }]
}

pub fn radius_pill() -> Pixels {
    px(9999.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_ui_font_family_prefers_dm_sans_variants() {
        assert_eq!(
            resolve_ui_font_family(&["Arial".into(), "DM Sans".into(), "DM Sans 9pt".into()]),
            "DM Sans"
        );
        assert_eq!(
            resolve_ui_font_family(&["Segoe UI".into(), "DM Sans 9pt".into(), "DM Sans 14pt".into()]),
            "DM Sans 14pt"
        );
        assert_eq!(
            resolve_ui_font_family(&["Segoe UI".into(), "DM Sans 9pt".into()]),
            "DM Sans 9pt"
        );
        assert_eq!(
            resolve_ui_font_family(&["Segoe UI".into(), "DM Sans Optical".into()]),
            "DM Sans Optical"
        );
        assert_eq!(resolve_ui_font_family(&[]), "DM Sans");
    }
}
