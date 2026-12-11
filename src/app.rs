use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use gpui::{
    AnyElement, App, Context, Entity, Focusable, FontWeight, KeyBinding, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollWheelEvent, Subscription, Task, Window,
    actions, div, prelude::*, px,
};
use uuid::Uuid;

use crate::anim;
use crate::blur::{PagePlacement, PreviewBlurCache, ProgressiveBlurConfig};
use crate::pdf_raster::{
    PREWARM_ZOOM_PERCENTS, PreviewRenderCache, PreviewZoomKey, RenderedDocumentSnapshot,
    quantize_paper_width, render_document_snapshot, render_document_snapshot_incremental,
    upgrade_snapshot_pyramids,
};

use crate::components::ai_dock::make_placeholder_ai_reply;
use crate::components::code_editor::{CodeEditorEvent, LatexCodeEditor};
use crate::components::pdf_preview::{
    count_pdf_search_matches_in_blocks, count_pdf_search_matches_in_pages, page_for_scroll_y,
    page_scroll_y_offset, paginate_blocks, preview_content_height,
};
use crate::components::text_input::{TextInput, TextInputEvent};
use crate::components::titlebar::render_floating_window_controls;
use crate::latex::compiler::{CompileResult, compile_project};
use crate::latex::parser::{DocBlock, compute_stats, parse_outline};
use crate::latex::source_sync::{build_safe_latex_replacement, find_editable_latex_range};
use crate::models::{
    ChatMessage, ChatRole, ChatThread, CommentFilter, CommentItem, DiagnosticItem, DocumentStats,
    OpenTab, OutlineEntry, PageSize, PreviewLayout, ProjectData, ProjectSummary, SidebarTab,
    SortField, TexEngine, ToolsTab, ViewMode, ZoomLevel, is_image_file,
};
use crate::storage::LocalStorage;
use crate::theme::{
    BG_ACTIVE, BG_APP, BG_PANEL, BORDER_DIVIDER, BORDER_INPUT, N50, N150, N900, TEXT_PRIMARY,
    TEXT_SECONDARY, color, color_alpha, menu_shadow, radius_pill, ui_font_family,
};
use crate::views::dashboard::{render_dashboard, render_dashboard_overlays};
use crate::views::workspace::{render_workspace, render_workspace_overlays, zoom_step};

actions!(
    prism_app,
    [
        AppCloseOverlay,
        AppSave,
        AppFocusAiDock,
        AppZoomFit,
        AppZoomIn,
        AppZoomOut,
        AppToggleFullscreenPreview,
    ]
);

