use gpui::{
    AnyElement, Context, Div, Focusable, FontWeight, MouseButton, div, img, prelude::*, px,
};

use crate::services::ai::parse_http_url;
use crate::ui::anim;
use crate::app::{AppScreen, PrismApp};
use crate::ui::assets::{icon, provider_color_image};
use crate::models::{AiProvider, PageSize, PreviewLayout, TexEngine, is_image_file};
use crate::ui::smooth_scroll::smooth_scroll_y;
use crate::ui::theme::{
    ACCENT_ERROR, ACCENT_SUCCESS, ACCENT_WARNING, N50, N150, TEXT_PRIMARY, TEXT_SECONDARY,
    TEXT_TERTIARY, color, color_alpha, menu_shadow, radius_pill,
};

const RAIL_BG: u32 = 0x141518;
const BODY_BG: u32 = 0x0b0c0e;
const CARD_BG: u32 = 0x101114;
const CARD_BORDER: u32 = 0x22242a;
const ROW_DIVIDER: u32 = 0x1d1f24;
const INPUT_BG: u32 = 0x14161a;
const INPUT_BORDER: u32 = 0x292c34;
const NAV_ACTIVE_BG: u32 = 0x26282e;
const NAV_HOVER_BG: u32 = 0x1c1e23;
const SEGMENT_TRACK_BG: u32 = 0x16181c;
const SEGMENT_ACTIVE_BG: u32 = 0x2d313b;
const CARD_ACTIVE_BG: u32 = 0x0f1829;
const CARD_ACTIVE_BORDER: u32 = 0x2c4a7a;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Models,
    Export,
    Project,
}

impl SettingsTab {
    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Models => "Models",
            Self::Export => "Export & Paths",
            Self::Project => "Active Project",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::General => "Configure LaTeX compilation defaults, preview layout, and editor behavior.",
            Self::Models => "Connect any AI provider, custom endpoint, or local model server.",
            Self::Export => "Configure default folders for exported project files and compiled PDFs.",
            Self::Project => "Manage compiler settings, main file, and exports for the open project.",
        }
    }

    fn search_keywords(self) -> &'static str {
        match self {
            Self::General => "general app defaults tex engine pdflatex xelatex lualatex page size letter a4 layout segmented continuous word wrap storage",
            Self::Models => "models ai provider gemini openai openrouter groq deepseek anthropic claude ollama local api key endpoint url temperature tokens context system prompt",
            Self::Export => "export paths folder directory pdf download save",
            Self::Project => "project active main file engine compile export pdf",
        }
    }
}

fn contains_ci(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    haystack
        .to_ascii_lowercase()
        .contains(&needle.to_ascii_lowercase())
}

fn section_heading(title: &'static str, subtitle: Option<&'static str>) -> Div {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(3.0))
        .child(
            div()
                .text_size(px(14.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(TEXT_PRIMARY))
                .child(title),
        )
        .when_some(subtitle, |d, sub| {
            d.child(
                div()
                    .text_size(px(12.0))
                    .text_color(color(TEXT_TERTIARY))
                    .child(sub),
            )
        })
}

fn grouped_card() -> Div {
    div()
        .w_full()
        .min_w_0()
        .rounded(px(12.0))
        .bg(color(CARD_BG))
        .border_1()
        .border_color(color(CARD_BORDER))
        .overflow_hidden()
        .flex()
        .flex_col()
}

fn grouped_row(with_bottom_border: bool) -> Div {
    div()
        .w_full()
        .min_w_0()
        .px(px(16.0))
        .py(px(13.0))
        .when(with_bottom_border, |d| {
            d.border_b_1().border_color(color(ROW_DIVIDER))
        })
        .flex()
        .flex_col()
        .gap(px(10.0))
}

fn row_header_between(title: &'static str, desc: impl Into<String>) -> Div {
    let desc_str: String = desc.into();
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(14.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color(TEXT_PRIMARY))
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(color(TEXT_TERTIARY))
                        .child(desc_str),
                ),
        )
}

fn segmented_track() -> Div {
    div()
        .flex_shrink_0()
        .p(px(3.0))
        .rounded(radius_pill())
        .bg(color(SEGMENT_TRACK_BG))
        .border_1()
        .border_color(color(0x262830))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(2.0))
}

fn segment_item(
    id: impl Into<gpui::ElementId>,
    label: impl Into<String>,
    active: bool,
) -> gpui::Stateful<Div> {
    let label_str: String = label.into();
    div()
        .id(id)
        .h(px(26.0))
        .px(px(11.0))
        .rounded(radius_pill())
        .when(active, |d| d.bg(color(SEGMENT_ACTIVE_BG)))
        .when(!active, |d| d.hover(|s| s.bg(color(NAV_HOVER_BG))))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_size(px(12.0))
        .font_weight(if active {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .text_color(color(if active { TEXT_PRIMARY } else { TEXT_TERTIARY }))
        .child(label_str)
}

fn chip_button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<String>,
    active: bool,
) -> gpui::Stateful<Div> {
    let label_str: String = label.into();
    div()
        .id(id)
        .h(px(28.0))
        .px(px(11.0))
        .rounded(radius_pill())
        .border_1()
        .border_color(color(if active { CARD_ACTIVE_BORDER } else { INPUT_BORDER }))
        .bg(color(if active { CARD_ACTIVE_BG } else { SEGMENT_TRACK_BG }))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(!active, |d| d.hover(|s| s.bg(color(NAV_HOVER_BG))))
        .text_size(px(12.0))
        .font_weight(if active {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .text_color(color(if active { TEXT_PRIMARY } else { TEXT_SECONDARY }))
        .child(label_str)
}

pub fn render_settings_modal(
    app: &PrismApp,
    window_width: f32,
    window_height: f32,
    cx: &mut Context<PrismApp>,
) -> Option<AnyElement> {
    if !app.settings_open {
        return None;
    }

    let modal_w = (window_width - 56.0).clamp(680.0, 920.0);
    let modal_h = (window_height - 56.0).clamp(480.0, 660.0);

    let search_q = app.settings_search_input.read(cx).text().trim().to_string();
    let search_focus = app.settings_search_input.focus_handle(cx);
    let active_pid = match &app.screen {
        AppScreen::Workspace(w) => Some(w.project.summary.id.as_str()),
        AppScreen::Dashboard => None,
    };

    let nav_tabs = [SettingsTab::General, SettingsTab::Models, SettingsTab::Export];
    let visible_tabs: Vec<SettingsTab> = nav_tabs
        .into_iter()
        .filter(|t| {
            search_q.is_empty()
                || contains_ci(t.label(), &search_q)
                || contains_ci(t.search_keywords(), &search_q)
        })
        .collect();

    let visible_projects: Vec<_> = app
        .projects
        .iter()
        .filter(|p| search_q.is_empty() || contains_ci(&p.name, &search_q))
        .take(6)
        .collect();

    let nav_rail = div()
        .w(px(216.0))
        .flex_shrink_0()
        .h_full()
        .bg(color(RAIL_BG))
        .border_r_1()
        .border_color(color(CARD_BORDER))
        .p(px(14.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
        // Search pill
        .child(
            div()
                .w_full()
                .min_w_0()
                .h(px(34.0))
                .px(px(11.0))
                .rounded(radius_pill())
                .bg(color(BODY_BG))
                .border_1()
                .border_color(color(CARD_BORDER))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(7.0))
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    window.focus(&search_focus);
                })
                .child(icon("search", 13.0, color(TEXT_TERTIARY)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .child(app.settings_search_input.clone()),
                ),
        )
        // Nav sections
        .child(
            smooth_scroll_y(
                "settings-nav-scroll",
                app.smooth_scrolls.get("settings-nav-scroll"),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .px(px(10.0))
                                    .pb(px(4.0))
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(color(TEXT_TERTIARY))
                                    .child("Settings"),
                            )
                            .children(visible_tabs.into_iter().enumerate().map(|(idx, tab)| {
                                let active = app.settings_tab == tab;
                                div()
                                    .id(("settings-nav-tab", idx))
                                    .h(px(33.0))
                                    .px(px(10.0))
                                    .rounded(px(8.0))
                                    .when(active, |d| d.bg(color(NAV_ACTIVE_BG)))
                                    .when(!active, |d| d.hover(|s| s.bg(color(NAV_HOVER_BG))))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.settings_tab = tab;
                                            if tab == SettingsTab::Models
                                                && !this
                                                    .settings_discovered_models
                                                    .contains_key(&this.settings.ai_provider)
                                            {
                                                this.fetch_models_for_settings(cx);
                                            }
                                            cx.notify();
                                        }),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .font_weight(if active {
                                                FontWeight::MEDIUM
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .text_color(color(if active {
                                                TEXT_PRIMARY
                                            } else {
                                                TEXT_SECONDARY
                                            }))
                                            .child(tab.label()),
                                    )
                                    .when(tab == SettingsTab::Models, |d| {
                                        d.child(
                                            div()
                                                .size(px(6.0))
                                                .rounded(radius_pill())
                                                .bg(color(if app.ai_configured {
                                                    ACCENT_SUCCESS
                                                } else {
                                                    ACCENT_WARNING
                                                })),
                                        )
                                    })
                            })),
                    )
                    .when(!visible_projects.is_empty(), |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .px(px(10.0))
                                        .pb(px(4.0))
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(color(TEXT_TERTIARY))
                                        .child("Projects"),
                                )
                                .children(visible_projects.into_iter().enumerate().map(|(idx, p)| {
                                    let is_open = active_pid == Some(p.id.as_str());
                                    let active = is_open && app.settings_tab == SettingsTab::Project;
                                    let pid = p.id.clone();
                                    div()
                                        .id(("settings-nav-proj", idx))
                                        .h(px(32.0))
                                        .px(px(10.0))
                                        .rounded(px(8.0))
                                        .when(active, |d| d.bg(color(NAV_ACTIVE_BG)))
                                        .when(!active, |d| d.hover(|s| s.bg(color(NAV_HOVER_BG))))
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(6.0))
                                        .cursor_pointer()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, window, cx| {
                                                cx.stop_propagation();
                                                if !is_open {
                                                    this.open_project(&pid, window, cx);
                                                }
                                                this.settings_tab = SettingsTab::Project;
                                                cx.notify();
                                            }),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .overflow_hidden()
                                                .text_size(px(12.5))
                                                .text_color(color(if is_open {
                                                    TEXT_PRIMARY
                                                } else {
                                                    TEXT_SECONDARY
                                                }))
                                                .child(p.name.clone()),
                                        )
                                        .when(is_open, |d| {
                                            d.child(
                                                div()
                                                    .flex_shrink_0()
                                                    .text_size(px(10.5))
                                                    .text_color(color(TEXT_TERTIARY))
                                                    .child("open"),
                                            )
                                        })
                                })),
                        )
                    }),
            )
            .flex_1()
            .min_w_0(),
        );

    let body = match app.settings_tab {
        SettingsTab::General => render_general_tab(app, cx),
        SettingsTab::Models => render_models_tab(app, cx),
        SettingsTab::Export => render_export_tab(app, cx),
        SettingsTab::Project => render_project_tab(app, cx),
    };

    let content_column = div()
        .flex_1()
        .min_w_0()
        .h_full()
        .bg(color(BODY_BG))
        .overflow_hidden()
        .flex()
        .flex_col()
        .justify_between()
        // Top header
        .child(
            div()
                .w_full()
                .min_w_0()
                .px(px(32.0))
                .pt(px(22.0))
                .pb(px(12.0))
                .flex()
                .flex_row()
                .items_start()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(20.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(color(TEXT_PRIMARY))
                                .child(app.settings_tab.label()),
                        )
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(color(TEXT_TERTIARY))
                                .child(app.settings_tab.subtitle()),
                        ),
                )
                .child(
                    div()
                        .id("settings-close-x")
                        .flex_shrink_0()
                        .size(px(30.0))
                        .rounded(radius_pill())
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(color(NAV_HOVER_BG)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.close_settings(cx);
                            }),
                        )
                        .child(icon("close", 15.0, color(TEXT_SECONDARY))),
                ),
        )
        // Scrollable body
        .child(
            smooth_scroll_y(
                "settings-scroll-body",
                app.smooth_scrolls.get("settings-scroll-body"),
                div()
                    .px(px(32.0))
                    .pb(px(24.0))
                    .flex()
                    .flex_col()
                    .gap(px(22.0))
                    .child(body),
            )
            .flex_1()
            .min_w_0()
            .w_full(),
        )
        // Clean footer
        .child(
            div()
                .w_full()
                .min_w_0()
                .h(px(58.0))
                .px(px(32.0))
                .border_t_1()
                .border_color(color(ROW_DIVIDER))
                .flex()
                .flex_row()
                .items_center()
                .justify_end()
                .gap(px(10.0))
                .child(
                    div()
                        .id("settings-cancel-btn")
                        .h(px(32.0))
                        .px(px(14.0))
                        .rounded(radius_pill())
                        .bg(color(SEGMENT_TRACK_BG))
                        .border_1()
                        .border_color(color(INPUT_BORDER))
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(color(NAV_HOVER_BG)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.close_settings(cx);
                            }),
                        )
                        .text_size(px(12.5))
                        .text_color(color(TEXT_PRIMARY))
                        .child("Cancel"),
                )
                .child(
                    div()
                        .id("settings-save-btn")
                        .h(px(32.0))
                        .px(px(16.0))
                        .rounded(radius_pill())
                        .bg(color(N50))
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(color(N150)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.save_settings_from_modal(cx);
                            }),
                        )
                        .text_size(px(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(0x0b0c0e))
                        .child("Save changes"),
                ),
        );

    let card = div()
        .w(px(modal_w))
        .h(px(modal_h))
        .rounded(px(16.0))
        .bg(color(BODY_BG))
        .border_1()
        .border_color(color(CARD_BORDER))
        .shadow(menu_shadow())
        .overflow_hidden()
        .flex()
        .flex_row()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .child(nav_rail)
        .child(content_column);

    let backdrop = div()
        .absolute()
        .inset_0()
        .bg(color_alpha(0x000000b2))
        .flex()
        .items_center()
        .justify_center()
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_settings(cx);
            }),
        )
        .child(anim::slide_up_fade("settings-card-anim", 180, 12.0, card));

    Some(anim::fade_in("settings-backdrop-anim", 140, backdrop))
}