pub fn bind_app_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", AppCloseOverlay, None),
        KeyBinding::new("ctrl-s", AppSave, None),
        KeyBinding::new("cmd-s", AppSave, None),
        KeyBinding::new("ctrl-k", AppFocusAiDock, None),
        KeyBinding::new("cmd-k", AppFocusAiDock, None),
        KeyBinding::new("ctrl-0", AppZoomFit, None),
        KeyBinding::new("ctrl-=", AppZoomIn, None),
        KeyBinding::new("ctrl--", AppZoomOut, None),
        KeyBinding::new("f11", AppToggleFullscreenPreview, None),
    ]);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveMenu {
    DashboardNew,
    DashboardImport,
    ProjectRow(String),
    ProjectMenu,
    PageStyleOptions,
    PreviewMoreOptions,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveModal {
    RenameProject(String),
    ImportFolder,
    ImportTexFile,
    ExportProject(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitterKind {
    Left,
    Right,
}

pub const MIN_SIDEBAR_WIDTH: f32 = 200.0;
pub const MAX_SIDEBAR_WIDTH: f32 = 420.0;
pub const MIN_EDITOR_WIDTH: f32 = 320.0;
pub const MIN_RIGHT_PANE_WIDTH: f32 = 520.0;
pub const MAX_RIGHT_PANE_WIDTH: f32 = 760.0;
pub const DEFAULT_RIGHT_PANE_WIDTH: f32 = 520.0;

pub fn clamp_right_pane_width(
    desired: f32,
    window_width: f32,
    sidebar_open: bool,
    sidebar_width: f32,
) -> f32 {
    let left_occupied = if sidebar_open {
        sidebar_width + 8.0
    } else {
        0.0
    };
    let max_for_window = (window_width - 16.0 - 8.0 - left_occupied - MIN_EDITOR_WIDTH)
        .clamp(MIN_RIGHT_PANE_WIDTH, MAX_RIGHT_PANE_WIDTH);
    desired.clamp(MIN_RIGHT_PANE_WIDTH, max_for_window)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaginationCacheKey {
    pub compile_revision: u64,
    pub page_size: PageSize,
    pub rotation_deg: i32,
    pub preview_layout: PreviewLayout,
}

pub enum AppScreen {
    Dashboard,
    Workspace(Box<WorkspaceState>),
}

#[derive(Debug, Clone)]
pub struct PdfSelectionDrag {
    pub page_idx: usize,
    pub anchor: (usize, usize),
    pub focus: (usize, usize),
}

#[derive(Debug, Clone)]
pub struct PreviewInlineEdit {
    pub page_idx: usize,
    pub anchor_rect_logical: [f32; 4],
    pub selection_rects_logical: Vec<[f32; 4]>,
    pub latex_file: String,
    pub latex_range: Range<usize>,
    pub original_latex: String,
    pub has_pushed_undo: bool,
}

pub struct WorkspaceState {
    pub project: ProjectData,
    pub sidebar_open: bool,
    pub sidebar_width: f32,
    pub right_pane_width: f32,
    pub sidebar_tab: SidebarTab,
    pub outline_open: bool,
    pub open_tabs: Vec<OpenTab>,
    pub active_tab: usize,
    pub file_buffers: BTreeMap<String, String>,
    pub editor: Entity<LatexCodeEditor>,
    pub file_search_open: bool,
    pub file_search_input: Entity<TextInput>,
    pub new_file_open: bool,
    pub new_file_input: Entity<TextInput>,
    pub outline: Vec<OutlineEntry>,
    pub stats: DocumentStats,
    pub compile_result: CompileResult,
    pub compile_revision: u64,
    pub edit_revision: u64,
    pub dirty_file: Option<String>,
    pub tools_open: bool,
    pub tools_tab: ToolsTab,
    pub zoom: ZoomLevel,
    pub page_size: PageSize,
    pub preview_layout: PreviewLayout,
    pub cached_pages: Vec<Vec<DocBlock>>,
    pub cached_pages_key: PaginationCacheKey,
    pub pdf_search_open: bool,
    pub pdf_search_input: Entity<TextInput>,
    pub pdf_search_match_idx: usize,
    pub cached_search_key: (u64, PageSize, i32, PreviewLayout, String),
    pub cached_search_matches: usize,
    pub rotation_deg: i32,
    pub current_page: usize,
    pub highlighted_heading: Option<String>,
    pub preview_fullscreen: bool,
    pub show_welcome_dock: bool,
    pub dock_input: Entity<TextInput>,
    pub chat_tab_input: Entity<TextInput>,
    pub comment_filter: CommentFilter,
    pub comment_search_input: Entity<TextInput>,
    pub comment_draft_input: Entity<TextInput>,
    pub preview_blur_config: ProgressiveBlurConfig,
    pub preview_blur_cache: Rc<RefCell<PreviewBlurCache>>,
    pub preview_render_cache: PreviewRenderCache,
    pub preview_render_inflight: Option<PreviewZoomKey>,
    pub pdf_page_placements: Rc<RefCell<Vec<PagePlacement>>>,
    pub pdf_selection_drag: Option<PdfSelectionDrag>,
    pub pdf_selection_rects: Option<(usize, Vec<[f32; 4]>)>,
    pub active_preview_edit: Option<PreviewInlineEdit>,
    pub preview_edit_input: Entity<TextInput>,
    pub applying_preview_edit: bool,
    pub pdf_scroll_x: f32,
    pub pdf_scroll_y: f32,
    pub pdf_viewport_size: Rc<Cell<[f32; 2]>>,
    pub pdf_scroll_target_x: Option<f32>,
    pub pdf_scroll_target_y: Option<f32>,
    pub pdf_scroll_from_page_jump: bool,
    pub pdf_scroll_last_frame: Option<Instant>,
    pub pdf_scroll_frame_scheduled: bool,
    pub last_window_width: f32,
    pub live_compile_inflight: bool,
    pub live_compile_pending: bool,
    pub dragging_splitter: Option<SplitterKind>,
    pub _compile_task: Option<Task<()>>,
    pub _save_task: Option<Task<()>>,
    pub _preview_render_task: Option<Task<()>>,
    pub _preview_idle_task: Option<Task<()>>,
    pub _subscriptions: Vec<Subscription>,
}

impl WorkspaceState {
    pub fn ensure_preview_caches(&mut self, cx: &App) {
        let page_key = PaginationCacheKey {
            compile_revision: self.compile_revision,
            page_size: self.page_size,
            rotation_deg: self.rotation_deg,
            preview_layout: self.preview_layout,
        };
        if self.cached_pages_key != page_key {
            self.cached_pages = match self.preview_layout {
                PreviewLayout::Continuous => Vec::new(),
                PreviewLayout::Segmented => paginate_blocks(
                    &self.compile_result.doc.blocks,
                    &self.compile_result.doc.style,
                    self.page_size,
                    self.rotation_deg,
                ),
            };
            self.cached_pages_key = page_key;
        }

        if self.pdf_search_open {
            let q_lower = self.pdf_search_input.read(cx).text().trim().to_ascii_lowercase();
            if q_lower.is_empty() {
                if !self.cached_search_key.4.is_empty() || self.cached_search_matches != 0 {
                    self.cached_search_matches = 0;
                    self.cached_search_key = (
                        self.compile_revision,
                        self.page_size,
                        self.rotation_deg,
                        self.preview_layout,
                        String::new(),
                    );
                }
            } else {
                let search_key = (
                    self.compile_revision,
                    self.page_size,
                    self.rotation_deg,
                    self.preview_layout,
                    q_lower,
                );
                if self.cached_search_key != search_key {
                    self.cached_search_matches = match self.preview_layout {
                        PreviewLayout::Continuous => count_pdf_search_matches_in_blocks(
                            &self.compile_result.doc.blocks,
                            &search_key.4,
                        ),
                        PreviewLayout::Segmented => {
                            count_pdf_search_matches_in_pages(&self.cached_pages, &search_key.4)
                        }
                    };
                    self.cached_search_key = search_key;
                }
            }
        }
    }

    pub fn total_preview_pages(&self) -> usize {
        match self.preview_layout {
            PreviewLayout::Continuous => 1,
            PreviewLayout::Segmented => self.cached_pages.len().max(1),
        }
    }

    pub fn compute_preview_zoom_key(
        &self,
        window_width: f32,
        cx: &App,
    ) -> (PreviewZoomKey, f32) {
        let pane_width = if self.preview_fullscreen {
            (window_width - 16.0).max(MIN_RIGHT_PANE_WIDTH)
        } else {
            clamp_right_pane_width(
                self.right_pane_width,
                window_width,
                self.sidebar_open,
                self.sidebar_width,
            )
        };
        let (raw_pt_w, raw_pt_h) = self.page_size.dimensions_pt();
        let pt_w = if self.rotation_deg % 180 == 0 {
            raw_pt_w
        } else {
            raw_pt_h
        };
        let base_paper_w = (pt_w * 0.85).clamp(360.0, 820.0);
        let avail_w = (pane_width - 36.0).max(220.0);
        let paper_w = match self.zoom {
            ZoomLevel::Fit => {
                let max_fit = if self.preview_fullscreen {
                    base_paper_w * 1.45
                } else {
                    base_paper_w * 1.25
                };
                avail_w.min(max_fit)
            }
            ZoomLevel::Percent(_) => (base_paper_w * self.zoom.scale_factor()).clamp(220.0, 1800.0),
        };
        let search_query = if self.pdf_search_open {
            self.pdf_search_input
                .read(cx)
                .text()
                .trim()
                .to_ascii_lowercase()
        } else {
            String::new()
        };
        let search_match_idx = if !search_query.is_empty() && self.cached_search_matches > 0 {
            self.pdf_search_match_idx % self.cached_search_matches
        } else {
            0
        };

        let key = PreviewZoomKey {
            compile_revision: self.compile_revision,
            page_size: self.page_size,
            rotation_deg: self.rotation_deg,
            preview_layout: self.preview_layout,
            paper_w_bucket: quantize_paper_width(paper_w),
            search_query,
            search_match_idx,
            highlighted_heading: self.highlighted_heading.clone(),
            blur_config_hash: self.preview_blur_config.config_hash(),
        };
        (key, paper_w)
    }

    pub fn preview_page_heights(&self, window_width: f32, cx: &App) -> Vec<f32> {
        let max_pages = self.total_preview_pages();
        let (desired_key, paper_w) = self.compute_preview_zoom_key(window_width, cx);
        if let Some(snap) = self.preview_render_cache.find_best_for_display(&desired_key) {
            return snap
                .pages
                .iter()
                .map(|p| {
                    let ratio = if p.logical_w > 0.0 {
                        paper_w / p.logical_w
                    } else {
                        1.0
                    };
                    p.logical_h * ratio
                })
                .collect();
        }
        let (raw_pt_w, raw_pt_h) = self.page_size.dimensions_pt();
        let (pt_w, pt_h) = if self.rotation_deg % 180 == 0 {
            (raw_pt_w, raw_pt_h)
        } else {
            (raw_pt_h, raw_pt_w)
        };
        let paper_min_h = paper_w * (pt_h / pt_w);
        let footer_h = if self.preview_layout == PreviewLayout::Segmented && max_pages > 1 {
            24.0
        } else {
            0.0
        };
        vec![paper_min_h + footer_h; max_pages]
    }

    pub fn preview_scroll_bounds(&self, window: &Window, cx: &App) -> (f32, f32) {
        let win_w = f32::from(window.bounds().size.width).max(900.0);
        let win_h = f32::from(window.bounds().size.height).max(400.0);
        let [vp_w_raw, vp_h_raw] = self.pdf_viewport_size.get();
        let pane_w = if self.preview_fullscreen {
            (win_w - 16.0).max(MIN_RIGHT_PANE_WIDTH)
        } else {
            clamp_right_pane_width(
                self.right_pane_width,
                win_w,
                self.sidebar_open,
                self.sidebar_width,
            )
        };
        let vp_w = if vp_w_raw > 10.0 { vp_w_raw } else { pane_w };
        let vp_h = if vp_h_raw > 10.0 {
            vp_h_raw
        } else {
            (win_h - 96.0).max(200.0)
        };

        let (_, paper_w) = self.compute_preview_zoom_key(win_w, cx);
        let avail_w = (pane_w - 36.0).max(220.0);
        let content_w = if paper_w > avail_w {
            paper_w + 32.0
        } else {
            vp_w
        };

        let page_heights = self.preview_page_heights(win_w, cx);
        let bottom_scroll_pad = if self.preview_blur_config.enabled {
            self.preview_blur_config.height_px.max(96.0)
        } else {
            96.0
        };
        let content_h = preview_content_height(&page_heights, 20.0, bottom_scroll_pad);
        ((content_w - vp_w).max(0.0), (content_h - vp_h).max(0.0))
    }
}

pub struct PrismApp {
    pub storage: LocalStorage,
    pub projects: Vec<ProjectSummary>,
    pub screen: AppScreen,
    pub dashboard_view: ViewMode,
    pub sort_field: SortField,
    pub sort_asc: bool,
    pub dashboard_sidebar_open: bool,
    pub search_input: Entity<TextInput>,
    pub open_menu: Option<ActiveMenu>,
    pub modal: Option<ActiveModal>,
    pub modal_input: Entity<TextInput>,
    pub toast: Option<String>,
    pub screen_transition_seq: u64,
    pub toast_seq: u64,
    _toast_task: Option<Task<()>>,
    _app_subscriptions: Vec<Subscription>,
}

impl PrismApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let storage = LocalStorage::open_default().expect("failed to initialize local storage");
        let projects = storage
            .load_or_seed_projects()
            .expect("failed to load or seed projects");

        let search_input = cx.new(|cx| TextInput::new(cx, "Search").with_font_size(13.5));
        let modal_input = cx.new(|cx| TextInput::new(cx, "Enter value...").with_font_size(14.0));

        let sub_search = cx.subscribe(&search_input, |_, _, ev: &TextInputEvent, cx| {
            if matches!(ev, TextInputEvent::Change) {
                cx.notify();
            }
        });
        let sub_modal = cx.subscribe(&modal_input, |this, _, ev: &TextInputEvent, cx| match ev {
            TextInputEvent::Submit(_) => this.confirm_modal(cx),
            TextInputEvent::Cancel => {
                this.modal = None;
                cx.notify();
            }
            _ => {}
        });

        Self {
            storage,
            projects,
            screen: AppScreen::Dashboard,
            dashboard_view: ViewMode::List,
            sort_field: SortField::Created,
            sort_asc: false,
            dashboard_sidebar_open: true,
            search_input,
            open_menu: None,
            modal: None,
            modal_input,
            toast: None,
            screen_transition_seq: 0,
            toast_seq: 0,
            _toast_task: None,
            _app_subscriptions: vec![sub_search, sub_modal],
        }
    }

    pub fn refresh_projects(&mut self) {
        if let Ok(list) = self.storage.load_index() {
            self.projects = list;
        }
    }

    pub fn toggle_menu(&mut self, menu: ActiveMenu, cx: &mut Context<Self>) {
        cx.stop_propagation();
        if self.open_menu.as_ref() == Some(&menu) {
            self.open_menu = None;
        } else {
            self.open_menu = Some(menu);
        }
        cx.notify();
    }

    pub fn show_toast(&mut self, msg: impl Into<String>, cx: &mut Context<Self>) {
        self.toast_seq = self.toast_seq.wrapping_add(1);
        let seq = self.toast_seq;
        self.toast = Some(msg.into());
        self._toast_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(3200))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.toast_seq == seq {
                    this.toast = None;
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    pub fn open_modal(
        &mut self,
        modal: ActiveModal,
        initial: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_menu = None;
        let initial = initial.to_string();
        self.modal_input.update(cx, |ti, cx| ti.set_text(initial, cx));
        window.focus(&self.modal_input.focus_handle(cx));
        self.modal = Some(modal);
        cx.notify();
    }

    pub fn open_export_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pid = match &self.screen {
            AppScreen::Workspace(w) => w.project.summary.id.clone(),
            AppScreen::Dashboard => return,
        };
        let default_dir = dirs::download_dir()
            .or_else(dirs::desktop_dir)
            .unwrap_or_else(|| PathBuf::from("."))
            .to_string_lossy()
            .to_string();
        self.open_modal(ActiveModal::ExportProject(pid), &default_dir, window, cx);
    }

    pub fn confirm_modal(&mut self, cx: &mut Context<Self>) {
        let Some(modal) = self.modal.take() else {
            return;
        };
        let val = self.modal_input.read(cx).text().trim().to_string();
        match modal {
            ActiveModal::RenameProject(pid) => {
                if let Err(e) = self.storage.rename_project(&pid, &val) {
                    self.show_toast(format!("Rename failed: {e}"), cx);
                } else {
                    self.refresh_projects();
                    if let AppScreen::Workspace(w) = &mut self.screen
                        && w.project.summary.id == pid
                    {
                        w.project.summary.name = val;
                    }
                    self.show_toast("Project renamed", cx);
                }
            }
            ActiveModal::ImportFolder => {
                if val.is_empty() {
                    return;
                }
                match self.storage.import_folder(&PathBuf::from(&val)) {
                    Ok(data) => {
                        self.refresh_projects();
                        self.show_toast(format!("Imported \"{}\"", data.summary.name), cx);
                    }
                    Err(e) => self.show_toast(format!("Import failed: {e}"), cx),
                }
            }
            ActiveModal::ImportTexFile => {
                if val.is_empty() {
                    return;
                }
                match self.storage.import_tex_file(&PathBuf::from(&val)) {
                    Ok(data) => {
                        self.refresh_projects();
                        self.show_toast(format!("Imported \"{}\"", data.summary.name), cx);
                    }
                    Err(e) => self.show_toast(format!("Import failed: {e}"), cx),
                }
            }
            ActiveModal::ExportProject(pid) => {
                if val.is_empty() {
                    return;
                }
                match self.storage.export_project_to_dir(&pid, &PathBuf::from(&val)) {
                    Ok(out) => self.show_toast(format!("Exported to {}", out.display()), cx),
                    Err(e) => self.show_toast(format!("Export failed: {e}"), cx),
                }
            }
        }
        cx.notify();
    }

    pub fn create_and_open_blank(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let idx = self.projects.len() + 1;
        match self.storage.create_blank_project(&format!("Untitled {idx}")) {
            Ok(data) => {
                self.refresh_projects();
                self.open_project(&data.summary.id, window, cx);
            }
            Err(e) => self.show_toast(format!("Failed to create project: {e}"), cx),
        }
    }

    pub fn create_and_open_example(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = if self.projects.iter().any(|p| p.name == "New Project") {
            format!("Example Project {}", self.projects.len() + 1)
        } else {
            "New Project".to_string()
        };
        match self.storage.create_example_project(&name) {
            Ok(data) => {
                self.refresh_projects();
                self.open_project(&data.summary.id, window, cx);
            }
            Err(e) => self.show_toast(format!("Failed to create example: {e}"), cx),
        }
    }

    pub fn duplicate_project(&mut self, pid: &str, cx: &mut Context<Self>) {
        match self.storage.duplicate_project(pid) {
            Ok(data) => {
                self.refresh_projects();
                self.show_toast(format!("Duplicated as \"{}\"", data.summary.name), cx);
            }
            Err(e) => self.show_toast(format!("Duplicate failed: {e}"), cx),
        }
    }

    pub fn duplicate_current_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pid = match &self.screen {
            AppScreen::Workspace(w) => w.project.summary.id.clone(),
            _ => return,
        };
        match self.storage.duplicate_project(&pid) {
            Ok(data) => {
                self.refresh_projects();
                self.open_project(&data.summary.id, window, cx);
                self.show_toast(format!("Opened duplicate \"{}\"", data.summary.name), cx);
            }
            Err(e) => self.show_toast(format!("Duplicate failed: {e}"), cx),
        }
    }

    pub fn delete_project(&mut self, pid: &str, cx: &mut Context<Self>) {
        let was_open = matches!(&self.screen, AppScreen::Workspace(w) if w.project.summary.id == pid);
        if let Err(e) = self.storage.delete_project(pid) {
            self.show_toast(format!("Delete failed: {e}"), cx);
            return;
        }
        self.refresh_projects();
        if was_open {
            self.screen = AppScreen::Dashboard;
            self.screen_transition_seq = self.screen_transition_seq.wrapping_add(1);
        }
        self.show_toast("Project deleted", cx);
    }

    pub fn go_to_dashboard(&mut self, cx: &mut Context<Self>) {
        self.save_active_buffer(cx);
        self.open_menu = None;
        self.refresh_projects();
        self.screen = AppScreen::Dashboard;
        self.screen_transition_seq = self.screen_transition_seq.wrapping_add(1);
        cx.notify();
    }

    pub fn open_project(&mut self, project_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(project) = self.storage.load_project(project_id) else {
            self.show_toast("Could not load project", cx);
            return;
        };

        let mut file_buffers = BTreeMap::new();
        for f in &project.files {
            if !is_image_file(f)
                && let Ok(txt) = self.storage.load_file_text(project_id, f)
            {
                file_buffers.insert(f.clone(), txt);
            }
        }

        let main_file = if project.files.contains(&project.summary.active_main_file) {
            project.summary.active_main_file.clone()
        } else {
            project
                .files
                .iter()
                .find(|f| !is_image_file(f))
                .cloned()
                .unwrap_or_else(|| "main.tex".to_string())
        };

        let main_text = file_buffers.get(&main_file).cloned().unwrap_or_default();
        let outline = parse_outline(&main_text);
        let stats = compute_stats(&main_text);
        let compile_result = compile_project(
            &self.storage.project_dir(project_id),
            &main_file,
            &main_text,
            &project.files,
            project.summary.tex_engine,
            false,
        );

        let editor = cx.new(|cx| LatexCodeEditor::new(cx, &main_text));
        let file_search_input = cx.new(|cx| TextInput::new(cx, "Filter files...").with_font_size(12.5));
        let new_file_input =
            cx.new(|cx| TextInput::new(cx, "filename.tex (Enter)").with_font_size(12.5));
        let dock_input = cx.new(|cx| TextInput::new(cx, "Ask anything").with_font_size(14.5));
        let chat_tab_input = cx.new(|cx| TextInput::new(cx, "Ask anything").with_font_size(14.5));
        let comment_search_input = cx.new(|cx| TextInput::new(cx, "Search").with_font_size(12.5));
        let comment_draft_input = cx.new(|cx| {
            TextInput::new(cx, "Add a comment on current line (Enter)...").with_font_size(12.5)
        });
        let pdf_search_input = cx.new(|cx| TextInput::new(cx, "Find in PDF...").with_font_size(12.5));
        let preview_edit_input = cx.new(|cx| TextInput::new(cx, "Edit text...").with_font_size(13.0));

        let sub_ed = cx.subscribe(&editor, |this, _, ev: &CodeEditorEvent, cx| {
            if matches!(ev, CodeEditorEvent::Changed) {
                this.on_editor_text_changed(cx);
            }
        });
        let sub_fs = cx.subscribe(&file_search_input, |_, _, ev: &TextInputEvent, cx| {
            if matches!(ev, TextInputEvent::Change) {
                cx.notify();
            }
        });
        let sub_nf = cx.subscribe(&new_file_input, |this, _, ev: &TextInputEvent, cx| match ev {
            TextInputEvent::Submit(name) => this.create_workspace_file(name.clone(), cx),
            TextInputEvent::Cancel => {
                if let AppScreen::Workspace(w) = &mut this.screen {
                    w.new_file_open = false;
                }
                cx.notify();
            }
            _ => {}
        });
        let sub_dock = cx.subscribe(&dock_input, |this, _, ev: &TextInputEvent, cx| {
            if let TextInputEvent::Submit(prompt) = ev
                && !prompt.trim().is_empty()
            {
                let p = prompt.clone();
                if let AppScreen::Workspace(w) = &mut this.screen {
                    w.dock_input.update(cx, |ti, cx| ti.clear(cx));
                }
                this.create_chat_with_prompt(&p, cx);
            }
        });
        let sub_chat = cx.subscribe(&chat_tab_input, |this, _, ev: &TextInputEvent, cx| {
            if let TextInputEvent::Submit(_) = ev
                && let AppScreen::Workspace(w) = &this.screen
                && let Some(OpenTab::Chat(cid)) = w.open_tabs.get(w.active_tab).cloned()
            {
                this.submit_active_chat_tab(&cid, cx);
            }
        });
        let sub_cs = cx.subscribe(&comment_search_input, |_, _, ev: &TextInputEvent, cx| {
            if matches!(ev, TextInputEvent::Change) {
                cx.notify();
            }
        });
        let sub_cd = cx.subscribe(&comment_draft_input, |this, _, ev: &TextInputEvent, cx| {
            if let TextInputEvent::Submit(_) = ev {
                this.add_workspace_comment(cx);
            }
        });
        let sub_ps = cx.subscribe(&pdf_search_input, |this, _, ev: &TextInputEvent, cx| {
            if let AppScreen::Workspace(w) = &mut this.screen {
                match ev {
                    TextInputEvent::Change => {
                        w.pdf_search_match_idx = 0;
                        cx.notify();
                    }
                    TextInputEvent::Submit(_) => {
                        w.pdf_search_match_idx = w.pdf_search_match_idx.wrapping_add(1);
                        cx.notify();
                    }
                    TextInputEvent::Cancel => {
                        w.pdf_search_open = false;
                        cx.notify();
                    }
                }
            }
        });
        let sub_pe = cx.subscribe(&preview_edit_input, |this, _, ev: &TextInputEvent, cx| match ev {
            TextInputEvent::Change => this.on_preview_edit_changed(cx),
            TextInputEvent::Submit(_) => this.commit_preview_edit(cx),
            TextInputEvent::Cancel => this.cancel_preview_edit(cx),
        });

        let initial_pages = paginate_blocks(
            &compile_result.doc.blocks,
            &compile_result.doc.style,
            PageSize::Letter,
            0,
        );
        let initial_pages_key = PaginationCacheKey {
            compile_revision: 1,
            page_size: PageSize::Letter,
            rotation_deg: 0,
            preview_layout: PreviewLayout::Segmented,
        };

        let blur_config = ProgressiveBlurConfig::default();
        let initial_win_w = f32::from(window.bounds().size.width).max(900.0);
        let mut ws_state = WorkspaceState {
            project,
            sidebar_open: true,
            sidebar_width: 280.0,
            right_pane_width: DEFAULT_RIGHT_PANE_WIDTH,
            sidebar_tab: SidebarTab::Files,
            outline_open: true,
            open_tabs: vec![OpenTab::File(main_file)],
            active_tab: 0,
            file_buffers,
            editor,
            file_search_open: false,
            file_search_input,
            new_file_open: false,
            new_file_input,
            outline,
            stats,
            compile_result,
            compile_revision: 1,
            edit_revision: 0,
            dirty_file: None,
            tools_open: false,
            tools_tab: ToolsTab::ProjectInfo,
            zoom: ZoomLevel::Fit,
            page_size: PageSize::Letter,
            preview_layout: PreviewLayout::Segmented,
            cached_pages: initial_pages,
            cached_pages_key: initial_pages_key,
            pdf_search_open: false,
            pdf_search_input,
            pdf_search_match_idx: 0,
            cached_search_key: (0, PageSize::Letter, 0, PreviewLayout::Segmented, String::new()),
            cached_search_matches: 0,
            rotation_deg: 0,
            current_page: 1,
            highlighted_heading: None,
            preview_fullscreen: false,
            show_welcome_dock: true,
            dock_input,
            chat_tab_input,
            comment_filter: CommentFilter::All,
            comment_search_input,
            comment_draft_input,
            preview_blur_config: blur_config,
            preview_blur_cache: Rc::new(RefCell::new(PreviewBlurCache::new())),
            preview_render_cache: PreviewRenderCache::new(),
            preview_render_inflight: None,
            pdf_page_placements: Rc::new(RefCell::new(Vec::new())),
            pdf_selection_drag: None,
            pdf_selection_rects: None,
            active_preview_edit: None,
            preview_edit_input,
            applying_preview_edit: false,
            pdf_scroll_x: 0.0,
            pdf_scroll_y: 0.0,
            pdf_viewport_size: Rc::new(Cell::new([0.0, 0.0])),
            pdf_scroll_target_x: None,
            pdf_scroll_target_y: None,
            pdf_scroll_from_page_jump: false,
            pdf_scroll_last_frame: None,
            pdf_scroll_frame_scheduled: false,
            last_window_width: initial_win_w,
            live_compile_inflight: false,
            live_compile_pending: false,
            dragging_splitter: None,
            _compile_task: None,
            _save_task: None,
            _preview_render_task: None,
            _preview_idle_task: None,
            _subscriptions: vec![
                sub_ed, sub_fs, sub_nf, sub_dock, sub_chat, sub_cs, sub_cd, sub_ps, sub_pe,
            ],
        };

        let (initial_zoom_key, _) = ws_state.compute_preview_zoom_key(initial_win_w, cx);
        let initial_snapshot = Arc::new(render_document_snapshot(
            &self.storage.project_dir(project_id),
            &ws_state.compile_result,
            &ws_state.cached_pages,
            initial_zoom_key,
            &ws_state.preview_blur_config,
        ));
        ws_state.preview_render_cache.insert(initial_snapshot);

        let focus_ed = ws_state.editor.focus_handle(cx);
        self.open_menu = None;
        self.screen_transition_seq = self.screen_transition_seq.wrapping_add(1);
        self.screen = AppScreen::Workspace(Box::new(ws_state));

        window.focus(&focus_ed);
        cx.notify();
    }

    fn on_editor_text_changed(&mut self, cx: &mut Context<Self>) {
        let (project_id, active_file, new_text, rev, main_file, should_dispatch_live) = {
            let AppScreen::Workspace(w) = &mut self.screen else {
                return;
            };
            let active_file = match w.open_tabs.get(w.active_tab) {
                Some(OpenTab::File(f)) => f.clone(),
                _ => return,
            };
            let new_text = w.editor.read(cx).text().to_string();
            w.file_buffers.insert(active_file.clone(), new_text.clone());
            w.edit_revision = w.edit_revision.wrapping_add(1);
            w.dirty_file = Some(active_file.clone());
            if w.applying_preview_edit {
                w.applying_preview_edit = false;
            } else {
                w.active_preview_edit = None;
                w.pdf_selection_rects = None;
            }

            let is_tex = active_file == w.project.summary.active_main_file
                || active_file.ends_with(".tex");
            let mut dispatch = false;
            if is_tex {
                w._preview_idle_task = None;
                w._preview_render_task = None;
                w.preview_render_inflight = None;
                if !w.live_compile_inflight {
                    w.live_compile_inflight = true;
                    w.live_compile_pending = false;
                    dispatch = true;
                } else {
                    w.live_compile_pending = true;
                }
            }

            (
                w.project.summary.id.clone(),
                active_file,
                new_text,
                w.edit_revision,
                w.project.summary.active_main_file.clone(),
                dispatch,
            )
        };

        let storage = self.storage.clone();
        let save_pid = project_id;
        let save_file = active_file.clone();
        let save_text = new_text;
        let save_task = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(450))
                .await;
            let _ = cx
                .background_executor()
                .spawn(async move {
                    storage.save_file_content_only(&save_pid, &save_file, &save_text)
                })
                .await;
            let _ = this.update(cx, |this, _| {
                if let AppScreen::Workspace(w) = &mut this.screen
                    && w.edit_revision == rev
                {
                    w.dirty_file = None;
                }
            });
        });
        if let AppScreen::Workspace(w) = &mut self.screen {
            w._save_task = Some(save_task);
        }

        let _ = main_file;
        if should_dispatch_live {
            self.dispatch_live_compile_and_render(cx);
        }
    }

    fn dispatch_live_compile_and_render(&mut self, cx: &mut Context<Self>) {
        let (
            comp_pid,
            comp_file,
            comp_text,
            existing_files,
            engine,
            page_size,
            rotation_deg,
            preview_layout,
            blur_config,
            desired_key,
            prev_snapshot,
            render_preview_live,
        ) = {
            let AppScreen::Workspace(w) = &mut self.screen else {
                return;
            };
            let active_file = match w.open_tabs.get(w.active_tab) {
                Some(OpenTab::File(f))
                    if *f == w.project.summary.active_main_file || f.ends_with(".tex") =>
                {
                    f.clone()
                }
                _ => w.project.summary.active_main_file.clone(),
            };
            let comp_text = w
                .file_buffers
                .get(&active_file)
                .cloned()
                .unwrap_or_else(|| w.editor.read(cx).text().to_string());
            let (desired_key, _) = w.compute_preview_zoom_key(w.last_window_width, cx);
            let prev_snapshot = w.preview_render_cache.find_best_for_display(&desired_key);
            let render_preview_live = !(w.tools_open && !w.preview_fullscreen);
            (
                w.project.summary.id.clone(),
                active_file,
                comp_text,
                w.project.files.clone(),
                w.project.summary.tex_engine,
                w.page_size,
                w.rotation_deg,
                w.preview_layout,
                w.preview_blur_config,
                desired_key,
                prev_snapshot,
                render_preview_live,
            )
        };

        let project_dir = self.storage.project_dir(&comp_pid);
        let compile_task = cx.spawn(async move |this, cx| {
            let (outline, stats, compile_result, pages, live_snapshot) = cx
                .background_executor()
                .spawn(async move {
                    let outline = parse_outline(&comp_text);
                    let stats = compute_stats(&comp_text);
                    let compile_result = compile_project(
                        &project_dir,
                        &comp_file,
                        &comp_text,
                        &existing_files,
                        engine,
                        false,
                    );
                    let pages = match preview_layout {
                        PreviewLayout::Continuous => Vec::new(),
                        PreviewLayout::Segmented => paginate_blocks(
                            &compile_result.doc.blocks,
                            &compile_result.doc.style,
                            page_size,
                            rotation_deg,
                        ),
                    };

                    let live_snapshot = if render_preview_live {
                        let pages_for_render = match preview_layout {
                            PreviewLayout::Continuous => vec![compile_result.doc.blocks.clone()],
                            PreviewLayout::Segmented => {
                                if pages.is_empty() {
                                    vec![Vec::new()]
                                } else {
                                    pages.clone()
                                }
                            }
                        };
                        Some(render_document_snapshot_incremental(
                            &project_dir,
                            &compile_result,
                            &pages_for_render,
                            desired_key,
                            &blur_config,
                            prev_snapshot.as_deref(),
                            false,
                        ))
                    } else {
                        None
                    };

                    (outline, stats, compile_result, pages, live_snapshot)
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                let mut run_next = false;
                let mut schedule_idle = false;
                if let AppScreen::Workspace(w) = &mut this.screen
                    && w.project.summary.id == comp_pid
                {
                    w.outline = outline;
                    w.stats = stats;
                    w.compile_result = compile_result;
                    w.compile_revision = w.compile_revision.wrapping_add(1);
                    let geometry_matches = w.page_size == page_size
                        && w.rotation_deg == rotation_deg
                        && w.preview_layout == preview_layout;
                    if geometry_matches {
                        w.cached_pages = pages;
                        w.cached_pages_key = PaginationCacheKey {
                            compile_revision: w.compile_revision,
                            page_size,
                            rotation_deg,
                            preview_layout,
                        };
                        if let Some(mut snap) = live_snapshot {
                            snap.key.compile_revision = w.compile_revision;
                            w.preview_render_cache.insert(Arc::new(snap));
                        }
                    }

                    w.live_compile_inflight = false;
                    if w.live_compile_pending {
                        w.live_compile_pending = false;
                        w.live_compile_inflight = true;
                        run_next = true;
                    } else {
                        schedule_idle = true;
                    }
                    cx.notify();
                }

                if run_next {
                    this.dispatch_live_compile_and_render(cx);
                } else if schedule_idle {
                    this.schedule_preview_idle_upgrade(cx);
                }
            });
        });

        if let AppScreen::Workspace(w) = &mut self.screen {
            w._compile_task = Some(compile_task);
        }
    }

    fn schedule_preview_idle_upgrade(&mut self, cx: &mut Context<Self>) {
        let project_id = {
            let AppScreen::Workspace(w) = &self.screen else {
                return;
            };
            w.project.summary.id.clone()
        };
        let idle_task = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;

            let upgrade_job = {
                let mut job = None;
                let _ = this.update(cx, |this, cx| {
                    let AppScreen::Workspace(w) = &mut this.screen else {
                        return;
                    };
                    if w.project.summary.id != project_id
                        || w.live_compile_inflight
                        || w.live_compile_pending
                        || (w.tools_open && !w.preview_fullscreen)
                    {
                        return;
                    }
                    let (desired_key, _) = w.compute_preview_zoom_key(w.last_window_width, cx);
                    if let Some(snap) = w.preview_render_cache.get(&desired_key)
                        && snap.has_missing_pyramids()
                    {
                        job = Some((snap, desired_key.compile_revision, w.preview_blur_config));
                    }
                });
                job
            };

            if let Some((snap, target_rev, blur_config)) = upgrade_job {
                let upgraded = cx
                    .background_executor()
                    .spawn(async move { Arc::new(upgrade_snapshot_pyramids(&snap, &blur_config)) })
                    .await;
                let mut still_active = false;
                let _ = this.update(cx, |this, cx| {
                    let AppScreen::Workspace(w) = &mut this.screen else {
                        return;
                    };
                    if w.project.summary.id == project_id
                        && w.compile_revision == target_rev
                        && !w.live_compile_inflight
                    {
                        w.preview_render_cache.insert(upgraded);
                        still_active = true;
                        cx.notify();
                    }
                });
                if !still_active {
                    return;
                }
            }

            // Now pre-warm preset zoom levels while idle so zooming stays instantaneous.
            let prewarm_setup = {
                let mut setup = None;
                let _ = this.update(cx, |this, cx| {
                    let AppScreen::Workspace(w) = &mut this.screen else {
                        return;
                    };
                    if w.project.summary.id != project_id
                        || w.live_compile_inflight
                        || w.live_compile_pending
                        || (w.tools_open && !w.preview_fullscreen)
                    {
                        return;
                    }
                    let (desired_key, _) = w.compute_preview_zoom_key(w.last_window_width, cx);
                    let (raw_pt_w, raw_pt_h) = w.page_size.dimensions_pt();
                    let pt_w = if w.rotation_deg % 180 == 0 {
                        raw_pt_w
                    } else {
                        raw_pt_h
                    };
                    let base_paper_w = (pt_w * 0.85).clamp(360.0, 820.0);
                    let mut missing = Vec::new();
                    for pct in PREWARM_ZOOM_PERCENTS {
                        let w_px = (base_paper_w * (pct as f32 / 100.0)).clamp(220.0, 1800.0);
                        let bucket = quantize_paper_width(w_px);
                        let mut preset_key = desired_key.clone();
                        preset_key.paper_w_bucket = bucket;
                        if w.preview_render_cache.get(&preset_key).is_none()
                            && !missing.contains(&preset_key)
                        {
                            missing.push(preset_key);
                        }
                    }
                    if missing.is_empty() {
                        return;
                    }
                    let pages_to_render: Vec<Vec<DocBlock>> = match w.preview_layout {
                        PreviewLayout::Continuous => vec![w.compile_result.doc.blocks.clone()],
                        PreviewLayout::Segmented => {
                            if w.cached_pages.is_empty() {
                                vec![Vec::new()]
                            } else {
                                w.cached_pages.clone()
                            }
                        }
                    };
                    setup = Some((
                        desired_key.compile_revision,
                        missing,
                        w.compile_result.clone(),
                        pages_to_render,
                        w.preview_blur_config,
                    ));
                });
                setup
            };

            let Some((target_rev, missing, comp, pages, blur_config)) = prewarm_setup else {
                return;
            };
            let project_dir = this
                .read_with(cx, |this, _| this.storage.project_dir(&project_id))
                .ok();
            let Some(project_dir) = project_dir else {
                return;
            };

            for k in missing {
                let dir = project_dir.clone();
                let comp_c = comp.clone();
                let pages_c = pages.clone();
                let snap = cx
                    .background_executor()
                    .spawn(async move {
                        Arc::new(render_document_snapshot(
                            &dir,
                            &comp_c,
                            &pages_c,
                            k,
                            &blur_config,
                        ))
                    })
                    .await;
                let mut keep_going = false;
                let _ = this.update(cx, |this, _| {
                    if let AppScreen::Workspace(w) = &mut this.screen
                        && w.project.summary.id == project_id
                        && w.compile_revision == target_rev
                        && !w.live_compile_inflight
                        && !w.live_compile_pending
                    {
                        w.preview_render_cache.insert(snap);
                        keep_going = true;
                    }
                });
                if !keep_going {
                    break;
                }
            }
        });

        if let AppScreen::Workspace(w) = &mut self.screen {
            w._preview_idle_task = Some(idle_task);
        }
    }

    fn save_active_buffer(&mut self, cx: &mut Context<Self>) {
        let AppScreen::Workspace(w) = &mut self.screen else {
            return;
        };
        w._save_task = None;
        w.dirty_file = None;
        if let Some(OpenTab::File(f)) = w.open_tabs.get(w.active_tab).cloned()
            && !is_image_file(&f)
        {
            let text = w.editor.read(cx).text().to_string();
            w.file_buffers.insert(f.clone(), text.clone());
            let _ = self
                .storage
                .save_file_text(&w.project.summary.id, &f, &text);
        }
    }

    pub fn open_file_tab(&mut self, file_name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_preview_edit(cx);
        self.save_active_buffer(cx);
        let AppScreen::Workspace(w) = &mut self.screen else {
            return;
        };
        if let Some(idx) = w
            .open_tabs
            .iter()
            .position(|t| matches!(t, OpenTab::File(f) if f == file_name))
        {
            w.active_tab = idx;
        } else {
            w.open_tabs.push(OpenTab::File(file_name.to_string()));
            w.active_tab = w.open_tabs.len() - 1;
        }

        if !is_image_file(file_name) {
            let text = w
                .file_buffers
                .get(file_name)
                .cloned()
                .or_else(|| {
                    self.storage
                        .load_file_text(&w.project.summary.id, file_name)
                        .ok()
                })
                .unwrap_or_default();
            w.file_buffers.insert(file_name.to_string(), text.clone());
            w.editor.update(cx, |ed, cx| ed.set_text(&text, cx));
            w.outline = parse_outline(&text);
            w.stats = compute_stats(&text);
            window.focus(&w.editor.focus_handle(cx));
        }
        cx.notify();
    }

    pub fn activate_tab(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_preview_edit(cx);
        self.save_active_buffer(cx);
        let AppScreen::Workspace(w) = &mut self.screen else {
            return;
        };
        if idx >= w.open_tabs.len() {
            return;
        }
        w.active_tab = idx;
        match w.open_tabs[idx].clone() {
            OpenTab::File(fname) => {
                if !is_image_file(&fname) {
                    let text = w.file_buffers.get(&fname).cloned().unwrap_or_default();
                    w.editor.update(cx, |ed, cx| ed.set_text(&text, cx));
                    w.outline = parse_outline(&text);
                    w.stats = compute_stats(&text);
                    window.focus(&w.editor.focus_handle(cx));
                }
            }
            OpenTab::Chat(_) => {
                window.focus(&w.chat_tab_input.focus_handle(cx));
            }
        }
        cx.notify();
    }

    pub fn close_tab(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        let AppScreen::Workspace(w) = &mut self.screen else {
            return;
        };
        if w.open_tabs.len() <= 1 || idx >= w.open_tabs.len() {
            return;
        }
        w.open_tabs.remove(idx);
        if w.active_tab >= w.open_tabs.len() {
            w.active_tab = w.open_tabs.len() - 1;
        }
        let active = w.active_tab;
        self.activate_tab(active, window, cx);
    }

    pub fn open_new_chat_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let AppScreen::Workspace(w) = &mut self.screen else {
            return;
        };
        let thread = ChatThread {
            id: Uuid::new_v4().to_string(),
            title: "New chat".to_string(),
            created_at: Utc::now(),
            messages: Vec::new(),
        };
        let tid = thread.id.clone();
        w.project.meta.chats.insert(0, thread);
        let _ = self
            .storage
            .save_project_meta(&w.project.summary.id, &w.project.meta);
        w.open_tabs.push(OpenTab::Chat(tid));
        w.active_tab = w.open_tabs.len() - 1;
        window.focus(&w.chat_tab_input.focus_handle(cx));
        cx.notify();
    }

    pub fn open_existing_chat_tab(
        &mut self,
        chat_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let AppScreen::Workspace(w) = &mut self.screen else {
            return;
        };
        if let Some(idx) = w
            .open_tabs
            .iter()
            .position(|t| matches!(t, OpenTab::Chat(id) if id == chat_id))
        {
            w.active_tab = idx;
        } else {
            w.open_tabs.push(OpenTab::Chat(chat_id.to_string()));
            w.active_tab = w.open_tabs.len() - 1;
        }
        window.focus(&w.chat_tab_input.focus_handle(cx));
        cx.notify();
    }

    pub fn submit_dock_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prompt = match &self.screen {
            AppScreen::Workspace(w) => w.dock_input.read(cx).text().trim().to_string(),
            _ => return,
        };
        if prompt.is_empty() {
            return;
        }
        if let AppScreen::Workspace(w) = &mut self.screen {
            w.dock_input.update(cx, |ti, cx| ti.clear(cx));
        }
        self.create_chat_with_prompt(&prompt, cx);
        if let AppScreen::Workspace(w) = &self.screen {
            window.focus(&w.chat_tab_input.focus_handle(cx));
        }
    }

    fn create_chat_with_prompt(&mut self, prompt: &str, cx: &mut Context<Self>) {
        let AppScreen::Workspace(w) = &mut self.screen else {
            return;
        };
        let short_title: String = prompt.chars().take(24).collect();
        let thread = ChatThread {
            id: Uuid::new_v4().to_string(),
            title: if short_title.is_empty() {
                "New chat".to_string()
            } else {
                short_title
            },
            created_at: Utc::now(),
            messages: vec![
                ChatMessage {
                    role: ChatRole::User,
                    content: prompt.to_string(),
                    timestamp: Utc::now(),
                },
                ChatMessage {
                    role: ChatRole::Assistant,
                    content: make_placeholder_ai_reply(prompt),
                    timestamp: Utc::now(),
                },
            ],
        };
        let tid = thread.id.clone();
        w.project.meta.chats.insert(0, thread);
        let _ = self
            .storage
            .save_project_meta(&w.project.summary.id, &w.project.meta);
        w.open_tabs.push(OpenTab::Chat(tid));
        w.active_tab = w.open_tabs.len() - 1;
        cx.notify();
    }

    pub fn submit_active_chat_tab(&mut self, chat_id: &str, cx: &mut Context<Self>) {
        let prompt = match &self.screen {
            AppScreen::Workspace(w) => w.chat_tab_input.read(cx).text().trim().to_string(),
            _ => return,
        };
        if prompt.is_empty() {
            return;
        }
        if let AppScreen::Workspace(w) = &mut self.screen {
            w.chat_tab_input.update(cx, |ti, cx| ti.clear(cx));
        }
        self.send_chat_message(chat_id, &prompt, cx);
    }

    pub fn send_chat_message(&mut self, chat_id: &str, prompt: &str, cx: &mut Context<Self>) {
        let AppScreen::Workspace(w) = &mut self.screen else {
            return;
        };
        if let Some(thread) = w.project.meta.chats.iter_mut().find(|c| c.id == chat_id) {
            if thread.messages.is_empty() {
                let short: String = prompt.chars().take(24).collect();
                if !short.is_empty() {
                    thread.title = short;
                }
            }
            thread.messages.push(ChatMessage {
                role: ChatRole::User,
                content: prompt.to_string(),
                timestamp: Utc::now(),
            });
            thread.messages.push(ChatMessage {
                role: ChatRole::Assistant,
                content: make_placeholder_ai_reply(prompt),
                timestamp: Utc::now(),
            });
            let _ = self
                .storage
                .save_project_meta(&w.project.summary.id, &w.project.meta);
        }
        cx.notify();
    }

    pub fn create_workspace_file(&mut self, name: String, cx: &mut Context<Self>) {
        let AppScreen::Workspace(w) = &mut self.screen else {
            return;
        };
        let trimmed = name.trim().to_string();
        if trimmed.is_empty() {
            w.new_file_open = false;
            cx.notify();
            return;
        }
        match self.storage.create_file(&w.project.summary.id, &trimmed) {
            Ok(()) => {
                if let Ok(reloaded) = self.storage.load_project(&w.project.summary.id) {
                    w.project.files = reloaded.files;
                }
                w.new_file_open = false;
                w.new_file_input.update(cx, |ti, cx| ti.clear(cx));
                self.show_toast(format!("Created {trimmed}"), cx);
            }
            Err(e) => self.show_toast(format!("Create file failed: {e}"), cx),
        }
        cx.notify();
    }

    pub fn jump_editor_to_line(
        &mut self,
        line_1based: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let main_file = match &self.screen {
            AppScreen::Workspace(w) => w.project.summary.active_main_file.clone(),
            _ => return,
        };
        self.open_file_tab(&main_file, window, cx);
        if let AppScreen::Workspace(w) = &mut self.screen {
            w.editor.update(cx, |ed, cx| ed.jump_to_line(line_1based, cx));
            window.focus(&w.editor.focus_handle(cx));
        }
        cx.notify();
    }

    pub fn run_compile(&mut self, cx: &mut Context<Self>) {
        self.save_active_buffer(cx);
        let AppScreen::Workspace(w) = &mut self.screen else {
            return;
        };
        let main = w.project.summary.active_main_file.clone();
        let source = w.file_buffers.get(&main).cloned().unwrap_or_default();
        w.compile_result = compile_project(
            &self.storage.project_dir(&w.project.summary.id),
            &main,
            &source,
            &w.project.files,
            w.project.summary.tex_engine,
            true,
        );
        w.compile_revision = w.compile_revision.wrapping_add(1);
        w._compile_task = None;
        w._preview_idle_task = None;
        w._preview_render_task = None;
        w.preview_render_inflight = None;
        w.live_compile_inflight = false;
        w.live_compile_pending = false;
        let label = w.compile_result.engine_label.clone();
        self.show_toast(format!("Compiled with {label}"), cx);
    }

    pub fn download_current_pdf(&mut self, cx: &mut Context<Self>) {
        self.save_active_buffer(cx);
        let AppScreen::Workspace(w) = &self.screen else {
            return;
        };
        let project_id = w.project.summary.id.clone();
        let project_name = w.project.summary.name.clone();
        let main_file = w.project.summary.active_main_file.clone();
        let source = w.file_buffers.get(&main_file).cloned().unwrap_or_default();
        let engine = w.project.summary.tex_engine;
        let page_size = w.page_size;

        let sanitized: String = project_name
            .chars()
            .map(|c| {
                if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                    '_'
                } else {
                    c
                }
            })
            .collect();
        let stem = sanitized.trim();
        let file_stem = if stem.is_empty() {
            "prism-document"
        } else {
            stem
        };

        let download_dir = dirs::download_dir()
            .or_else(dirs::desktop_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let out_path = download_dir.join(format!("{file_stem}.pdf"));

        match crate::latex::pdf_export::export_project_pdf(
            &self.storage.project_dir(&project_id),
            &main_file,
            &source,
            engine,
            page_size,
            &out_path,
        ) {
            Ok(_) => self.show_toast(format!("Saved PDF to {}", out_path.display()), cx),
            Err(e) => self.show_toast(format!("PDF export failed: {e}"), cx),
        }
    }

    pub fn set_engine(&mut self, engine: TexEngine, cx: &mut Context<Self>) {
        self.open_menu = None;
        if let AppScreen::Workspace(w) = &mut self.screen {
            w.project.summary.tex_engine = engine;
            let _ = self.storage.save_project_summary(&w.project.summary);
        }
        self.run_compile(cx);
    }

    pub fn create_workspace_snapshot(&mut self, cx: &mut Context<Self>) {
        self.save_active_buffer(cx);
        let AppScreen::Workspace(w) = &mut self.screen else {
            return;
        };
        match self
            .storage
            .create_snapshot(&w.project.summary.id, "Edited workspace")
        {
            Ok(meta) => {
                w.project.meta = meta;
                self.show_toast("Version snapshot saved", cx);
            }
            Err(e) => self.show_toast(format!("Snapshot failed: {e}"), cx),
        }
    }

    pub fn restore_workspace_snapshot(
        &mut self,
        version_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pid = match &self.screen {
            AppScreen::Workspace(w) => w.project.summary.id.clone(),
            _ => return,
        };
        if let Err(e) = self.storage.restore_snapshot(&pid, version_id) {
            self.show_toast(format!("Restore failed: {e}"), cx);
            return;
        }
        self.open_project(&pid, window, cx);
        self.show_toast("Restored version snapshot", cx);
    }

    pub fn add_workspace_comment(&mut self, cx: &mut Context<Self>) {
        let AppScreen::Workspace(w) = &mut self.screen else {
            return;
        };
        let body = w.comment_draft_input.read(cx).text().trim().to_string();
        if body.is_empty() {
            return;
        }
        let line = w.editor.read(cx).current_line_1based();
        let file = match w.open_tabs.get(w.active_tab) {
            Some(OpenTab::File(f)) => f.clone(),
            _ => w.project.summary.active_main_file.clone(),
        };
        w.project.meta.comments.insert(
            0,
            CommentItem {
                id: Uuid::new_v4().to_string(),
                file,
                line,
                author: "You".to_string(),
                body,
                resolved: false,
                created_at: Utc::now(),
            },
        );
        w.comment_draft_input.update(cx, |ti, cx| ti.clear(cx));
        let _ = self
            .storage
            .save_project_meta(&w.project.summary.id, &w.project.meta);
        cx.notify();
    }

    pub fn toggle_comment_resolved(&mut self, cid: &str, cx: &mut Context<Self>) {
        let AppScreen::Workspace(w) = &mut self.screen else {
            return;
        };
        if let Some(c) = w.project.meta.comments.iter_mut().find(|c| c.id == cid) {
            c.resolved = !c.resolved;
        }
        let _ = self
            .storage
            .save_project_meta(&w.project.summary.id, &w.project.meta);
        cx.notify();
    }

    pub fn sync_editor_to_pdf(&mut self, cx: &mut Context<Self>) {
        let AppScreen::Workspace(w) = &mut self.screen else {
            return;
        };
        let cur_line = w.editor.read(cx).current_line_1based();
        let heading = w
            .outline
            .iter()
            .rfind(|e| e.line <= cur_line)
            .or_else(|| w.outline.first())
            .map(|e| e.title.clone());
        w.highlighted_heading = heading.clone();
        if let Some(h) = heading {
            self.show_toast(format!("Synced preview to {h}"), cx);
        }
    }

    pub fn trigger_ai_fix_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let summary = match &self.screen {
            AppScreen::Workspace(w) => {
                if w.compile_result.diagnostics.is_empty() {
                    "Check my LaTeX document for any formatting issues.".to_string()
                } else {
                    let list: Vec<String> = w
                        .compile_result
                        .diagnostics
                        .iter()
                        .map(|d| format!("- {}:{} — {}", d.file, d.line, d.message))
                        .collect();
                    format!("Fix all warnings and errors:\n{}", list.join("\n"))
                }
            }
            _ => return,
        };
        self.create_chat_with_prompt(&summary, cx);
        if let AppScreen::Workspace(w) = &self.screen {
            window.focus(&w.chat_tab_input.focus_handle(cx));
        }
    }

    pub fn trigger_ai_fix_one(
        &mut self,
        diag: &DiagnosticItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let prompt = format!("Fix {} at {}:{}: {}", "issue", diag.file, diag.line, diag.message);
        self.create_chat_with_prompt(&prompt, cx);
        if let AppScreen::Workspace(w) = &self.screen {
            window.focus(&w.chat_tab_input.focus_handle(cx));
        }
    }

    fn on_close_overlay(&mut self, _: &AppCloseOverlay, _: &mut Window, cx: &mut Context<Self>) {
        self.open_menu = None;
        self.modal = None;
        self.toast = None;
        if let AppScreen::Workspace(w) = &self.screen
            && w.active_preview_edit.is_some()
        {
            self.cancel_preview_edit(cx);
            return;
        }
        if let AppScreen::Workspace(w) = &mut self.screen {
            if w.pdf_search_open {
                w.pdf_search_open = false;
            } else {
                w.preview_fullscreen = false;
            }
        }
        cx.notify();
    }

    fn on_save_shortcut(&mut self, _: &AppSave, _: &mut Window, cx: &mut Context<Self>) {
        self.save_active_buffer(cx);
        if matches!(self.screen, AppScreen::Workspace(_)) {
            self.run_compile(cx);
        }
    }

    fn on_focus_ai_dock(&mut self, _: &AppFocusAiDock, window: &mut Window, cx: &mut Context<Self>) {
        if let AppScreen::Workspace(w) = &self.screen {
            window.focus(&w.dock_input.focus_handle(cx));
        }
    }

    fn on_zoom_fit(&mut self, _: &AppZoomFit, _: &mut Window, cx: &mut Context<Self>) {
        if let AppScreen::Workspace(w) = &mut self.screen {
            w.zoom = ZoomLevel::Fit;
            cx.notify();
        }
    }

    fn on_zoom_in(&mut self, _: &AppZoomIn, _: &mut Window, cx: &mut Context<Self>) {
        if let AppScreen::Workspace(w) = &mut self.screen {
            w.zoom = zoom_step(w.zoom, true);
            cx.notify();
        }
    }

    fn on_zoom_out(&mut self, _: &AppZoomOut, _: &mut Window, cx: &mut Context<Self>) {
        if let AppScreen::Workspace(w) = &mut self.screen {
            w.zoom = zoom_step(w.zoom, false);
            cx.notify();
        }
    }

    fn on_toggle_fullscreen(
        &mut self,
        _: &AppToggleFullscreenPreview,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let AppScreen::Workspace(w) = &mut self.screen {
            w.preview_fullscreen = !w.preview_fullscreen;
            cx.notify();
        }
    }

    fn on_root_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let AppScreen::Workspace(w) = &mut self.screen else {
            return;
        };
        if let Some(drag) = w.pdf_selection_drag.clone() {
            let win_w = f32::from(window.bounds().size.width);
            if let Some(hit) =
                Self::hit_test_preview_page_pos(w, drag.page_idx, event.position, win_w, cx)
            {
                let (desired_key, _) = w.compute_preview_zoom_key(win_w, cx);
                let rects = w
                    .preview_render_cache
                    .find_best_for_display(&desired_key)
                    .and_then(|snap| snap.pages.get(drag.page_idx).cloned())
                    .and_then(|page| page.extract_selection(drag.anchor, hit))
                    .map(|sel| sel.rects_logical);
                if let Some(d) = w.pdf_selection_drag.as_mut() {
                    d.focus = hit;
                }
                w.pdf_selection_rects = rects.map(|r| (drag.page_idx, r));
                cx.notify();
            }
            return;
        }
        let Some(splitter) = w.dragging_splitter else {
            return;
        };
        let win_w = f32::from(window.bounds().size.width).max(900.0);
        let mx = f32::from(event.position.x);
        match splitter {
            SplitterKind::Left => {
                let max_sidebar = (win_w
                    - 16.0
                    - 16.0
                    - MIN_EDITOR_WIDTH
                    - w.right_pane_width.max(MIN_RIGHT_PANE_WIDTH))
                .clamp(MIN_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH);
                let next = (mx - 10.0).clamp(MIN_SIDEBAR_WIDTH, max_sidebar);
                if (w.sidebar_width - next).abs() < 0.5 {
                    return;
                }
                w.sidebar_width = next;
            }
            SplitterKind::Right => {
                let next = clamp_right_pane_width(
                    win_w - mx - 10.0,
                    win_w,
                    w.sidebar_open,
                    w.sidebar_width,
                );
                if (w.right_pane_width - next).abs() < 0.5 {
                    return;
                }
                w.right_pane_width = next;
            }
        }
        cx.notify();
    }

    fn on_root_mouse_up(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let finished_drag = if let AppScreen::Workspace(w) = &mut self.screen {
            w.dragging_splitter = None;
            if let Some(drag) = w.pdf_selection_drag.as_ref() {
                let win_w = f32::from(window.bounds().size.width);
                if let Some(hit) =
                    Self::hit_test_preview_page_pos(w, drag.page_idx, event.position, win_w, cx)
                    && let Some(d) = w.pdf_selection_drag.as_mut()
                {
                    d.focus = hit;
                }
            }
            w.pdf_selection_drag.take()
        } else {
            None
        };
        if let Some(drag) = finished_drag
            && drag.anchor != drag.focus
        {
            self.open_preview_inline_edit(drag.page_idx, drag.anchor, drag.focus, window, cx);
        }
    }

    pub fn refresh_pdf_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_preview_edit(cx);
        if let AppScreen::Workspace(w) = &mut self.screen {
            w.pdf_selection_drag = None;
            w.pdf_selection_rects = None;
        }
        self.save_active_buffer(cx);

        let window_width = f32::from(window.bounds().size.width).max(900.0);
        let (pid, main_file) = match &self.screen {
            AppScreen::Workspace(w) => (
                w.project.summary.id.clone(),
                w.project.summary.active_main_file.clone(),
            ),
            AppScreen::Dashboard => return,
        };
        let reloaded_files = self
            .storage
            .load_project(&pid)
            .ok()
            .map(|p| p.files);
        let disk_main = self.storage.load_file_text(&pid, &main_file).ok();
        let project_dir = self.storage.project_dir(&pid);

        if let AppScreen::Workspace(w) = &mut self.screen {
            if let Some(files) = reloaded_files {
                w.project.files = files;
            }
            let source = disk_main
                .or_else(|| w.file_buffers.get(&main_file).cloned())
                .unwrap_or_default();
            w.file_buffers.insert(main_file.clone(), source.clone());
            w.outline = parse_outline(&source);
            w.stats = compute_stats(&source);
            w.compile_result = compile_project(
                &project_dir,
                &main_file,
                &source,
                &w.project.files,
                w.project.summary.tex_engine,
                true,
            );
            w.compile_revision = w.compile_revision.wrapping_add(1);
            w.preview_render_cache.clear();
            w.preview_render_cache.drain_dropped_images(window, cx);
            w.preview_blur_cache.replace(PreviewBlurCache::new());
            w._compile_task = None;
            w._preview_idle_task = None;
            w._preview_render_task = None;
            w.preview_render_inflight = None;
            w.live_compile_inflight = false;
            w.live_compile_pending = false;
            w.last_window_width = window_width;
            w.ensure_preview_caches(cx);

            let (desired_key, _) = w.compute_preview_zoom_key(window_width, cx);
            let pages_for_render: Vec<Vec<DocBlock>> = match w.preview_layout {
                PreviewLayout::Continuous => vec![w.compile_result.doc.blocks.clone()],
                PreviewLayout::Segmented => {
                    if w.cached_pages.is_empty() {
                        vec![Vec::new()]
                    } else {
                        w.cached_pages.clone()
                    }
                }
            };
            let fresh_snapshot = Arc::new(render_document_snapshot(
                &project_dir,
                &w.compile_result,
                &pages_for_render,
                desired_key,
                &w.preview_blur_config,
            ));
            w.preview_render_cache.insert(fresh_snapshot);
        }

        self.show_toast("Preview refreshed", cx);
        cx.notify();
    }

    fn hit_test_preview_page_pos(
        ws: &WorkspaceState,
        page_idx: usize,
        pos: gpui::Point<gpui::Pixels>,
        window_width: f32,
        cx: &App,
    ) -> Option<(usize, usize)> {
        let placements = ws.pdf_page_placements.borrow();
        let placement = placements.iter().find(|p| p.page_index == page_idx)?;
        if placement.bounds[2] <= 0.0 {
            return None;
        }
        let (desired_key, _) = ws.compute_preview_zoom_key(window_width, cx);
        let snapshot = ws.preview_render_cache.find_best_for_display(&desired_key)?;
        let page_asset = snapshot.pages.get(page_idx)?;
        if page_asset.logical_w <= 0.0 {
            return None;
        }
        let ratio = placement.bounds[2] / page_asset.logical_w;
        let logical_x = (f32::from(pos.x) - placement.bounds[0]) / ratio;
        let logical_y = (f32::from(pos.y) - placement.bounds[1]) / ratio;
        page_asset.hit_test_char(logical_x, logical_y)
    }

    pub fn on_preview_page_mouse_down(
        &mut self,
        page_idx: usize,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_menu = None;
        self.commit_preview_edit(cx);

        let win_w = f32::from(window.bounds().size.width);
        enum DownAction {
            OpenRange((usize, usize), (usize, usize)),
            StartDrag((usize, usize)),
        }

        let action = {
            let AppScreen::Workspace(w) = &mut self.screen else {
                return;
            };
            w.pdf_selection_drag = None;
            w.pdf_selection_rects = None;
            let Some(hit) = Self::hit_test_preview_page_pos(w, page_idx, event.position, win_w, cx)
            else {
                cx.notify();
                return;
            };

            let (desired_key, _) = w.compute_preview_zoom_key(win_w, cx);
            let page_opt = w
                .preview_render_cache
                .find_best_for_display(&desired_key)
                .and_then(|snap| snap.pages.get(page_idx).cloned());

            if event.click_count >= 3 {
                let line_len = page_opt
                    .as_ref()
                    .and_then(|p| p.text_lines.get(hit.0))
                    .map(|l| l.char_bytes.len().saturating_sub(1))
                    .unwrap_or(0);
                if line_len > 0 {
                    Some(DownAction::OpenRange((hit.0, 0), (hit.0, line_len)))
                } else {
                    None
                }
            } else if event.click_count == 2 {
                if let Some((ws_c, we_c)) = page_opt
                    .as_ref()
                    .and_then(|p| p.word_range_at(hit.0, hit.1))
                    && ws_c < we_c
                {
                    Some(DownAction::OpenRange((hit.0, ws_c), (hit.0, we_c)))
                } else {
                    None
                }
            } else {
                Some(DownAction::StartDrag(hit))
            }
        };

        match action {
            Some(DownAction::OpenRange(a, b)) => {
                self.open_preview_inline_edit(page_idx, a, b, window, cx);
            }
            Some(DownAction::StartDrag(hit)) => {
                if let AppScreen::Workspace(w) = &mut self.screen {
                    w.pdf_selection_drag = Some(PdfSelectionDrag {
                        page_idx,
                        anchor: hit,
                        focus: hit,
                    });
                }
                cx.notify();
            }
            None => cx.notify(),
        }
    }

    fn open_preview_inline_edit(
        &mut self,
        page_idx: usize,
        a: (usize, usize),
        b: (usize, usize),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let win_w = f32::from(window.bounds().size.width);
        let AppScreen::Workspace(w) = &mut self.screen else {
            return;
        };
        let (desired_key, _) = w.compute_preview_zoom_key(win_w, cx);
        let Some(snapshot) = w.preview_render_cache.find_best_for_display(&desired_key) else {
            w.pdf_selection_rects = None;
            cx.notify();
            return;
        };
        let Some(page_asset) = snapshot.pages.get(page_idx) else {
            w.pdf_selection_rects = None;
            cx.notify();
            return;
        };
        let Some(sel) = page_asset.extract_selection(a, b) else {
            w.pdf_selection_rects = None;
            cx.notify();
            return;
        };

        let start = if a <= b { a } else { b };
        let sel_lower: String = sel
            .selected_text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase();
        let mut prefix_text = String::new();
        for p in 0..page_idx {
            for line in snapshot.pages[p].text_lines.iter() {
                if !prefix_text.is_empty() && !line.text.is_empty() {
                    prefix_text.push(' ');
                }
                prefix_text.push_str(&line.text);
            }
        }
        for (li, line) in page_asset.text_lines.iter().enumerate() {
            if li < start.0 {
                if !prefix_text.is_empty() && !line.text.is_empty() {
                    prefix_text.push(' ');
                }
                prefix_text.push_str(&line.text);
            } else if li == start.0 {
                let n = line.char_bytes.len().saturating_sub(1);
                let c0 = start.1.min(n);
                if c0 > 0 {
                    if !prefix_text.is_empty() {
                        prefix_text.push(' ');
                    }
                    prefix_text.push_str(&line.text[..line.char_bytes[c0]]);
                }
                break;
            }
        }
        let prefix_lower: String = prefix_text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase();
        let occurrence_hint = if sel_lower.is_empty() {
            0
        } else {
            prefix_lower.matches(&sel_lower).count()
        };

        let latex_file = match w.open_tabs.get(w.active_tab) {
            Some(OpenTab::File(f))
                if *f == w.project.summary.active_main_file || f.ends_with(".tex") =>
            {
                f.clone()
            }
            _ => w.project.summary.active_main_file.clone(),
        };
        let source = w.file_buffers.get(&latex_file).cloned().unwrap_or_default();

        if let Some(target) = find_editable_latex_range(
            &source,
            &sel.selected_text,
            &sel.context_before,
            &sel.context_after,
            occurrence_hint,
        ) {
            w.active_preview_edit = Some(PreviewInlineEdit {
                page_idx,
                anchor_rect_logical: sel.anchor_rect_logical,
                selection_rects_logical: sel.rects_logical.clone(),
                latex_file,
                latex_range: target.range,
                original_latex: target.original_latex,
                has_pushed_undo: false,
            });
            w.pdf_selection_rects = Some((page_idx, sel.rects_logical));
            w.preview_edit_input.update(cx, |ti, cx| {
                ti.set_text(target.editable_plain, cx);
                ti.select_all_text(cx);
            });
            let focus_handle = w.preview_edit_input.focus_handle(cx);
            window.focus(&focus_handle);
            cx.notify();
        } else {
            w.pdf_selection_rects = None;
            self.show_toast("Selected text is generated and cannot be edited directly", cx);
        }
    }

    pub fn on_preview_edit_changed(&mut self, cx: &mut Context<Self>) {
        let (new_val, latex_file, old_range, original_latex, push_done, is_open_tab) = {
            let AppScreen::Workspace(w) = &self.screen else {
                return;
            };
            let Some(edit) = &w.active_preview_edit else {
                return;
            };
            let new_val = w.preview_edit_input.read(cx).text().to_string();
            let is_open_tab = matches!(
                w.open_tabs.get(w.active_tab),
                Some(OpenTab::File(f)) if f == &edit.latex_file
            );
            (
                new_val,
                edit.latex_file.clone(),
                edit.latex_range.clone(),
                edit.original_latex.clone(),
                edit.has_pushed_undo,
                is_open_tab,
            )
        };

        let replacement = build_safe_latex_replacement(&original_latex, &new_val);
        let new_end = old_range.start + replacement.len();
        let mut dispatch_inactive = false;

        if let AppScreen::Workspace(w) = &mut self.screen {
            if is_open_tab {
                let already_equal = w
                    .editor
                    .read(cx)
                    .text()
                    .get(old_range.clone())
                    .is_some_and(|s| s == replacement);
                if already_equal {
                    return;
                }
                w.applying_preview_edit = true;
                w.editor.update(cx, |ed, cx| {
                    ed.replace_byte_range(old_range.clone(), &replacement, !push_done, cx);
                });
            } else if let Some(buf) = w.file_buffers.get_mut(&latex_file)
                && old_range.start <= old_range.end
                && old_range.end <= buf.len()
                && buf.is_char_boundary(old_range.start)
                && buf.is_char_boundary(old_range.end)
            {
                if &buf[old_range.clone()] == replacement {
                    return;
                }
                buf.replace_range(old_range.clone(), &replacement);
                let updated = buf.clone();
                let _ = self
                    .storage
                    .save_file_content_only(&w.project.summary.id, &latex_file, &updated);
                w.edit_revision = w.edit_revision.wrapping_add(1);
                w._preview_idle_task = None;
                w._preview_render_task = None;
                w.preview_render_inflight = None;
                if !w.live_compile_inflight {
                    w.live_compile_inflight = true;
                    w.live_compile_pending = false;
                    dispatch_inactive = true;
                } else {
                    w.live_compile_pending = true;
                }
            }

            if let Some(edit) = w.active_preview_edit.as_mut() {
                edit.latex_range = old_range.start..new_end;
                edit.has_pushed_undo = true;
            }
        }

        if dispatch_inactive {
            self.dispatch_live_compile_and_render(cx);
        }
    }

    pub fn commit_preview_edit(&mut self, cx: &mut Context<Self>) {
        if let AppScreen::Workspace(w) = &mut self.screen
            && (w.active_preview_edit.is_some() || w.pdf_selection_rects.is_some())
        {
            w.active_preview_edit = None;
            w.pdf_selection_rects = None;
            cx.notify();
        }
    }

    pub fn cancel_preview_edit(&mut self, cx: &mut Context<Self>) {
        let taken = if let AppScreen::Workspace(w) = &mut self.screen {
            w.pdf_selection_rects = None;
            w.active_preview_edit.take()
        } else {
            None
        };
        let Some(edit) = taken else {
            cx.notify();
            return;
        };

        let mut dispatch_inactive = false;
        if edit.has_pushed_undo
            && let AppScreen::Workspace(w) = &mut self.screen
        {
            let is_open_tab = matches!(
                w.open_tabs.get(w.active_tab),
                Some(OpenTab::File(f)) if f == &edit.latex_file
            );
            if is_open_tab {
                let already_equal = w
                    .editor
                    .read(cx)
                    .text()
                    .get(edit.latex_range.clone())
                    .is_some_and(|s| s == edit.original_latex);
                if !already_equal {
                    w.applying_preview_edit = true;
                    w.editor.update(cx, |ed, cx| {
                        ed.replace_byte_range(
                            edit.latex_range.clone(),
                            &edit.original_latex,
                            false,
                            cx,
                        );
                    });
                }
            } else if let Some(buf) = w.file_buffers.get_mut(&edit.latex_file)
                && edit.latex_range.start <= edit.latex_range.end
                && edit.latex_range.end <= buf.len()
                && buf.is_char_boundary(edit.latex_range.start)
                && buf.is_char_boundary(edit.latex_range.end)
                && &buf[edit.latex_range.clone()] != edit.original_latex
            {
                buf.replace_range(edit.latex_range.clone(), &edit.original_latex);
                let updated = buf.clone();
                let _ = self.storage.save_file_content_only(
                    &w.project.summary.id,
                    &edit.latex_file,
                    &updated,
                );
                w.edit_revision = w.edit_revision.wrapping_add(1);
                w._preview_idle_task = None;
                w._preview_render_task = None;
                w.preview_render_inflight = None;
                if !w.live_compile_inflight {
                    w.live_compile_inflight = true;
                    w.live_compile_pending = false;
                    dispatch_inactive = true;
                } else {
                    w.live_compile_pending = true;
                }
            }
        }

        if dispatch_inactive {
            self.dispatch_live_compile_and_render(cx);
        }
        cx.notify();
    }

    pub fn on_preview_scroll_wheel(
        &mut self,
        event: &ScrollWheelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let should_schedule = {
            let AppScreen::Workspace(w) = &mut self.screen else {
                return;
            };
            let (dx, dy) = match event.delta {
                gpui::ScrollDelta::Lines(p) => {
                    let scale = 52.0;
                    if event.modifiers.shift && p.x.abs() < 0.01 {
                        (-p.y * scale, 0.0)
                    } else {
                        (-p.x * scale, -p.y * scale)
                    }
                }
                gpui::ScrollDelta::Pixels(p) => (-f32::from(p.x), -f32::from(p.y)),
            };

            let (max_x, max_y) = w.preview_scroll_bounds(window, cx);
            w.pdf_scroll_x = w.pdf_scroll_x.clamp(0.0, max_x);
            w.pdf_scroll_y = w.pdf_scroll_y.clamp(0.0, max_y);
            let cur_x = w.pdf_scroll_x;
            let cur_y = w.pdf_scroll_y;

            let mut moved = false;
            if dy.abs() > 0.001 && max_y > 0.0 {
                let next_target_y =
                    anim::accumulate_smooth_scroll_target(cur_y, w.pdf_scroll_target_y, dy, max_y);
                if (next_target_y - cur_y).abs() > anim::SCROLL_SETTLE_EPSILON {
                    w.pdf_scroll_target_y = Some(next_target_y);
                    moved = true;
                }
            }
            if dx.abs() > 0.001 && max_x > 0.0 {
                let next_target_x =
                    anim::accumulate_smooth_scroll_target(cur_x, w.pdf_scroll_target_x, dx, max_x);
                if (next_target_x - cur_x).abs() > anim::SCROLL_SETTLE_EPSILON {
                    w.pdf_scroll_target_x = Some(next_target_x);
                    moved = true;
                }
            }

            if !moved {
                return;
            }
            w.pdf_scroll_from_page_jump = false;
            if w.pdf_scroll_last_frame.is_none() {
                w.pdf_scroll_last_frame = Some(Instant::now());
            }
            !w.pdf_scroll_frame_scheduled
        };
        if should_schedule {
            self.schedule_preview_scroll_frame(window, cx);
        }
        cx.notify();
    }

    pub fn step_preview_page(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let window_width = f32::from(window.bounds().size.width);
        let should_schedule = {
            let AppScreen::Workspace(w) = &mut self.screen else {
                return;
            };
            w.ensure_preview_caches(cx);
            let max_pages = w.total_preview_pages();
            let next_page = ((w.current_page as isize) + delta).clamp(1, max_pages as isize) as usize;
            w.current_page = next_page;

            let page_heights = w.preview_page_heights(window_width, cx);
            let raw_target_y = page_scroll_y_offset(&page_heights, w.current_page, 20.0);
            let (_, max_y) = w.preview_scroll_bounds(window, cx);
            let target_y = if max_y > 0.0 {
                raw_target_y.clamp(0.0, max_y)
            } else {
                raw_target_y.max(0.0)
            };
            w.pdf_scroll_target_y = Some(target_y);
            w.pdf_scroll_from_page_jump = true;
            if w.pdf_scroll_last_frame.is_none() {
                w.pdf_scroll_last_frame = Some(Instant::now());
            }
            !w.pdf_scroll_frame_scheduled
        };
        if should_schedule {
            self.schedule_preview_scroll_frame(window, cx);
        }
        cx.notify();
    }

    fn schedule_preview_scroll_frame(&mut self, window: &Window, cx: &mut Context<Self>) {
        let AppScreen::Workspace(w) = &mut self.screen else {
            return;
        };
        if w.pdf_scroll_frame_scheduled {
            return;
        }
        w.pdf_scroll_frame_scheduled = true;
        let weak = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            let _ = weak.update(cx, |this, cx| {
                if let AppScreen::Workspace(w) = &mut this.screen {
                    w.pdf_scroll_frame_scheduled = false;
                }
                this.tick_preview_scroll(window, cx);
            });
        });
    }

    fn tick_preview_scroll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let window_width = f32::from(window.bounds().size.width);
        let reschedule = {
            let AppScreen::Workspace(w) = &mut self.screen else {
                return;
            };
            if w.pdf_scroll_target_x.is_none() && w.pdf_scroll_target_y.is_none() {
                w.pdf_scroll_last_frame = None;
                w.pdf_scroll_from_page_jump = false;
                return;
            }
            let (max_x, max_y) = w.preview_scroll_bounds(window, cx);
            let cur_x = w.pdf_scroll_x.clamp(0.0, max_x);
            let cur_y = w.pdf_scroll_y.clamp(0.0, max_y);

            let now = Instant::now();
            let dt = w
                .pdf_scroll_last_frame
                .map(|prev| now.duration_since(prev).as_secs_f32())
                .unwrap_or(1.0 / 60.0)
                .clamp(1.0 / 240.0, 0.05);
            w.pdf_scroll_last_frame = Some(now);

            let mut any_active = false;
            let next_x = if let Some(raw_tx) = w.pdf_scroll_target_x {
                let tx = raw_tx.clamp(0.0, max_x);
                let (nx, _, settled) = anim::lenis_damp_step(cur_x, tx, dt);
                if settled {
                    w.pdf_scroll_target_x = None;
                } else {
                    w.pdf_scroll_target_x = Some(tx);
                    any_active = true;
                }
                nx
            } else {
                cur_x
            };

            let next_y = if let Some(raw_ty) = w.pdf_scroll_target_y {
                let ty = raw_ty.clamp(0.0, max_y);
                let (ny, _, settled) = anim::lenis_damp_step(cur_y, ty, dt);
                if settled {
                    w.pdf_scroll_target_y = None;
                } else {
                    w.pdf_scroll_target_y = Some(ty);
                    any_active = true;
                }
                ny
            } else {
                cur_y
            };

            w.pdf_scroll_x = next_x;
            w.pdf_scroll_y = next_y;
            if !w.pdf_scroll_from_page_jump && w.preview_layout == PreviewLayout::Segmented {
                let page_heights = w.preview_page_heights(window_width, cx);
                w.current_page = page_for_scroll_y(&page_heights, next_y, 20.0);
            }

            if !any_active {
                w.pdf_scroll_last_frame = None;
                w.pdf_scroll_from_page_jump = false;
            }
            any_active
        };
        cx.notify();
        if reschedule {
            self.schedule_preview_scroll_frame(window, cx);
        }
    }

    fn ensure_preview_rendered(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let window_width = f32::from(window.bounds().size.width);
        let (
            project_id,
            desired_key,
            missing_keys,
            compile_result,
            pages_to_render,
            blur_config,
            prev_snapshot,
        ) = {
            let AppScreen::Workspace(w) = &mut self.screen else {
                return;
            };
            w.last_window_width = window_width;
            w.preview_render_cache.drain_dropped_images(window, cx);
            if w.tools_open && !w.preview_fullscreen {
                return;
            }
            let (desired_key, _) = w.compute_preview_zoom_key(window_width, cx);
            if w.preview_render_cache.get(&desired_key).is_some() {
                // Active zoom is already rendered (either full pyramid or live-editing fast strip).
                // Let live typing or the 300ms idle upgrade handle pyramid upgrades and presets.
                return;
            }
            if w.live_compile_inflight || w.live_compile_pending {
                return;
            }

            let mut missing = vec![desired_key.clone()];
            if w._preview_idle_task.is_none() {
                let (raw_pt_w, raw_pt_h) = w.page_size.dimensions_pt();
                let pt_w = if w.rotation_deg % 180 == 0 {
                    raw_pt_w
                } else {
                    raw_pt_h
                };
                let base_paper_w = (pt_w * 0.85).clamp(360.0, 820.0);
                for pct in PREWARM_ZOOM_PERCENTS {
                    let w_px = (base_paper_w * (pct as f32 / 100.0)).clamp(220.0, 1800.0);
                    let bucket = quantize_paper_width(w_px);
                    let mut preset_key = desired_key.clone();
                    preset_key.paper_w_bucket = bucket;
                    if w.preview_render_cache.get(&preset_key).is_none()
                        && !missing.contains(&preset_key)
                    {
                        missing.push(preset_key);
                    }
                }
            }

            if w.preview_render_inflight.as_ref() == Some(&missing[0]) {
                return;
            }
            w.preview_render_inflight = Some(missing[0].clone());

            let pages_to_render: Vec<Vec<DocBlock>> = match w.preview_layout {
                PreviewLayout::Continuous => vec![w.compile_result.doc.blocks.clone()],
                PreviewLayout::Segmented => {
                    if w.cached_pages.is_empty() {
                        vec![Vec::new()]
                    } else {
                        w.cached_pages.clone()
                    }
                }
            };
            let prev_snapshot = w.preview_render_cache.find_best_for_display(&desired_key);

            (
                w.project.summary.id.clone(),
                desired_key,
                missing,
                w.compile_result.clone(),
                pages_to_render,
                w.preview_blur_config,
                prev_snapshot,
            )
        };

        let project_dir = self.storage.project_dir(&project_id);
        let task = cx.spawn(async move |this, cx| {
            let mut latest_reuse: Option<Arc<RenderedDocumentSnapshot>> = prev_snapshot;
            for (idx, key) in missing_keys.into_iter().enumerate() {
                let dir = project_dir.clone();
                let comp = compile_result.clone();
                let pages = pages_to_render.clone();
                let k = key.clone();
                let reuse = latest_reuse.clone();
                let snap = cx
                    .background_executor()
                    .spawn(async move {
                        Arc::new(render_document_snapshot_incremental(
                            &dir,
                            &comp,
                            &pages,
                            k,
                            &blur_config,
                            reuse.as_deref(),
                            true,
                        ))
                    })
                    .await;
                if idx == 0 {
                    latest_reuse = Some(snap.clone());
                }

                let mut should_continue = true;
                let _ = this.update(cx, |this, cx| {
                    let AppScreen::Workspace(w) = &mut this.screen else {
                        should_continue = false;
                        return;
                    };
                    if w.project.summary.id != project_id
                        || w.compile_revision != desired_key.compile_revision
                        || w.live_compile_inflight
                        || w.live_compile_pending
                    {
                        if w.preview_render_inflight.as_ref() == Some(&key) {
                            w.preview_render_inflight = None;
                        }
                        should_continue = false;
                        return;
                    }
                    let is_active = key == desired_key || idx == 0;
                    w.preview_render_cache.insert(snap);
                    if w.preview_render_inflight.as_ref() == Some(&key) {
                        w.preview_render_inflight = None;
                    }
                    if is_active {
                        cx.notify();
                    }
                });
                if !should_continue {
                    break;
                }
            }
        });

        if let AppScreen::Workspace(w) = &mut self.screen {
            w._preview_render_task = Some(task);
        }
    }
}