fn render_models_tab(app: &PrismApp, cx: &mut Context<PrismApp>) -> Div {
    let provider = app.settings.ai_provider;
    let providers = AiProvider::all();
    let current_model = app
        .settings_custom_model_input
        .read(cx)
        .text()
        .trim()
        .to_string();
    let current_key = app.settings_api_key_input.read(cx).text().trim().to_string();
    let current_url_raw = app.settings_base_url_input.read(cx).text().trim().to_string();
    let effective_url = if current_url_raw.is_empty() {
        provider.default_base_url().to_string()
    } else {
        current_url_raw
    };
    let url_parsed = parse_http_url(&effective_url);
    let is_local_host = url_parsed
        .as_ref()
        .map(|p| {
            matches!(
                p.host.to_ascii_lowercase().as_str(),
                "localhost" | "127.0.0.1" | "::1"
            )
        })
        .unwrap_or(false);
    let key_satisfied = !provider.requires_api_key() || !current_key.is_empty() || is_local_host;

    let key_focus = app.settings_api_key_input.focus_handle(cx);
    let model_focus = app.settings_custom_model_input.focus_handle(cx);
    let base_url_focus = app.settings_base_url_input.focus_handle(cx);
    let sys_focus = app.settings_system_prompt_input.focus_handle(cx);

    let discovered = app
        .settings_discovered_models
        .get(&provider)
        .map(|v| v.as_slice())
        .unwrap_or(&[]);
    let exact_match = discovered.iter().any(|m| m.id == current_model);
    let filtered_models: Vec<_> = if current_model.is_empty() || exact_match {
        discovered.iter().take(60).collect()
    } else {
        let q = current_model.to_ascii_lowercase();
        discovered
            .iter()
            .filter(|m| {
                m.id.to_ascii_lowercase().contains(&q)
                    || m.display_name
                        .as_deref()
                        .map(|d| d.to_ascii_lowercase().contains(&q))
                        .unwrap_or(false)
            })
            .take(60)
            .collect()
    };

    let temps: &[(&str, f32)] = &[
        ("0.2", 0.2),
        ("0.4", 0.4),
        ("0.7", 0.7),
        ("1.0", 1.0),
    ];
    let token_opts: &[(&str, Option<u32>)] = &[
        ("Auto", None),
        ("2048", Some(2048)),
        ("4096", Some(4096)),
        ("8192", Some(8192)),
    ];

    // Larger borderless square provider tiles with identical rounded corners:
    // full official color when selected, black & white monochrome when unselected.
    let provider_logo_tile = |p: AiProvider, idx: usize| {
        let active = provider == p;
        let base = div()
            .id(("set-ai-provider", idx))
            .size(px(68.0))
            .flex_shrink_0()
            .rounded(px(16.0))
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.select_settings_ai_provider(p, cx);
                }),
            );
        if active {
            let (bg_hex, logo_sz) = match p {
                AiProvider::Gemini => (0xffffff, 44.0),
                AiProvider::OpenAiCompatible => (0x10a37f, 40.0),
                AiProvider::Anthropic => (0xfaf5ef, 42.0),
                AiProvider::Ollama => (0x0268ca, 44.0),
            };
            base.bg(color(bg_hex))
                .child(img(provider_color_image(p)).size(px(logo_sz)))
        } else {
            base.bg(color(0x1b1d22))
                .hover(|s| s.bg(color(0x252830)))
                .child(icon(p.logo_icon(), 36.0, color(0x9ca3af)))
        }
    };

    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(22.0))
        // 1. Borderless square provider selector row
        .child(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(section_heading("Provider", None))
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(14.0))
                        .children(
                            providers
                                .into_iter()
                                .enumerate()
                                .map(|(idx, p)| provider_logo_tile(p, idx)),
                        ),
                ),
        )
        // 2. Connection grouped card
        .child(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(section_heading("Connection", None))
                .child(
                    grouped_card()
                        // Base URL row
                        .child(
                            grouped_row(true)
                                .child(
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(10.0))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .flex()
                                                .flex_col()
                                                .gap(px(2.0))
                                                .child(
                                                    div()
                                                        .text_size(px(13.5))
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(color(TEXT_PRIMARY))
                                                        .child("API Endpoint (Base URL)"),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(12.0))
                                                        .text_color(color(TEXT_TERTIARY))
                                                        .child("Override to route through proxies, OpenRouter, Groq, or local servers."),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .id("set-reset-base-url")
                                                .flex_shrink_0()
                                                .h(px(28.0))
                                                .px(px(10.0))
                                                .rounded(radius_pill())
                                                .bg(color(SEGMENT_TRACK_BG))
                                                .border_1()
                                                .border_color(color(INPUT_BORDER))
                                                .flex()
                                                .items_center()
                                                .cursor_pointer()
                                                .hover(|s| s.bg(color(NAV_HOVER_BG)))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|this, _, _, cx| {
                                                        cx.stop_propagation();
                                                        let def = this
                                                            .settings
                                                            .ai_provider
                                                            .default_base_url()
                                                            .to_string();
                                                        this.settings.ai_base_url.clear();
                                                        this.settings_base_url_input
                                                            .update(cx, |ti, cx| ti.set_text(def, cx));
                                                        this.fetch_models_for_settings(cx);
                                                        cx.notify();
                                                    }),
                                                )
                                                .text_size(px(11.5))
                                                .text_color(color(TEXT_SECONDARY))
                                                .child("Reset"),
                                        ),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .h(px(36.0))
                                        .px(px(12.0))
                                        .rounded(px(9.0))
                                        .bg(color(INPUT_BG))
                                        .border_1()
                                        .border_color(color(INPUT_BORDER))
                                        .overflow_hidden()
                                        .flex()
                                        .items_center()
                                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                            cx.stop_propagation();
                                            window.focus(&base_url_focus);
                                        })
                                        .child(app.settings_base_url_input.clone()),
                                ),
                        )
                        // API Key row
                        .child(
                            grouped_row(true)
                                .child(
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_size(px(13.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(color(TEXT_PRIMARY))
                                                .child("API Key"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .text_color(color(TEXT_TERTIARY))
                                                .child("Press Enter or click Fetch models after pasting to query live models."),
                                        ),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .h(px(36.0))
                                                .px(px(12.0))
                                                .rounded(px(9.0))
                                                .bg(color(INPUT_BG))
                                                .border_1()
                                                .border_color(color(INPUT_BORDER))
                                                .overflow_hidden()
                                                .flex()
                                                .items_center()
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    move |_, window, cx| {
                                                        cx.stop_propagation();
                                                        window.focus(&key_focus);
                                                    },
                                                )
                                                .child(app.settings_api_key_input.clone()),
                                        )
                                        .child(
                                            div()
                                                .id("settings-toggle-key-vis")
                                                .flex_shrink_0()
                                                .size(px(36.0))
                                                .rounded(px(9.0))
                                                .bg(color(SEGMENT_TRACK_BG))
                                                .border_1()
                                                .border_color(color(INPUT_BORDER))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .cursor_pointer()
                                                .hover(|s| s.bg(color(NAV_HOVER_BG)))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|this, _, _, cx| {
                                                        cx.stop_propagation();
                                                        this.settings_show_api_key =
                                                            !this.settings_show_api_key;
                                                        let masked = !this.settings_show_api_key;
                                                        this.settings_api_key_input.update(
                                                            cx,
                                                            |ti, cx| ti.set_masked(masked, cx),
                                                        );
                                                        cx.notify();
                                                    }),
                                                )
                                                .child(icon(
                                                    if app.settings_show_api_key {
                                                        "eye_off"
                                                    } else {
                                                        "eye"
                                                    },
                                                    15.0,
                                                    color(TEXT_SECONDARY),
                                                )),
                                        )
                                        .child(
                                            div()
                                                .id("settings-clear-key")
                                                .flex_shrink_0()
                                                .h(px(36.0))
                                                .px(px(12.0))
                                                .rounded(px(9.0))
                                                .bg(color(SEGMENT_TRACK_BG))
                                                .border_1()
                                                .border_color(color(INPUT_BORDER))
                                                .flex()
                                                .items_center()
                                                .cursor_pointer()
                                                .hover(|s| s.bg(color(NAV_HOVER_BG)))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|this, _, _, cx| {
                                                        cx.stop_propagation();
                                                        this.clear_saved_api_key(cx);
                                                    }),
                                                )
                                                .text_size(px(12.0))
                                                .text_color(color(TEXT_SECONDARY))
                                                .child("Clear"),
                                        ),
                                ),
                        )
                        // Live Model Discovery + Model ID row
                        .child(
                            grouped_row(true)
                                .child(
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(10.0))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .flex()
                                                .flex_col()
                                                .gap(px(2.0))
                                                .child(
                                                    div()
                                                        .text_size(px(13.5))
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(color(TEXT_PRIMARY))
                                                        .child("Available Models"),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(12.0))
                                                        .text_color(color(TEXT_TERTIARY))
                                                        .child("Dynamically queried from the endpoint — or enter any custom model ID."),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .id("set-fetch-models-btn")
                                                .flex_shrink_0()
                                                .h(px(30.0))
                                                .px(px(12.0))
                                                .rounded(radius_pill())
                                                .bg(color(SEGMENT_TRACK_BG))
                                                .border_1()
                                                .border_color(color(INPUT_BORDER))
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(6.0))
                                                .cursor_pointer()
                                                .hover(|s| s.bg(color(NAV_HOVER_BG)))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|this, _, _, cx| {
                                                        cx.stop_propagation();
                                                        this.fetch_models_for_settings(cx);
                                                    }),
                                                )
                                                .child(icon("refresh", 12.0, color(TEXT_SECONDARY)))
                                                .child(
                                                    div()
                                                        .text_size(px(11.5))
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(color(TEXT_PRIMARY))
                                                        .child(if app.settings_models_loading {
                                                            "Fetching..."
                                                        } else {
                                                            "Fetch models"
                                                        }),
                                                ),
                                        ),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .h(px(36.0))
                                        .px(px(12.0))
                                        .rounded(px(9.0))
                                        .bg(color(INPUT_BG))
                                        .border_1()
                                        .border_color(color(INPUT_BORDER))
                                        .overflow_hidden()
                                        .flex()
                                        .items_center()
                                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                            cx.stop_propagation();
                                            window.focus(&model_focus);
                                        })
                                        .child(app.settings_custom_model_input.clone()),
                                )
                                // Live discovered list state
                                .child(if app.settings_models_loading {
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .py(px(4.0))
                                        .text_size(px(12.0))
                                        .text_color(color(TEXT_TERTIARY))
                                        .child("Querying live models from endpoint...")
                                        .into_any_element()
                                } else if let Some(err) = app.settings_models_error.as_ref() {
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .p(px(10.0))
                                        .rounded(px(8.0))
                                        .bg(color(BODY_BG))
                                        .border_1()
                                        .border_color(color(ACCENT_ERROR))
                                        .text_size(px(12.0))
                                        .text_color(color(ACCENT_ERROR))
                                        .child(err.clone())
                                        .into_any_element()
                                } else if discovered.is_empty() {
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .py(px(2.0))
                                        .text_size(px(12.0))
                                        .text_color(color(TEXT_TERTIARY))
                                        .child(if key_satisfied {
                                            "Click Fetch models to query the latest available models from this endpoint."
                                        } else {
                                            "Provide the required credentials above to load available models."
                                        })
                                        .into_any_element()
                                } else {
                                    let count_label = if filtered_models.len() == discovered.len() {
                                        format!("{} live models found", discovered.len())
                                    } else {
                                        format!(
                                            "Showing {} of {} live models",
                                            filtered_models.len(),
                                            discovered.len()
                                        )
                                    };
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(color(TEXT_TERTIARY))
                                                .child(count_label),
                                        )
                                        .child(
                                            smooth_scroll_y(
                                                "settings-live-models-scroll",
                                                app.smooth_scrolls.get("settings-live-models-scroll"),
                                                div()
                                                    .flex()
                                                    .flex_row()
                                                    .flex_wrap()
                                                    .gap(px(6.0))
                                                    .children(filtered_models.into_iter().enumerate().map(
                                                        |(idx, item)| {
                                                            let active = current_model == item.id;
                                                            let mid = item.id.clone();
                                                            let label = item
                                                                .display_name
                                                                .as_ref()
                                                                .filter(|d| *d != &item.id)
                                                                .map(|d| format!("{d} ({})", item.id))
                                                                .unwrap_or_else(|| item.id.clone());
                                                            chip_button(
                                                                ("set-live-model", idx),
                                                                label,
                                                                active,
                                                            )
                                                            .on_mouse_down(
                                                                MouseButton::Left,
                                                                cx.listener(move |this, _, _, cx| {
                                                                    cx.stop_propagation();
                                                                    this.settings.ai_model = mid.clone();
                                                                    this.settings_custom_model_input
                                                                        .update(cx, |ti, cx| {
                                                                            ti.set_text(mid.clone(), cx);
                                                                        });
                                                                    cx.notify();
                                                                }),
                                                            )
                                                        },
                                                    )),
                                            )
                                            .w_full()
                                            .min_w_0()
                                            .max_h(px(144.0)),
                                        )
                                        .into_any_element()
                                }),
                        )
                        // Test connection row
                        .child(
                            grouped_row(false)
                                .child(
                                    row_header_between(
                                        "Verify Connection",
                                        "Send a minimal test request using the endpoint, key, and model above.",
                                    )
                                    .child(
                                        div()
                                            .id("settings-test-ai-btn")
                                            .flex_shrink_0()
                                            .h(px(32.0))
                                            .px(px(14.0))
                                            .rounded(radius_pill())
                                            .bg(color(SEGMENT_TRACK_BG))
                                            .border_1()
                                            .border_color(color(INPUT_BORDER))
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .cursor_pointer()
                                            .hover(|s| s.bg(color(NAV_HOVER_BG)))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.test_ai_settings_connection(cx);
                                                }),
                                            )
                                            .child(icon("sparkles", 13.0, color(TEXT_PRIMARY)))
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(color(TEXT_PRIMARY))
                                                    .child(if app.settings_testing_ai {
                                                        "Testing..."
                                                    } else {
                                                        "Test connection"
                                                    }),
                                            ),
                                    ),
                                )
                                .when_some(app.settings_test_result.as_ref(), |d, (ok, msg)| {
                                    d.child(
                                        div()
                                            .w_full()
                                            .min_w_0()
                                            .p(px(10.0))
                                            .rounded(px(8.0))
                                            .bg(color(BODY_BG))
                                            .border_1()
                                            .border_color(color(if *ok {
                                                ACCENT_SUCCESS
                                            } else {
                                                ACCENT_ERROR
                                            }))
                                            .text_size(px(12.0))
                                            .text_color(color(if *ok {
                                                ACCENT_SUCCESS
                                            } else {
                                                ACCENT_ERROR
                                            }))
                                            .child(msg.clone()),
                                    )
                                }),
                        ),
                ),
        )
        // 3. Generation & Context grouped card
        .child(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(section_heading("Generation & Context", None))
                .child(
                    grouped_card()
                        .child(
                            grouped_row(true).child(
                                row_header_between(
                                    "Temperature",
                                    "Lower values favor exact LaTeX syntax; higher values add creativity.",
                                )
                                .child(
                                    segmented_track().children(temps.iter().enumerate().map(
                                        |(idx, (label, val))| {
                                            let active =
                                                (app.settings.ai_temperature - *val).abs() < 0.05;
                                            let v = *val;
                                            segment_item(("set-ai-temp", idx), *label, active)
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _, _, cx| {
                                                        cx.stop_propagation();
                                                        this.settings.ai_temperature = v;
                                                        cx.notify();
                                                    }),
                                                )
                                        },
                                    )),
                                ),
                            ),
                        )
                        .child(
                            grouped_row(true).child(
                                row_header_between(
                                    "Max output tokens",
                                    "Optional response length cap sent to the model.",
                                )
                                .child(
                                    segmented_track().children(token_opts.iter().enumerate().map(
                                        |(idx, (label, val))| {
                                            let active = app.settings.ai_max_tokens == *val;
                                            let tok = *val;
                                            segment_item(("set-ai-tok", idx), *label, active)
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _, _, cx| {
                                                        cx.stop_propagation();
                                                        this.settings.ai_max_tokens = tok;
                                                        cx.notify();
                                                    }),
                                                )
                                        },
                                    )),
                                ),
                            ),
                        )
                        .child(
                            grouped_row(true).child(
                                row_header_between(
                                    "LaTeX document context",
                                    "Attach the active .tex file and compiler diagnostics to prompts.",
                                )
                                .child(
                                    segmented_track()
                                        .child(
                                            segment_item(
                                                "set-ctx-on",
                                                "Include",
                                                app.settings.ai_include_document_context,
                                            )
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.settings.ai_include_document_context =
                                                        true;
                                                    cx.notify();
                                                }),
                                            ),
                                        )
                                        .child(
                                            segment_item(
                                                "set-ctx-off",
                                                "Off",
                                                !app.settings.ai_include_document_context,
                                            )
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.settings.ai_include_document_context =
                                                        false;
                                                    cx.notify();
                                                }),
                                            ),
                                        ),
                                ),
                            ),
                        )
                        .child(
                            grouped_row(false)
                                .child(
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_size(px(13.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(color(TEXT_PRIMARY))
                                                .child("Custom System Prompt"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .text_color(color(TEXT_TERTIARY))
                                                .child("Optional extra instructions appended to every conversation."),
                                        ),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .h(px(36.0))
                                        .px(px(12.0))
                                        .rounded(px(9.0))
                                        .bg(color(INPUT_BG))
                                        .border_1()
                                        .border_color(color(INPUT_BORDER))
                                        .overflow_hidden()
                                        .flex()
                                        .items_center()
                                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                            cx.stop_propagation();
                                            window.focus(&sys_focus);
                                        })
                                        .child(app.settings_system_prompt_input.clone()),
                                ),
                        ),
                ),
        )
}