impl Render for PrismApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let AppScreen::Workspace(ws) = &mut self.screen {
            ws.ensure_preview_caches(cx);
            let (max_x, max_y) = ws.preview_scroll_bounds(window, cx);
            ws.pdf_scroll_x = ws.pdf_scroll_x.clamp(0.0, max_x);
            ws.pdf_scroll_y = ws.pdf_scroll_y.clamp(0.0, max_y);
        }
        self.ensure_preview_rendered(window, cx);
        let window_width = f32::from(window.bounds().size.width);
        let main_view = match &self.screen {
            AppScreen::Dashboard => render_dashboard(self, cx),
            AppScreen::Workspace(ws) => render_workspace(self, ws, window_width, cx),
        };

        let overlay = match &self.screen {
            AppScreen::Dashboard => render_dashboard_overlays(self, cx),
            AppScreen::Workspace(ws) => render_workspace_overlays(self, ws, window_width, cx),
        };

        let modal_el = render_modal(self, cx);
        let toast_text = self.toast.clone();
        let (light_top_right, controls_top, controls_right) = match &self.screen {
            AppScreen::Dashboard => (false, 26.0, 20.0),
            AppScreen::Workspace(ws) => {
                let is_pdf_top_right = !ws.tools_open || ws.preview_fullscreen;
                (is_pdf_top_right, 20.0, 16.0)
            }
        };

        div()
            .font_family(ui_font_family())
            .relative()
            .size_full()
            .bg(color(BG_APP))
            .on_action(cx.listener(Self::on_close_overlay))
            .on_action(cx.listener(Self::on_save_shortcut))
            .on_action(cx.listener(Self::on_focus_ai_dock))
            .on_action(cx.listener(Self::on_zoom_fit))
            .on_action(cx.listener(Self::on_zoom_in))
            .on_action(cx.listener(Self::on_zoom_out))
            .on_action(cx.listener(Self::on_toggle_fullscreen))
            .on_mouse_move(cx.listener(Self::on_root_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_root_mouse_up))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.open_menu.is_some() {
                        this.open_menu = None;
                        cx.notify();
                    }
                    this.commit_preview_edit(cx);
                }),
            )
            .child(anim::fade_in(
                ("screen-view", self.screen_transition_seq),
                180,
                main_view,
            ))
            .when_some(overlay, |d, ov| d.child(ov))
            .when_some(modal_el, |d, m| d.child(m))
            .when_some(toast_text, |d, msg| {
                let toast_el = div()
                    .absolute()
                    .right(px(18.0))
                    .px(px(14.0))
                    .py(px(10.0))
                    .rounded(px(12.0))
                    .bg(color(BG_PANEL))
                    .border_1()
                    .border_color(color(BORDER_INPUT))
                    .shadow(menu_shadow())
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(color(TEXT_PRIMARY))
                            .child(msg),
                    )
                    .child(
                        div()
                            .id("dismiss-toast")
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.toast = None;
                                    cx.notify();
                                }),
                            )
                            .text_size(px(12.0))
                            .text_color(color(TEXT_SECONDARY))
                            .child("×"),
                    );
                d.child(anim::slide_from_bottom_abs(
                    ("toast-anim", self.toast_seq),
                    220,
                    18.0,
                    14.0,
                    toast_el,
                ))
            })
            .child(render_floating_window_controls(
                window,
                light_top_right,
                controls_top,
                controls_right,
            ))
    }
}