fn render_general_tab(app: &PrismApp, cx: &mut Context<PrismApp>) -> Div {
    let engines = [TexEngine::PdfLaTeX, TexEngine::XeLaTeX, TexEngine::LuaLaTeX];
    let page_sizes = [
        PageSize::Letter,
        PageSize::A4,
        PageSize::A3,
        PageSize::A5,
        PageSize::Legal,
    ];
    let layouts = [PreviewLayout::Segmented, PreviewLayout::Continuous];
    let data_root = app.storage.root_dir().display().to_string();

    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(22.0))
        .child(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(section_heading("Editor & Preview", None))
                .child(
                    grouped_card()
                        .child(
                            grouped_row(true).child(
                                row_header_between(
                                    "Default TeX engine",
                                    "Compiler selected when creating new projects.",
                                )
                                .child(segmented_track().children(
                                    engines.into_iter().enumerate().map(|(idx, eng)| {
                                        let active = app.settings.default_tex_engine == eng;
                                        segment_item(("set-def-eng", idx), eng.label(), active)
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.settings.default_tex_engine = eng;
                                                    cx.notify();
                                                }),
                                            )
                                    }),
                                )),
                            ),
                        )
                        .child(
                            grouped_row(true).child(
                                row_header_between(
                                    "Default preview layout",
                                    "Choose paginated pages or continuous scrolling.",
                                )
                                .child(segmented_track().children(
                                    layouts.into_iter().enumerate().map(|(idx, layout)| {
                                        let active = app.settings.default_preview_layout == layout;
                                        segment_item(
                                            ("set-def-layout", idx),
                                            layout.short_label(),
                                            active,
                                        )
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.settings.default_preview_layout = layout;
                                                cx.notify();
                                            }),
                                        )
                                    }),
                                )),
                            ),
                        )
                        .child(
                            grouped_row(true).child(
                                row_header_between(
                                    "Word wrap (Alt+Z)",
                                    "Automatically wrap long LaTeX lines in the code editor.",
                                )
                                .child(
                                    segmented_track()
                                        .child(
                                            segment_item(
                                                "set-wrap-on",
                                                "On",
                                                app.settings.default_word_wrap,
                                            )
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.settings.default_word_wrap = true;
                                                    cx.notify();
                                                }),
                                            ),
                                        )
                                        .child(
                                            segment_item(
                                                "set-wrap-off",
                                                "Off",
                                                !app.settings.default_word_wrap,
                                            )
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.settings.default_word_wrap = false;
                                                    cx.notify();
                                                }),
                                            ),
                                        ),
                                ),
                            ),
                        )
                        .child(
                            grouped_row(false)
                                .child(
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_size(px(13.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(color(TEXT_PRIMARY))
                                                .child("Default PDF page size"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .text_color(color(TEXT_TERTIARY))
                                                .child("Paper geometry applied when opening projects."),
                                        ),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .flex()
                                        .flex_row()
                                        .flex_wrap()
                                        .gap(px(6.0))
                                        .children(page_sizes.into_iter().enumerate().map(
                                            |(idx, sz)| {
                                                let active = app.settings.default_page_size == sz;
                                                chip_button(
                                                    ("set-def-ps", idx),
                                                    sz.label(),
                                                    active,
                                                )
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _, _, cx| {
                                                        cx.stop_propagation();
                                                        this.settings.default_page_size = sz;
                                                        cx.notify();
                                                    }),
                                                )
                                            },
                                        )),
                                ),
                        ),
                ),
        )
        .child(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(section_heading("Workspace Storage", None))
                .child(
                    grouped_card().child(
                        grouped_row(false)
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Local data directory"),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .text_size(px(12.0))
                                    .text_color(color(TEXT_TERTIARY))
                                    .child(data_root),
                            ),
                    ),
                ),
        )
}

fn render_export_tab(app: &PrismApp, cx: &mut Context<PrismApp>) -> Div {
    let export_focus = app.settings_export_dir_input.focus_handle(cx);
    let pdf_focus = app.settings_pdf_dir_input.focus_handle(cx);

    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(22.0))
        .child(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(section_heading(
                    "Output Locations",
                    Some("Leave any path empty to default to your system Downloads folder."),
                ))
                .child(
                    grouped_card()
                        .child(
                            grouped_row(true)
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_size(px(13.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(color(TEXT_PRIMARY))
                                                .child("Default project export folder"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .text_color(color(TEXT_TERTIARY))
                                                .child("Pre-filled when exporting project .tex and asset files."),
                                        ),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .h(px(36.0))
                                        .px(px(12.0))
                                        .rounded(px(9.0))
                                        .bg(color(INPUT_BG))
                                        .border_1()
                                        .border_color(color(INPUT_BORDER))
                                        .overflow_hidden()
                                        .flex()
                                        .items_center()
                                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                            cx.stop_propagation();
                                            window.focus(&export_focus);
                                        })
                                        .child(app.settings_export_dir_input.clone()),
                                ),
                        )
                        .child(
                            grouped_row(false)
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_size(px(13.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(color(TEXT_PRIMARY))
                                                .child("PDF download folder"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .text_color(color(TEXT_TERTIARY))
                                                .child("Destination used by the preview Download PDF button."),
                                        ),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .h(px(36.0))
                                        .px(px(12.0))
                                        .rounded(px(9.0))
                                        .bg(color(INPUT_BG))
                                        .border_1()
                                        .border_color(color(INPUT_BORDER))
                                        .overflow_hidden()
                                        .flex()
                                        .items_center()
                                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                            cx.stop_propagation();
                                            window.focus(&pdf_focus);
                                        })
                                        .child(app.settings_pdf_dir_input.clone()),
                                ),
                        ),
                ),
        )
}