fn render_modal(app: &PrismApp, cx: &mut Context<PrismApp>) -> Option<AnyElement> {
    let modal = app.modal.as_ref()?;
    let (title, hint, confirm_label) = match modal {
        ActiveModal::RenameProject(_) => ("Rename project", "Enter project name", "Rename"),
        ActiveModal::ImportFolder => (
            "Import project folder",
            "Paste local folder path (e.g. C:\\papers\\my_paper)",
            "Import",
        ),
        ActiveModal::ImportTexFile => (
            "Import .tex file",
            "Paste path to .tex file (e.g. C:\\papers\\main.tex)",
            "Import",
        ),
        ActiveModal::ExportProject(_) => (
            "Export project files",
            "Paste destination directory path",
            "Export",
        ),
    };

    let card = div()
        .w(px(440.0))
        .p(px(20.0))
        .rounded(px(16.0))
        .bg(color(BG_PANEL))
        .border_1()
        .border_color(color(BORDER_DIVIDER))
        .shadow(menu_shadow())
        .flex()
        .flex_col()
        .gap(px(14.0))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .text_size(px(16.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(TEXT_PRIMARY))
                .child(title),
        )
        .child(
            div()
                .text_size(px(12.5))
                .text_color(color(TEXT_SECONDARY))
                .child(hint),
        )
        .child(
            div()
                .h(px(40.0))
                .px(px(12.0))
                .rounded(px(10.0))
                .bg(color(BG_APP))
                .border_1()
                .border_color(color(BORDER_INPUT))
                .flex()
                .items_center()
                .child(app.modal_input.clone()),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .gap(px(10.0))
                .child(
                    div()
                        .id("modal-cancel")
                        .h(px(34.0))
                        .px(px(14.0))
                        .rounded(radius_pill())
                        .bg(color(BG_ACTIVE))
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .active(|s| s.opacity(0.75))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.modal = None;
                                cx.notify();
                            }),
                        )
                        .text_size(px(13.0))
                        .text_color(color(TEXT_PRIMARY))
                        .child("Cancel"),
                )
                .child(
                    div()
                        .id("modal-confirm")
                        .h(px(34.0))
                        .px(px(16.0))
                        .rounded(radius_pill())
                        .bg(color(N50))
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(color(N150)))
                        .active(|s| s.opacity(0.8))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.confirm_modal(cx);
                            }),
                        )
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(N900))
                        .child(confirm_label),
                ),
        );

    let backdrop = div()
        .absolute()
        .inset_0()
        .bg(color_alpha(0x00000099))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.modal = None;
                cx.notify();
            }),
        )
        .child(anim::slide_up_fade("modal-card-anim", 200, 14.0, card));

    Some(anim::fade_in("modal-backdrop-anim", 150, backdrop))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_right_pane_width_respects_minimum_even_for_small_desired_or_narrow_window() {
        assert_eq!(clamp_right_pane_width(200.0, 1440.0, true, 280.0), MIN_RIGHT_PANE_WIDTH);
        assert_eq!(clamp_right_pane_width(300.0, 900.0, true, 280.0), MIN_RIGHT_PANE_WIDTH);
    }

    #[test]
    fn clamp_right_pane_width_caps_to_max_on_wide_window() {
        assert_eq!(
            clamp_right_pane_width(900.0, 1920.0, true, 280.0),
            MAX_RIGHT_PANE_WIDTH
        );
    }

    #[test]
    fn clamp_right_pane_width_caps_gracefully_against_window_width() {
        assert_eq!(clamp_right_pane_width(720.0, 1000.0, false, 280.0), 656.0);
    }

    #[test]
    fn default_right_pane_width_is_at_least_minimum() {
        assert!(DEFAULT_RIGHT_PANE_WIDTH >= MIN_RIGHT_PANE_WIDTH);
    }
}