fn render_project_tab(app: &PrismApp, cx: &mut Context<PrismApp>) -> Div {
    let engines = [TexEngine::PdfLaTeX, TexEngine::XeLaTeX, TexEngine::LuaLaTeX];

    match &app.screen {
        AppScreen::Workspace(ws) => {
            let project_dir = app
                .storage
                .project_dir(&ws.project.summary.id)
                .display()
                .to_string();
            let tex_files: Vec<String> = ws
                .project
                .files
                .iter()
                .filter(|f| !is_image_file(f))
                .cloned()
                .collect();

            div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(22.0))
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(section_heading("Project Settings", None))
                        .child(
                            grouped_card()
                                .child(
                                    grouped_row(true)
                                        .child(
                                            div()
                                                .text_size(px(14.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(color(TEXT_PRIMARY))
                                                .child(ws.project.summary.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .w_full()
                                                .min_w_0()
                                                .text_size(px(12.0))
                                                .text_color(color(TEXT_TERTIARY))
                                                .child(project_dir),
                                        ),
                                )
                                .child(
                                    grouped_row(true).child(
                                        row_header_between(
                                            "TeX engine",
                                            "Compiler used for this project.",
                                        )
                                        .child(segmented_track().children(
                                            engines.into_iter().enumerate().map(|(idx, eng)| {
                                                let active = ws.project.summary.tex_engine == eng;
                                                segment_item(
                                                    ("set-proj-eng", idx),
                                                    eng.label(),
                                                    active,
                                                )
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _, _, cx| {
                                                        cx.stop_propagation();
                                                        this.set_engine(eng, cx);
                                                    }),
                                                )
                                            }),
                                        )),
                                    ),
                                )
                                .child(
                                    grouped_row(true)
                                        .child(
                                            div()
                                                .text_size(px(13.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(color(TEXT_PRIMARY))
                                                .child("Main LaTeX file"),
                                        )
                                        .child(
                                            div()
                                                .w_full()
                                                .min_w_0()
                                                .flex()
                                                .flex_row()
                                                .flex_wrap()
                                                .gap(px(6.0))
                                                .children(tex_files.into_iter().enumerate().map(
                                                    |(idx, fname)| {
                                                        let active =
                                                            ws.project.summary.active_main_file
                                                                == fname;
                                                        let fname_c = fname.clone();
                                                        chip_button(
                                                            ("set-proj-main", idx),
                                                            fname,
                                                            active,
                                                        )
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            cx.listener(move |this, _, _, cx| {
                                                                cx.stop_propagation();
                                                                this.set_project_main_file(
                                                                    fname_c.clone(),
                                                                    cx,
                                                                );
                                                            }),
                                                        )
                                                    },
                                                )),
                                        ),
                                )
                                .child(
                                    grouped_row(false).child(
                                        div()
                                            .w_full()
                                            .min_w_0()
                                            .flex()
                                            .flex_row()
                                            .flex_wrap()
                                            .gap(px(10.0))
                                            .child(
                                                chip_button(
                                                    "settings-quick-export",
                                                    "Export Project Files",
                                                    false,
                                                )
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|this, _, w, cx| {
                                                        cx.stop_propagation();
                                                        this.save_settings_from_modal(cx);
                                                        this.open_export_modal(w, cx);
                                                    }),
                                                ),
                                            )
                                            .child(
                                                chip_button(
                                                    "settings-quick-pdf",
                                                    "Download PDF",
                                                    false,
                                                )
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|this, _, _, cx| {
                                                        cx.stop_propagation();
                                                        this.save_settings_from_modal(cx);
                                                        this.download_current_pdf(cx);
                                                    }),
                                                ),
                                            ),
                                    ),
                                ),
                        ),
                )
        }
        AppScreen::Dashboard => div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                grouped_card().child(
                    grouped_row(false).child(
                        div()
                            .text_size(px(13.0))
                            .text_color(color(TEXT_TERTIARY))
                            .child("Select any project in the left sidebar or open a project to edit its TeX engine, main file, and exports."),
                    ),
                ),
            ),
    }
}
