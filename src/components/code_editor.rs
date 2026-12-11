use std::borrow::Cow;
use std::collections::{HashMap, VecDeque};
use std::ops::Range;
use std::time::Instant;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, GlobalElementId, KeyBinding,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point,
    ScrollWheelEvent, ShapedLine, SharedString, Style, TextRun, UTF16Selection, Window, actions,
    div, fill, font, point, prelude::*, px, relative, size,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::latex::highlight::highlight_latex_line;
use crate::ui::theme::{
    BG_CODE, BG_PANEL, BORDER_INPUT, FONT_MONO, N450, TEXT_EDITOR_HINT, TEXT_PRIMARY,
    TEXT_SECONDARY, color, color_alpha, radius_pill, ui_font_family,
};

actions!(
    prism_code_editor,
    [
        CeBackspace,
        CeBackspaceWord,
        CeDelete,
        CeLeft,
        CeRight,
        CeUp,
        CeDown,
        CeSelectLeft,
        CeSelectRight,
        CeSelectUp,
        CeSelectDown,
        CeSelectAll,
        CeHome,
        CeEnd,
        CeEnter,
        CeTab,
        CePaste,
        CeCopy,
        CeCut,
        CeUndo,
        CeRedo,
        CePageUp,
        CePageDown,
        CeToggleWordWrap,
    ]
);

pub fn bind_code_editor_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("backspace", CeBackspace, Some("LatexCodeEditor")),
        KeyBinding::new("ctrl-backspace", CeBackspaceWord, Some("LatexCodeEditor")),
        KeyBinding::new("alt-backspace", CeBackspaceWord, Some("LatexCodeEditor")),
        KeyBinding::new("delete", CeDelete, Some("LatexCodeEditor")),
        KeyBinding::new("left", CeLeft, Some("LatexCodeEditor")),
        KeyBinding::new("right", CeRight, Some("LatexCodeEditor")),
        KeyBinding::new("up", CeUp, Some("LatexCodeEditor")),
        KeyBinding::new("down", CeDown, Some("LatexCodeEditor")),
        KeyBinding::new("shift-left", CeSelectLeft, Some("LatexCodeEditor")),
        KeyBinding::new("shift-right", CeSelectRight, Some("LatexCodeEditor")),
        KeyBinding::new("shift-up", CeSelectUp, Some("LatexCodeEditor")),
        KeyBinding::new("shift-down", CeSelectDown, Some("LatexCodeEditor")),
        KeyBinding::new("ctrl-a", CeSelectAll, Some("LatexCodeEditor")),
        KeyBinding::new("cmd-a", CeSelectAll, Some("LatexCodeEditor")),
        KeyBinding::new("home", CeHome, Some("LatexCodeEditor")),
        KeyBinding::new("end", CeEnd, Some("LatexCodeEditor")),
        KeyBinding::new("enter", CeEnter, Some("LatexCodeEditor")),
        KeyBinding::new("tab", CeTab, Some("LatexCodeEditor")),
        KeyBinding::new("ctrl-v", CePaste, Some("LatexCodeEditor")),
        KeyBinding::new("cmd-v", CePaste, Some("LatexCodeEditor")),
        KeyBinding::new("ctrl-c", CeCopy, Some("LatexCodeEditor")),
        KeyBinding::new("cmd-c", CeCopy, Some("LatexCodeEditor")),
        KeyBinding::new("ctrl-x", CeCut, Some("LatexCodeEditor")),
        KeyBinding::new("cmd-x", CeCut, Some("LatexCodeEditor")),
        KeyBinding::new("ctrl-z", CeUndo, Some("LatexCodeEditor")),
        KeyBinding::new("cmd-z", CeUndo, Some("LatexCodeEditor")),
        KeyBinding::new("ctrl-y", CeRedo, Some("LatexCodeEditor")),
        KeyBinding::new("ctrl-shift-z", CeRedo, Some("LatexCodeEditor")),
        KeyBinding::new("cmd-shift-z", CeRedo, Some("LatexCodeEditor")),
        KeyBinding::new("pageup", CePageUp, Some("LatexCodeEditor")),
        KeyBinding::new("pagedown", CePageDown, Some("LatexCodeEditor")),
        KeyBinding::new("alt-z", CeToggleWordWrap, Some("LatexCodeEditor")),
    ]);
}

#[derive(Debug, Clone)]
pub enum CodeEditorEvent {
    Changed,
    CursorMoved,
}

use crate::ui::anim::{SCROLL_SETTLE_EPSILON, lenis_damp_step};

#[derive(Clone, Debug, PartialEq, Eq)]
struct LineRange {
    start: usize,
    end: usize, // excludes trailing '\n'
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct VisualRow {
    line_idx: usize,
    seg_idx: usize,
    start: usize, // byte offset in self.content
    end: usize,   // byte offset in self.content
    is_first_of_line: bool,
    is_last_of_line: bool,
}

pub struct LatexCodeEditor {
    focus_handle: FocusHandle,
    content: String,
    all_ascii: bool,
    line_ranges: Vec<LineRange>,
    line_versions: Vec<u64>,
    next_line_version: u64,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    undo_stack: VecDeque<(String, Range<usize>)>,
    redo_stack: Vec<(String, Range<usize>)>,
    scroll_y: f32,
    target_scroll_y: f32,
    scroll_velocity: f32,
    last_scroll_frame: Option<Instant>,
    scroll_frame_scheduled: bool,
    line_height: f32,
    font_size: f32,
    gutter_width: f32,
    mono_font: gpui::Font,
    ui_font: gpui::Font,
    last_bounds: Option<Bounds<Pixels>>,
    last_shaped_lines: Vec<(usize, ShapedLine)>, // (visual_row_index, shaped)
    shaped_code_cache: HashMap<(usize, usize), (u64, ShapedLine)>,
    shaped_num_cache: HashMap<(usize, bool), ShapedLine>,
    cached_hint_line: Option<ShapedLine>,
    is_selecting: bool,
    bottom_padding_px: f32,
    word_wrap: bool,
    visual_rows: Vec<VisualRow>,
    visual_rows_dirty: bool,
    cached_wrap_cols: usize,
    measured_char_width: Option<f32>,
}

impl EventEmitter<CodeEditorEvent> for LatexCodeEditor {}

impl LatexCodeEditor {
    pub fn new(cx: &mut Context<Self>, initial: &str) -> Self {
        let normalized = initial.replace("\r\n", "\n");
        let all_ascii = normalized.is_ascii();
        let line_ranges = compute_line_ranges(&normalized);
        let line_versions = vec![1; line_ranges.len()];
        Self {
            focus_handle: cx.focus_handle(),
            content: normalized,
            all_ascii,
            line_ranges,
            line_versions,
            next_line_version: 1,
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            undo_stack: VecDeque::new(),
            redo_stack: Vec::new(),
            scroll_y: 0.0,
            target_scroll_y: 0.0,
            scroll_velocity: 0.0,
            last_scroll_frame: None,
            scroll_frame_scheduled: false,
            line_height: 22.0,
            font_size: 13.5,
            gutter_width: 48.0,
            mono_font: font(FONT_MONO),
            ui_font: font(ui_font_family()),
            last_bounds: None,
            last_shaped_lines: Vec::new(),
            shaped_code_cache: HashMap::new(),
            shaped_num_cache: HashMap::new(),
            cached_hint_line: None,
            is_selecting: false,
            bottom_padding_px: 190.0,
            word_wrap: false,
            visual_rows: Vec::new(),
            visual_rows_dirty: true,
            cached_wrap_cols: 0,
            measured_char_width: None,
        }
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    #[allow(dead_code)]
    pub fn word_wrap_enabled(&self) -> bool {
        self.word_wrap
    }

    pub fn with_word_wrap(mut self, enabled: bool) -> Self {
        self.word_wrap = enabled;
        self.visual_rows_dirty = true;
        self
    }

    pub fn set_word_wrap(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.word_wrap != enabled {
            self.word_wrap = enabled;
            self.visual_rows_dirty = true;
            self.shaped_code_cache.clear();
            cx.notify();
        }
    }

    pub fn replace_byte_range(
        &mut self,
        range: Range<usize>,
        replacement: &str,
        push_undo: bool,
        cx: &mut Context<Self>,
    ) {
        self.apply_edit_internal(range, replacement, push_undo, true, false, cx);
    }

    fn reset_line_caches(&mut self) {
        self.next_line_version = self.next_line_version.wrapping_add(1);
        self.line_versions
            .resize(self.line_ranges.len(), self.next_line_version);
        self.line_versions.fill(self.next_line_version);
        self.shaped_code_cache.clear();
    }

    pub fn set_text(&mut self, new_text: &str, cx: &mut Context<Self>) {
        let normalized = new_text.replace("\r\n", "\n");
        self.all_ascii = normalized.is_ascii();
        self.content = normalized;
        self.line_ranges = compute_line_ranges(&self.content);
        self.reset_line_caches();
        self.visual_rows_dirty = true;
        self.selected_range = 0..0;
        self.selection_reversed = false;
        self.marked_range = None;
        self.scroll_y = 0.0;
        self.target_scroll_y = 0.0;
        self.scroll_velocity = 0.0;
        self.last_scroll_frame = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
        cx.notify();
    }

    pub fn current_line_1based(&self) -> usize {
        self.line_col_for_offset(self.cursor_offset()).0 + 1
    }

    pub fn jump_to_line(&mut self, line_1based: usize, cx: &mut Context<Self>) {
        let idx = line_1based
            .saturating_sub(1)
            .min(self.line_ranges.len().saturating_sub(1));
        if let Some(lr) = self.line_ranges.get(idx) {
            let target_offset = lr.start;
            self.selected_range = target_offset..target_offset;
            self.selection_reversed = false;
            self.ensure_visual_rows_if_known();
            let vis_idx = self.visual_row_for_offset(target_offset);
            let target_y = (vis_idx as f32 * self.line_height - 100.0).max(0.0);
            self.target_scroll_y = target_y.min(self.max_scroll_y());
            cx.emit(CodeEditorEvent::CursorMoved);
            cx.notify();
        }
    }

    fn ensure_visual_rows_if_known(&mut self) {
        if !self.word_wrap || !self.visual_rows_dirty {
            return;
        }
        if let Some(bounds) = self.last_bounds {
            let char_w = self.measured_char_width.unwrap_or(self.font_size * 0.6);
            let avail_w = (f32::from(bounds.size.width) - self.gutter_width - 28.0).max(80.0);
            let wrap_cols = (avail_w / char_w).floor().max(12.0) as usize;
            if self.cached_wrap_cols != wrap_cols {
                self.shaped_code_cache.clear();
            }
            self.visual_rows = compute_visual_rows(&self.content, &self.line_ranges, wrap_cols);
            self.cached_wrap_cols = wrap_cols;
            self.visual_rows_dirty = false;
        }
    }

    fn total_visual_rows(&self) -> usize {
        if self.word_wrap && !self.visual_rows.is_empty() {
            self.visual_rows.len().max(1)
        } else {
            self.line_ranges.len().max(1)
        }
    }

    fn visual_row_for_offset(&self, offset: usize) -> usize {
        if !self.word_wrap || self.visual_rows.is_empty() {
            return self.line_col_for_offset(offset).0;
        }
        find_visual_row_for_offset(
            &self.visual_rows,
            &self.line_ranges,
            self.content.len(),
            offset,
        )
    }

    fn offset_in_visual_row(&self, vis_idx: usize, col_chars: usize) -> usize {
        let row = &self.visual_rows[vis_idx];
        let seg = &self.content[row.start..row.end];
        let rel_byte = seg
            .char_indices()
            .nth(col_chars)
            .map(|(b, _)| b)
            .unwrap_or(seg.len());
        row.start + rel_byte
    }

    fn max_scroll_y(&self) -> f32 {
        let viewport_h = self
            .last_bounds
            .map(|b| f32::from(b.size.height))
            .unwrap_or(500.0);
        let total_h = self.total_visual_rows() as f32 * self.line_height + self.bottom_padding_px;
        (total_h - viewport_h).max(0.0)
    }

    fn clamp_scroll(&mut self) {
        let max_y = self.max_scroll_y();
        self.scroll_y = self.scroll_y.clamp(0.0, max_y);
        self.target_scroll_y = self.target_scroll_y.clamp(0.0, max_y);
    }

    fn stop_smooth_scroll(&mut self) {
        self.target_scroll_y = self.scroll_y;
        self.scroll_velocity = 0.0;
        self.last_scroll_frame = None;
    }

    fn schedule_smooth_scroll_frame(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.scroll_frame_scheduled {
            return;
        }
        self.scroll_frame_scheduled = true;
        let weak = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            let _ = weak.update(cx, |this, cx| {
                this.scroll_frame_scheduled = false;
                this.tick_smooth_scroll(window, cx);
            });
        });
    }

    fn tick_smooth_scroll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let max_y = self.max_scroll_y();
        self.target_scroll_y = self.target_scroll_y.clamp(0.0, max_y);
        let now = Instant::now();
        let dt = self
            .last_scroll_frame
            .map(|prev| now.duration_since(prev).as_secs_f32())
            .unwrap_or(1.0 / 60.0);
        self.last_scroll_frame = Some(now);

        let (next_y, velocity, settled) = lenis_damp_step(self.scroll_y, self.target_scroll_y, dt);
        self.scroll_y = next_y.clamp(0.0, max_y);
        self.scroll_velocity = velocity;
        cx.notify();

        if settled {
            self.last_scroll_frame = None;
            self.scroll_velocity = 0.0;
        } else {
            self.schedule_smooth_scroll_frame(window, cx);
        }
    }

    fn ensure_cursor_visible(&mut self) {
        self.ensure_visual_rows_if_known();
        let vis_idx = self.visual_row_for_offset(self.cursor_offset());
        let line_top = vis_idx as f32 * self.line_height;
        let line_bottom = line_top + self.line_height;
        let viewport_h = self
            .last_bounds
            .map(|b| f32::from(b.size.height))
            .unwrap_or(500.0);
        let usable_h = (viewport_h - 140.0).max(self.line_height * 3.0);
        if line_top < self.target_scroll_y {
            self.target_scroll_y = line_top;
        } else if line_bottom > self.target_scroll_y + usable_h {
            self.target_scroll_y = line_bottom - usable_h;
        }
        self.clamp_scroll();
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn line_col_for_offset(&self, offset: usize) -> (usize, usize) {
        find_line_col(&self.line_ranges, self.content.len(), offset)
    }

    fn offset_for_line_col(&self, line_idx: usize, col_bytes: usize) -> usize {
        let idx = line_idx.min(self.line_ranges.len().saturating_sub(1));
        let lr = &self.line_ranges[idx];
        let line_str = &self.content[lr.start..lr.end];
        let mut clamped = col_bytes.min(line_str.len());
        while clamped > 0 && !line_str.is_char_boundary(clamped) {
            clamped -= 1;
        }
        lr.start + clamped
    }

    fn push_undo(&mut self) {
        self.undo_stack
            .push_back((self.content.clone(), self.selected_range.clone()));
        if self.undo_stack.len() > 200 {
            self.undo_stack.pop_front();
        }
        self.redo_stack.clear();
    }

    fn apply_edit(&mut self, range: Range<usize>, insert: &str, cx: &mut Context<Self>) {
        self.apply_edit_internal(range, insert, true, false, true, cx);
    }

    fn apply_edit_internal(
        &mut self,
        range: Range<usize>,
        insert: &str,
        push_undo: bool,
        select_replacement: bool,
        scroll_to_cursor: bool,
        cx: &mut Context<Self>,
    ) {
        if push_undo {
            self.push_undo();
        }
        let clean: Cow<'_, str> = if insert.contains('\r') {
            Cow::Owned(insert.replace("\r\n", "\n").replace('\r', "\n"))
        } else {
            Cow::Borrowed(insert)
        };
        let clamped = clamp_char_range(&self.content, range);
        let start = clamped.start;
        let end = clamped.end;
        let had_newline_removed = self.content[start..end].contains('\n');
        let has_newline_inserted = clean.contains('\n');
        let removed_non_ascii = !self.content[start..end].is_ascii();

        self.content.replace_range(start..end, &clean);
        if self.all_ascii && !clean.is_ascii() {
            self.all_ascii = false;
        } else if !self.all_ascii && removed_non_ascii {
            self.all_ascii = self.content.is_ascii();
        }

        if !had_newline_removed && !has_newline_inserted {
            let (line_idx, _) = self.line_col_for_offset(start);
            let delta = clean.len() as isize - (end - start) as isize;
            let new_end = (self.line_ranges[line_idx].end as isize + delta) as usize;
            apply_single_line_range_update(&mut self.line_ranges, line_idx, new_end, delta);
            self.next_line_version = self.next_line_version.wrapping_add(1);
            if let Some(v) = self.line_versions.get_mut(line_idx) {
                *v = self.next_line_version;
            }
            self.shaped_code_cache.retain(|(l, _), _| *l != line_idx);
        } else {
            self.line_ranges = compute_line_ranges(&self.content);
            self.reset_line_caches();
        }

        self.visual_rows_dirty = true;
        let new_end = start + clean.len();
        self.selected_range = if select_replacement {
            start..new_end
        } else {
            new_end..new_end
        };
        self.selection_reversed = false;
        self.marked_range = None;
        if scroll_to_cursor {
            self.ensure_cursor_visible();
        }
        cx.emit(CodeEditorEvent::Changed);
        cx.emit(CodeEditorEvent::CursorMoved);
        cx.notify();
    }

    fn move_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        let clamped = offset.min(self.content.len());
        self.selected_range = clamped..clamped;
        self.selection_reversed = false;
        self.ensure_cursor_visible();
        cx.emit(CodeEditorEvent::CursorMoved);
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        let clamped = offset.min(self.content.len());
        if self.selection_reversed {
            self.selected_range.start = clamped;
        } else {
            self.selected_range.end = clamped;
        }
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        self.ensure_cursor_visible();
        cx.notify();
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        prev_grapheme_boundary(&self.content, offset)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        next_grapheme_boundary(&self.content, offset)
    }

    fn left(&mut self, _: &CeLeft, _: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.previous_boundary(self.cursor_offset()), cx);
        } else {
            self.move_to(self.selected_range.start, cx);
        }
    }

    fn right(&mut self, _: &CeRight, _: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.next_boundary(self.cursor_offset()), cx);
        } else {
            self.move_to(self.selected_range.end, cx);
        }
    }

    fn up(&mut self, _: &CeUp, _: &mut Window, cx: &mut Context<Self>) {
        self.ensure_visual_rows_if_known();
        let cursor = self.cursor_offset();
        if self.word_wrap && !self.visual_rows.is_empty() {
            let vis_idx = self.visual_row_for_offset(cursor);
            if vis_idx > 0 {
                let row = &self.visual_rows[vis_idx];
                let col_chars = self.content[row.start..cursor.clamp(row.start, row.end)]
                    .chars()
                    .count();
                self.move_to(self.offset_in_visual_row(vis_idx - 1, col_chars), cx);
            } else {
                self.move_to(0, cx);
            }
            return;
        }
        let (line, col) = self.line_col_for_offset(cursor);
        if line > 0 {
            self.move_to(self.offset_for_line_col(line - 1, col), cx);
        } else {
            self.move_to(0, cx);
        }
    }

    fn down(&mut self, _: &CeDown, _: &mut Window, cx: &mut Context<Self>) {
        self.ensure_visual_rows_if_known();
        let cursor = self.cursor_offset();
        if self.word_wrap && !self.visual_rows.is_empty() {
            let vis_idx = self.visual_row_for_offset(cursor);
            if vis_idx + 1 < self.visual_rows.len() {
                let row = &self.visual_rows[vis_idx];
                let col_chars = self.content[row.start..cursor.clamp(row.start, row.end)]
                    .chars()
                    .count();
                self.move_to(self.offset_in_visual_row(vis_idx + 1, col_chars), cx);
            } else {
                self.move_to(self.content.len(), cx);
            }
            return;
        }
        let (line, col) = self.line_col_for_offset(cursor);
        if line + 1 < self.line_ranges.len() {
            self.move_to(self.offset_for_line_col(line + 1, col), cx);
        } else {
            self.move_to(self.content.len(), cx);
        }
    }

    fn select_left(&mut self, _: &CeSelectLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.previous_boundary(self.cursor_offset()), cx);
    }

    fn select_right(&mut self, _: &CeSelectRight, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_boundary(self.cursor_offset()), cx);
    }

    fn select_up(&mut self, _: &CeSelectUp, _: &mut Window, cx: &mut Context<Self>) {
        self.ensure_visual_rows_if_known();
        let cursor = self.cursor_offset();
        if self.word_wrap && !self.visual_rows.is_empty() {
            let vis_idx = self.visual_row_for_offset(cursor);
            let target = if vis_idx > 0 {
                let row = &self.visual_rows[vis_idx];
                let col_chars = self.content[row.start..cursor.clamp(row.start, row.end)]
                    .chars()
                    .count();
                self.offset_in_visual_row(vis_idx - 1, col_chars)
            } else {
                0
            };
            self.select_to(target, cx);
            return;
        }
        let (line, col) = self.line_col_for_offset(cursor);
        let target = if line > 0 {
            self.offset_for_line_col(line - 1, col)
        } else {
            0
        };
        self.select_to(target, cx);
    }

    fn select_down(&mut self, _: &CeSelectDown, _: &mut Window, cx: &mut Context<Self>) {
        self.ensure_visual_rows_if_known();
        let cursor = self.cursor_offset();
        if self.word_wrap && !self.visual_rows.is_empty() {
            let vis_idx = self.visual_row_for_offset(cursor);
            let target = if vis_idx + 1 < self.visual_rows.len() {
                let row = &self.visual_rows[vis_idx];
                let col_chars = self.content[row.start..cursor.clamp(row.start, row.end)]
                    .chars()
                    .count();
                self.offset_in_visual_row(vis_idx + 1, col_chars)
            } else {
                self.content.len()
            };
            self.select_to(target, cx);
            return;
        }
        let (line, col) = self.line_col_for_offset(cursor);
        let target = if line + 1 < self.line_ranges.len() {
            self.offset_for_line_col(line + 1, col)
        } else {
            self.content.len()
        };
        self.select_to(target, cx);
    }

    fn select_all(&mut self, _: &CeSelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.selected_range = 0..self.content.len();
        self.selection_reversed = false;
        cx.notify();
    }

    fn home(&mut self, _: &CeHome, _: &mut Window, cx: &mut Context<Self>) {
        self.ensure_visual_rows_if_known();
        let cursor = self.cursor_offset();
        if self.word_wrap && !self.visual_rows.is_empty() {
            let vis_idx = self.visual_row_for_offset(cursor);
            let row = &self.visual_rows[vis_idx];
            let lr = &self.line_ranges[row.line_idx];
            let target = if cursor == row.start {
                lr.start
            } else {
                row.start
            };
            self.move_to(target, cx);
            return;
        }
        let (line, _) = self.line_col_for_offset(cursor);
        self.move_to(self.line_ranges[line].start, cx);
    }

    fn end(&mut self, _: &CeEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.ensure_visual_rows_if_known();
        let cursor = self.cursor_offset();
        if self.word_wrap && !self.visual_rows.is_empty() {
            let vis_idx = self.visual_row_for_offset(cursor);
            let row = &self.visual_rows[vis_idx];
            let lr = &self.line_ranges[row.line_idx];
            let target = if cursor == row.end { lr.end } else { row.end };
            self.move_to(target, cx);
            return;
        }
        let (line, _) = self.line_col_for_offset(cursor);
        self.move_to(self.line_ranges[line].end, cx);
    }

    fn page_up(&mut self, _: &CePageUp, _: &mut Window, cx: &mut Context<Self>) {
        self.ensure_visual_rows_if_known();
        let cursor = self.cursor_offset();
        if self.word_wrap && !self.visual_rows.is_empty() {
            let vis_idx = self.visual_row_for_offset(cursor);
            let row = &self.visual_rows[vis_idx];
            let col_chars = self.content[row.start..cursor.clamp(row.start, row.end)]
                .chars()
                .count();
            let target_vis = vis_idx.saturating_sub(20);
            self.move_to(self.offset_in_visual_row(target_vis, col_chars), cx);
            return;
        }
        let (line, col) = self.line_col_for_offset(cursor);
        let target_line = line.saturating_sub(20);
        self.move_to(self.offset_for_line_col(target_line, col), cx);
    }

    fn page_down(&mut self, _: &CePageDown, _: &mut Window, cx: &mut Context<Self>) {
        self.ensure_visual_rows_if_known();
        let cursor = self.cursor_offset();
        if self.word_wrap && !self.visual_rows.is_empty() {
            let vis_idx = self.visual_row_for_offset(cursor);
            let row = &self.visual_rows[vis_idx];
            let col_chars = self.content[row.start..cursor.clamp(row.start, row.end)]
                .chars()
                .count();
            let target_vis = (vis_idx + 20).min(self.visual_rows.len().saturating_sub(1));
            self.move_to(self.offset_in_visual_row(target_vis, col_chars), cx);
            return;
        }
        let (line, col) = self.line_col_for_offset(cursor);
        let target_line = (line + 20).min(self.line_ranges.len().saturating_sub(1));
        self.move_to(self.offset_for_line_col(target_line, col), cx);
    }

    fn enter(&mut self, _: &CeEnter, _: &mut Window, cx: &mut Context<Self>) {
        let (line_idx, _) = self.line_col_for_offset(self.selected_range.start);
        let lr = &self.line_ranges[line_idx];
        let indent: String = self.content[lr.start..lr.end]
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        let insert = format!("\n{indent}");
        self.apply_edit(self.selected_range.clone(), &insert, cx);
    }

    fn tab(&mut self, _: &CeTab, _: &mut Window, cx: &mut Context<Self>) {
        self.apply_edit(self.selected_range.clone(), "  ", cx);
    }

    fn backspace(&mut self, _: &CeBackspace, _: &mut Window, cx: &mut Context<Self>) {
        let range = if self.selected_range.is_empty() {
            let prev = self.previous_boundary(self.cursor_offset());
            prev..self.cursor_offset()
        } else {
            self.selected_range.clone()
        };
        if !range.is_empty() {
            self.apply_edit(range, "", cx);
        }
    }

    fn backspace_word(&mut self, _: &CeBackspaceWord, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            self.apply_edit(self.selected_range.clone(), "", cx);
            return;
        }
        let cursor = self.cursor_offset();
        let prev = prev_word_boundary(&self.content, cursor);
        if prev < cursor {
            self.apply_edit(prev..cursor, "", cx);
        }
    }

    fn toggle_word_wrap(&mut self, _: &CeToggleWordWrap, _: &mut Window, cx: &mut Context<Self>) {
        self.word_wrap = !self.word_wrap;
        self.visual_rows_dirty = true;
        self.shaped_code_cache.clear();
        self.ensure_cursor_visible();
        self.clamp_scroll();
        cx.notify();
    }

    fn delete(&mut self, _: &CeDelete, _: &mut Window, cx: &mut Context<Self>) {
        let range = if self.selected_range.is_empty() {
            let next = self.next_boundary(self.cursor_offset());
            self.cursor_offset()..next
        } else {
            self.selected_range.clone()
        };
        if !range.is_empty() {
            self.apply_edit(range, "", cx);
        }
    }

    fn paste(&mut self, _: &CePaste, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.apply_edit(self.selected_range.clone(), &text, cx);
        }
    }

    fn copy(&mut self, _: &CeCopy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
        }
    }

    fn cut(&mut self, _: &CeCut, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
            self.apply_edit(self.selected_range.clone(), "", cx);
        }
    }

    fn undo(&mut self, _: &CeUndo, _: &mut Window, cx: &mut Context<Self>) {
        if let Some((prev_text, prev_sel)) = self.undo_stack.pop_back() {
            self.redo_stack
                .push((self.content.clone(), self.selected_range.clone()));
            self.all_ascii = prev_text.is_ascii();
            self.content = prev_text;
            self.line_ranges = compute_line_ranges(&self.content);
            self.reset_line_caches();
            self.visual_rows_dirty = true;
            self.selected_range = prev_sel;
            self.selection_reversed = false;
            self.ensure_cursor_visible();
            cx.emit(CodeEditorEvent::Changed);
            cx.notify();
        }
    }

    fn redo(&mut self, _: &CeRedo, _: &mut Window, cx: &mut Context<Self>) {
        if let Some((next_text, next_sel)) = self.redo_stack.pop() {
            self.undo_stack
                .push_back((self.content.clone(), self.selected_range.clone()));
            self.all_ascii = next_text.is_ascii();
            self.content = next_text;
            self.line_ranges = compute_line_ranges(&self.content);
            self.reset_line_caches();
            self.visual_rows_dirty = true;
            self.selected_range = next_sel;
            self.selection_reversed = false;
            self.ensure_cursor_visible();
            cx.emit(CodeEditorEvent::Changed);
            cx.notify();
        }
    }

    fn offset_for_mouse_position(&self, pos: Point<Pixels>) -> usize {
        let Some(bounds) = self.last_bounds else {
            return 0;
        };
        let rel_y = f32::from(pos.y - bounds.top()) + self.scroll_y;
        let text_left = bounds.left() + px(self.gutter_width + 12.0);
        let rel_x = (pos.x - text_left).max(px(0.0));

        if self.word_wrap && !self.visual_rows.is_empty() {
            let vis_idx = ((rel_y / self.line_height).floor() as isize)
                .clamp(0, self.visual_rows.len().saturating_sub(1) as isize)
                as usize;
            let row = &self.visual_rows[vis_idx];
            if let Some((_, shaped)) = self
                .last_shaped_lines
                .iter()
                .find(|(idx, _)| *idx == vis_idx)
            {
                let col = shaped.closest_index_for_x(rel_x).min(row.end - row.start);
                return row.start + col;
            }
            return row.start;
        }

        let line_idx = ((rel_y / self.line_height).floor() as isize)
            .clamp(0, self.line_ranges.len().saturating_sub(1) as isize)
            as usize;
        let lr = &self.line_ranges[line_idx];
        if let Some((_, shaped)) = self
            .last_shaped_lines
            .iter()
            .find(|(idx, _)| *idx == line_idx)
        {
            let col = shaped.closest_index_for_x(rel_x).min(lr.end - lr.start);
            return lr.start + col;
        }
        lr.start
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle);
        self.stop_smooth_scroll();
        self.is_selecting = true;
        let offset = self.offset_for_mouse_position(event.position);
        if event.modifiers.shift {
            self.select_to(offset, cx);
        } else {
            self.move_to(offset, cx);
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _window: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.is_selecting {
            let offset = self.offset_for_mouse_position(event.position);
            if offset != self.cursor_offset() {
                self.select_to(offset, cx);
            }
        }
    }

    fn on_scroll_wheel(
        &mut self,
        event: &ScrollWheelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let delta_px = match event.delta {
            gpui::ScrollDelta::Lines(p) => -p.y * self.line_height * 2.5,
            gpui::ScrollDelta::Pixels(p) => -f32::from(p.y),
        };
        self.target_scroll_y = (self.target_scroll_y + delta_px).clamp(0.0, self.max_scroll_y());
        if (self.target_scroll_y - self.scroll_y).abs() > SCROLL_SETTLE_EPSILON {
            if self.last_scroll_frame.is_none() {
                self.last_scroll_frame = Some(Instant::now());
            }
            self.schedule_smooth_scroll_frame(window, cx);
            cx.notify();
        }
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        if self.all_ascii {
            return offset.min(self.content.len());
        }
        let mut utf8_offset = 0;
        let mut utf16_count = 0;
        for ch in self.content.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += ch.len_utf16();
            utf8_offset += ch.len_utf8();
        }
        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        if self.all_ascii {
            return offset.min(self.content.len());
        }
        let mut utf16_offset = 0;
        let mut utf8_count = 0;
        for ch in self.content.chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += ch.len_utf8();
            utf16_offset += ch.len_utf16();
        }
        utf16_offset
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range_utf16: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range_utf16.start)..self.offset_from_utf16(range_utf16.end)
    }
}

impl EntityInputHandler for LatexCodeEditor {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|r| self.range_to_utf16(r))
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.marked_range = None;
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        self.apply_edit(range, new_text, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        self.apply_edit(range.clone(), new_text, cx);
        if !new_text.is_empty() {
            self.marked_range = Some(range.start..range.start + new_text.len());
        }
        if let Some(sel_u16) = new_selected_range_utf16 {
            let new_r = self.range_from_utf16(&sel_u16);
            self.selected_range = (new_r.start + range.start)..(new_r.end + range.start);
        }
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(Bounds::new(bounds.origin, size(px(80.0), px(self.line_height))))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let off = self.offset_for_mouse_position(point);
        Some(self.offset_to_utf16(off))
    }
}

struct CodeEditorElement {
    editor: Entity<LatexCodeEditor>,
}

struct PaintedLine {
    vis_idx: usize,
    line_num_shaped: Option<ShapedLine>,
    y: Pixels,
    code_shaped: Option<ShapedLine>,
    hint_shaped: Option<ShapedLine>,
}

struct CodePrepaintState {
    lines: Vec<PaintedLine>,
    quads: Vec<PaintQuad>,
    cursor: Option<PaintQuad>,
    scrollbar: Option<PaintQuad>,
    new_num_shapes: Vec<((usize, bool), ShapedLine)>,
    new_code_shapes: Vec<((usize, usize), u64, ShapedLine)>,
    new_hint_line: Option<ShapedLine>,
    new_char_width: Option<f32>,
    new_visual_rows: Option<(Vec<VisualRow>, usize)>,
}

impl IntoElement for CodeEditorElement {
    type Element = Self;
    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for CodeEditorElement {
    type RequestLayoutState = ();
    type PrepaintState = CodePrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let ed = self.editor.read(cx);
        let lh = ed.line_height;
        let font_sz = px(ed.font_size);
        let gutter_w = ed.gutter_width;

        let mut new_char_width = None;
        let char_w = if let Some(cw) = ed.measured_char_width {
            cw
        } else {
            let sample: SharedString = "MMMMMMMMMM".into();
            let runs = [TextRun {
                len: sample.len(),
                font: ed.mono_font.clone(),
                color: color(TEXT_PRIMARY),
                background_color: None,
                underline: None,
                strikethrough: None,
            }];
            let shaped = window
                .text_system()
                .shape_line(sample, font_sz, &runs, None);
            let measured = f32::from(shaped.width) / 10.0;
            let cw = if measured > 1.0 {
                measured
            } else {
                ed.font_size * 0.6
            };
            new_char_width = Some(cw);
            cw
        };

        let mut fresh_visual_rows: Option<Vec<VisualRow>> = None;
        let mut new_visual_rows: Option<(Vec<VisualRow>, usize)> = None;
        let mut wrap_cache_valid = true;

        if ed.word_wrap {
            let avail_w = (f32::from(bounds.size.width) - gutter_w - 28.0).max(80.0);
            let wrap_cols = (avail_w / char_w).floor().max(12.0) as usize;
            if ed.cached_wrap_cols != wrap_cols {
                wrap_cache_valid = false;
            }
            if ed.visual_rows_dirty || ed.cached_wrap_cols != wrap_cols {
                let rows = compute_visual_rows(&ed.content, &ed.line_ranges, wrap_cols);
                new_visual_rows = Some((rows.clone(), wrap_cols));
                fresh_visual_rows = Some(rows);
            }
        }

        let active_visual_rows: &[VisualRow] = if ed.word_wrap {
            fresh_visual_rows
                .as_deref()
                .unwrap_or(ed.visual_rows.as_slice())
        } else {
            &[]
        };

        let total_rows = if ed.word_wrap {
            active_visual_rows.len().max(1)
        } else {
            ed.line_ranges.len().max(1)
        };

        let viewport_h = f32::from(bounds.size.height).max(1.0);
        let first_row = (ed.scroll_y / lh).floor().max(0.0) as usize;
        let visible_count = ((viewport_h / lh).ceil() as usize) + 2;
        let last_row = if ed.word_wrap {
            (first_row + visible_count).min(active_visual_rows.len())
        } else {
            (first_row + visible_count).min(ed.line_ranges.len())
        };
        let first_row = first_row.min(last_row);

        let cursor_offset = ed.cursor_offset();
        let (active_line_idx, _) = ed.line_col_for_offset(cursor_offset);
        let cursor_vis_row = if ed.word_wrap && !active_visual_rows.is_empty() {
            find_visual_row_for_offset(
                active_visual_rows,
                &ed.line_ranges,
                ed.content.len(),
                cursor_offset,
            )
        } else {
            active_line_idx
        };
        let is_focused = ed.focus_handle.is_focused(window);
        let sel = ed.selected_range.clone();

        let mut quads = Vec::new();
        let mut painted_lines = Vec::with_capacity(last_row.saturating_sub(first_row));
        let mut cursor_quad = None;
        let mut new_num_shapes = Vec::new();
        let mut new_code_shapes = Vec::new();
        let mut new_hint_line = None;
        let mut last_highlighted: Option<(usize, Vec<TextRun>)> = None;

        for vis_idx in first_row..last_row {
            let row = if ed.word_wrap {
                active_visual_rows[vis_idx].clone()
            } else {
                let lr = &ed.line_ranges[vis_idx];
                VisualRow {
                    line_idx: vis_idx,
                    seg_idx: 0,
                    start: lr.start,
                    end: lr.end,
                    is_first_of_line: true,
                    is_last_of_line: true,
                }
            };
            let line_idx = row.line_idx;
            let lr = &ed.line_ranges[line_idx];
            let full_line_str = &ed.content[lr.start..lr.end];
            let seg_str = &ed.content[row.start..row.end];
            let y = bounds.top() + px(vis_idx as f32 * lh - ed.scroll_y);
            let is_active_line = line_idx == active_line_idx;

            if is_active_line {
                quads.push(fill(
                    Bounds::new(
                        point(bounds.left() + px(gutter_w + 6.0), y),
                        size(bounds.size.width - px(gutter_w + 14.0), px(lh)),
                    ),
                    color_alpha(0xffffff0a),
                ));
            }

            let line_num_shaped = if row.is_first_of_line {
                if let Some(cached) = ed.shaped_num_cache.get(&(line_idx, is_active_line)) {
                    Some(cached.clone())
                } else {
                    let num_text: SharedString = format!("{}", line_idx + 1).into();
                    let num_color = if is_active_line {
                        color(TEXT_SECONDARY)
                    } else {
                        color(N450)
                    };
                    let num_runs = [TextRun {
                        len: num_text.len(),
                        font: ed.mono_font.clone(),
                        color: num_color,
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    }];
                    let shaped = window
                        .text_system()
                        .shape_line(num_text, px(12.5), &num_runs, None);
                    new_num_shapes.push(((line_idx, is_active_line), shaped.clone()));
                    Some(shaped)
                }
            } else {
                None
            };

            let line_ver = ed.line_versions.get(line_idx).copied().unwrap_or(0);
            let code_shaped = if !seg_str.is_empty() {
                if wrap_cache_valid
                    && let Some((ver, cached)) = ed.shaped_code_cache.get(&(line_idx, row.seg_idx))
                    && *ver == line_ver
                {
                    Some(cached.clone())
                } else {
                    let full_runs = match &last_highlighted {
                        Some((cached_idx, runs)) if *cached_idx == line_idx => runs.as_slice(),
                        _ => {
                            let runs = highlight_latex_line(full_line_str, &ed.mono_font);
                            last_highlighted = Some((line_idx, runs));
                            &last_highlighted.as_ref().unwrap().1
                        }
                    };
                    let seg_runs = if row.start == lr.start && row.end == lr.end {
                        full_runs.to_vec()
                    } else {
                        slice_text_runs(full_runs, row.start - lr.start, row.end - lr.start)
                    };
                    let shared: SharedString = seg_str.to_string().into();
                    let shaped = window
                        .text_system()
                        .shape_line(shared, font_sz, &seg_runs, None);
                    new_code_shapes.push(((line_idx, row.seg_idx), line_ver, shaped.clone()));
                    Some(shaped)
                }
            } else {
                None
            };

            // Selection highlight on this visual row
            if !sel.is_empty() && sel.end > row.start && sel.start <= row.end {
                let seg_len = row.end - row.start;
                let s_start = sel.start.saturating_sub(row.start).min(seg_len);
                let s_end = (sel.end - row.start).min(seg_len);
                let x0 = code_shaped
                    .as_ref()
                    .map(|s| s.x_for_index(s_start))
                    .unwrap_or(px(0.0));
                let x1 = if row.is_last_of_line && sel.end > lr.end {
                    code_shaped
                        .as_ref()
                        .map(|s| s.x_for_index(seg_len) + px(8.0))
                        .unwrap_or(px(10.0))
                } else {
                    code_shaped
                        .as_ref()
                        .map(|s| s.x_for_index(s_end))
                        .unwrap_or(px(0.0))
                };
                if x1 > x0 {
                    quads.push(fill(
                        Bounds::new(
                            point(bounds.left() + px(gutter_w + 12.0) + x0, y),
                            size(x1 - x0, px(lh)),
                        ),
                        color_alpha(0x3f79ba55),
                    ));
                }
            }

            // Inline hint "press ctrl K to ask AI" on empty active line
            let hint_shaped = if is_active_line && full_line_str.is_empty() && row.is_first_of_line {
                if let Some(cached) = &ed.cached_hint_line {
                    Some(cached.clone())
                } else {
                    let hint: SharedString = "press ctrl K to ask AI".into();
                    let runs = [TextRun {
                        len: hint.len(),
                        font: ed.ui_font.clone(),
                        color: color(TEXT_EDITOR_HINT),
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    }];
                    let shaped = window
                        .text_system()
                        .shape_line(hint, px(13.0), &runs, None);
                    new_hint_line = Some(shaped.clone());
                    Some(shaped)
                }
            } else {
                None
            };

            // Cursor quad on the exact visual row
            if is_focused && vis_idx == cursor_vis_row && sel.is_empty() {
                let local_col = cursor_offset.saturating_sub(row.start).min(seg_str.len());
                let cx_pos = code_shaped
                    .as_ref()
                    .map(|s| s.x_for_index(local_col))
                    .unwrap_or(px(0.0));
                cursor_quad = Some(fill(
                    Bounds::new(
                        point(bounds.left() + px(gutter_w + 12.0) + cx_pos, y + px(2.0)),
                        size(px(1.8), px(lh - 4.0)),
                    ),
                    color(TEXT_PRIMARY),
                ));
            }

            painted_lines.push(PaintedLine {
                vis_idx,
                y,
                line_num_shaped,
                code_shaped,
                hint_shaped,
            });
        }

        // Subtle scrollbar thumb on right edge
        let total_h = total_rows as f32 * lh + ed.bottom_padding_px;
        let scrollbar = if total_h > viewport_h {
            let ratio = (viewport_h / total_h).clamp(0.08, 1.0);
            let thumb_h = viewport_h * ratio;
            let max_scroll = (total_h - viewport_h).max(1.0);
            let thumb_y = (ed.scroll_y / max_scroll) * (viewport_h - thumb_h);
            Some(fill(
                Bounds::new(
                    point(bounds.right() - px(6.0), bounds.top() + px(thumb_y)),
                    size(px(4.0), px(thumb_h)),
                ),
                color_alpha(0xffffff28),
            ))
        } else {
            None
        };

        CodePrepaintState {
            lines: painted_lines,
            quads,
            cursor: cursor_quad,
            scrollbar,
            new_num_shapes,
            new_code_shapes,
            new_hint_line,
            new_char_width,
            new_visual_rows,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let ed_read = self.editor.read(cx);
        let focus_handle = ed_read.focus_handle.clone();
        let gutter_w = ed_read.gutter_width;
        let lh = px(ed_read.line_height);

        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.editor.clone()),
            cx,
        );

        for q in prepaint.quads.drain(..) {
            window.paint_quad(q);
        }

        let mut cached_shapes = Vec::with_capacity(prepaint.lines.len());
        for pl in prepaint.lines.drain(..) {
            if let Some(line_num_shaped) = pl.line_num_shaped {
                let num_w = line_num_shaped.width;
                let num_x = (bounds.left() + px(gutter_w) - num_w).max(bounds.left() + px(4.0));
                let _ = line_num_shaped.paint(point(num_x, pl.y + px(2.0)), lh, window, cx);
            }

            let text_origin = point(bounds.left() + px(gutter_w + 12.0), pl.y);
            if let Some(hint) = pl.hint_shaped {
                let _ = hint.paint(text_origin + point(px(2.0), px(1.0)), lh, window, cx);
            }
            if let Some(code) = pl.code_shaped {
                let _ = code.paint(text_origin, lh, window, cx);
                cached_shapes.push((pl.vis_idx, code));
            }
        }

        if let Some(cursor) = prepaint.cursor.take() {
            window.paint_quad(cursor);
        }
        if let Some(sb) = prepaint.scrollbar.take() {
            window.paint_quad(sb);
        }

        self.editor.update(cx, |ed, _| {
            ed.last_bounds = Some(bounds);
            ed.last_shaped_lines = cached_shapes;
            if let Some(cw) = prepaint.new_char_width {
                ed.measured_char_width = Some(cw);
            }
            if let Some((rows, wrap_cols)) = prepaint.new_visual_rows.take() {
                if ed.cached_wrap_cols != wrap_cols {
                    ed.shaped_code_cache.clear();
                }
                ed.visual_rows = rows;
                ed.cached_wrap_cols = wrap_cols;
                ed.visual_rows_dirty = false;
            }
            if ed.shaped_num_cache.len() > 1024 {
                ed.shaped_num_cache.clear();
            }
            for (k, v) in prepaint.new_num_shapes.drain(..) {
                ed.shaped_num_cache.insert(k, v);
            }
            if ed.shaped_code_cache.len() > 512 {
                ed.shaped_code_cache.clear();
            }
            for (key, ver, v) in prepaint.new_code_shapes.drain(..) {
                ed.shaped_code_cache.insert(key, (ver, v));
            }
            if let Some(hint) = prepaint.new_hint_line.take() {
                ed.cached_hint_line = Some(hint);
            }
        });
    }
}

impl Render for LatexCodeEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let max_y = self.max_scroll_y();
        self.scroll_y = self.scroll_y.clamp(0.0, max_y);
        self.target_scroll_y = self.target_scroll_y.clamp(0.0, max_y);
        if !self.scroll_frame_scheduled
            && (self.target_scroll_y - self.scroll_y).abs() > SCROLL_SETTLE_EPSILON
        {
            if self.last_scroll_frame.is_none() {
                self.last_scroll_frame = Some(Instant::now());
            }
            self.schedule_smooth_scroll_frame(window, cx);
        }

        div()
            .relative()
            .key_context("LatexCodeEditor")
            .track_focus(&self.focus_handle)
            .cursor(CursorStyle::IBeam)
            .size_full()
            .bg(color(BG_CODE))
            .overflow_hidden()
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::backspace_word))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_up))
            .on_action(cx.listener(Self::select_down))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::page_up))
            .on_action(cx.listener(Self::page_down))
            .on_action(cx.listener(Self::enter))
            .on_action(cx.listener(Self::tab))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(Self::toggle_word_wrap))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_scroll_wheel(cx.listener(Self::on_scroll_wheel))
            .child(CodeEditorElement {
                editor: cx.entity(),
            })
            .when(self.word_wrap, |el| {
                el.child(
                    div()
                        .absolute()
                        .top(px(8.0))
                        .right(px(14.0))
                        .px(px(8.0))
                        .py(px(2.0))
                        .rounded(radius_pill())
                        .bg(color_alpha(0x28292acc))
                        .border_1()
                        .border_color(color(BORDER_INPUT))
                        .text_size(px(11.0))
                        .text_color(color(TEXT_SECONDARY))
                        .cursor(CursorStyle::PointingHand)
                        .hover(|s| s.bg(color(BG_PANEL)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| {
                                cx.stop_propagation();
                                this.toggle_word_wrap(&CeToggleWordWrap, window, cx);
                            }),
                        )
                        .on_mouse_up(MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .child("Wrap"),
                )
            })
    }
}

impl Focusable for LatexCodeEditor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

fn find_line_col(line_ranges: &[LineRange], content_len: usize, offset: usize) -> (usize, usize) {
    let clamped = offset.min(content_len);
    let idx = line_ranges
        .partition_point(|lr| lr.end < clamped)
        .min(line_ranges.len().saturating_sub(1));
    if let Some(lr) = line_ranges.get(idx) {
        (idx, clamped.saturating_sub(lr.start))
    } else {
        (0, 0)
    }
}

fn apply_single_line_range_update(
    line_ranges: &mut [LineRange],
    line_idx: usize,
    new_line_end: usize,
    delta: isize,
) {
    if let Some(lr) = line_ranges.get_mut(line_idx) {
        lr.end = new_line_end;
    }
    if delta != 0 {
        for lr in line_ranges.iter_mut().skip(line_idx + 1) {
            lr.start = (lr.start as isize + delta) as usize;
            lr.end = (lr.end as isize + delta) as usize;
        }
    }
}

pub fn prev_grapheme_boundary(content: &str, offset: usize) -> usize {
    let mut end = offset.min(content.len());
    if end == 0 {
        return 0;
    }
    while end > 0 && !content.is_char_boundary(end) {
        end -= 1;
    }
    if content.as_bytes()[end - 1] == b'\n' {
        return end - 1;
    }
    let mut win_start = end.saturating_sub(64);
    while win_start < end && !content.is_char_boundary(win_start) {
        win_start += 1;
    }
    content[win_start..end]
        .grapheme_indices(true)
        .next_back()
        .map(|(rel, _)| win_start + rel)
        .unwrap_or(0)
}

pub fn next_grapheme_boundary(content: &str, offset: usize) -> usize {
    let mut start = offset.min(content.len());
    while start < content.len() && !content.is_char_boundary(start) {
        start += 1;
    }
    if start >= content.len() {
        return content.len();
    }
    if content.as_bytes()[start] == b'\n' {
        return start + 1;
    }
    let mut win_end = (start + 64).min(content.len());
    while win_end < content.len() && !content.is_char_boundary(win_end) {
        win_end += 1;
    }
    content[start..win_end]
        .grapheme_indices(true)
        .nth(1)
        .map(|(rel, _)| start + rel)
        .unwrap_or(win_end)
}

fn compute_line_ranges(text: &str) -> Vec<LineRange> {
    let mut ranges = Vec::new();
    let mut start = 0usize;
    for (idx, b) in text.bytes().enumerate() {
        if b == b'\n' {
            ranges.push(LineRange { start, end: idx });
            start = idx + 1;
        }
    }
    ranges.push(LineRange {
        start,
        end: text.len(),
    });
    ranges
}

fn clamp_char_range(content: &str, range: Range<usize>) -> Range<usize> {
    let mut start = range.start.min(content.len());
    let mut end = range.end.min(content.len());
    if start > end {
        std::mem::swap(&mut start, &mut end);
    }
    while start > 0 && !content.is_char_boundary(start) {
        start -= 1;
    }
    while end < content.len() && !content.is_char_boundary(end) {
        end += 1;
    }
    start..end
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WordCharClass {
    Word,
    Punct,
}

fn classify_word_char(c: char) -> Option<WordCharClass> {
    if c == '\n' || c.is_whitespace() {
        None
    } else if c.is_alphanumeric() || c == '_' {
        Some(WordCharClass::Word)
    } else {
        Some(WordCharClass::Punct)
    }
}

pub fn prev_word_boundary(content: &str, offset: usize) -> usize {
    let mut pos = offset.min(content.len());
    while pos > 0 && !content.is_char_boundary(pos) {
        pos -= 1;
    }
    if pos == 0 {
        return 0;
    }
    if content.as_bytes()[pos - 1] == b'\n' {
        return pos - 1;
    }

    while let Some(c) = content[..pos].chars().next_back() {
        if c == ' ' || c == '\t' {
            pos -= c.len_utf8();
        } else {
            break;
        }
    }
    if pos == 0 {
        return 0;
    }
    if content.as_bytes()[pos - 1] == b'\n' {
        return pos;
    }

    let Some(first) = content[..pos].chars().next_back() else {
        return 0;
    };
    let Some(target_class) = classify_word_char(first) else {
        return pos;
    };
    while let Some(c) = content[..pos].chars().next_back() {
        if classify_word_char(c) == Some(target_class) {
            pos -= c.len_utf8();
        } else {
            break;
        }
    }
    pos
}

fn wrap_line_segments(line: &str, max_cols: usize) -> Vec<Range<usize>> {
    if line.is_empty() {
        return vec![0..0];
    }
    let max_cols = max_cols.max(8);
    let mut segments = Vec::new();
    let mut seg_start = 0usize;
    let mut col = 0usize;
    let mut last_break_byte: Option<usize> = None;

    for (cur_byte, ch) in line.char_indices() {
        let ch_col = if ch == '\t' { 2 } else { 1 };
        if col >= max_cols {
            if let Some(bp) = last_break_byte.filter(|&bp| bp > seg_start) {
                segments.push(seg_start..bp);
                seg_start = bp;
                col = line[bp..cur_byte]
                    .chars()
                    .map(|c| if c == '\t' { 2 } else { 1 })
                    .sum::<usize>()
                    + ch_col;
            } else {
                segments.push(seg_start..cur_byte);
                seg_start = cur_byte;
                col = ch_col;
            }
            last_break_byte = if ch == ' ' || ch == '\t' {
                Some(cur_byte + ch.len_utf8())
            } else {
                None
            };
        } else {
            col += ch_col;
            if ch == ' ' || ch == '\t' {
                last_break_byte = Some(cur_byte + ch.len_utf8());
            }
        }
    }

    if seg_start < line.len() {
        segments.push(seg_start..line.len());
    }
    if segments.is_empty() {
        segments.push(0..line.len());
    }
    segments
}

fn compute_visual_rows(content: &str, line_ranges: &[LineRange], max_cols: usize) -> Vec<VisualRow> {
    let mut rows = Vec::with_capacity(line_ranges.len());
    for (line_idx, lr) in line_ranges.iter().enumerate() {
        let line_str = &content[lr.start..lr.end];
        let segs = wrap_line_segments(line_str, max_cols);
        let last_seg = segs.len().saturating_sub(1);
        for (seg_idx, seg) in segs.into_iter().enumerate() {
            rows.push(VisualRow {
                line_idx,
                seg_idx,
                start: lr.start + seg.start,
                end: lr.start + seg.end,
                is_first_of_line: seg_idx == 0,
                is_last_of_line: seg_idx == last_seg,
            });
        }
    }
    rows
}

fn find_visual_row_for_offset(
    visual_rows: &[VisualRow],
    line_ranges: &[LineRange],
    content_len: usize,
    offset: usize,
) -> usize {
    if visual_rows.is_empty() {
        return find_line_col(line_ranges, content_len, offset).0;
    }
    let clamped = offset.min(content_len);
    let (line_idx, _) = find_line_col(line_ranges, content_len, clamped);
    let first = visual_rows
        .partition_point(|r| r.line_idx < line_idx)
        .min(visual_rows.len().saturating_sub(1));
    let mut best = first;
    for (idx, row) in visual_rows.iter().enumerate().skip(first) {
        if row.line_idx != line_idx {
            break;
        }
        if row.start <= clamped {
            best = idx;
        } else {
            break;
        }
    }
    best
}

fn slice_text_runs(runs: &[TextRun], start: usize, end: usize) -> Vec<TextRun> {
    if start >= end {
        return Vec::new();
    }
    let mut sliced = Vec::new();
    let mut run_start = 0usize;
    for run in runs {
        let run_end = run_start + run.len;
        let lo = run_start.max(start);
        let hi = run_end.min(end);
        if lo < hi {
            sliced.push(TextRun {
                len: hi - lo,
                ..run.clone()
            });
        }
        run_start = run_end;
        if run_start >= end {
            break;
        }
    }
    sliced
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_line_col_matches_line_boundaries() {
        let txt = "hello\nworld\n!";
        let ranges = compute_line_ranges(txt);
        assert_eq!(find_line_col(&ranges, txt.len(), 0), (0, 0));
        assert_eq!(find_line_col(&ranges, txt.len(), 5), (0, 5));
        assert_eq!(find_line_col(&ranges, txt.len(), 6), (1, 0));
        assert_eq!(find_line_col(&ranges, txt.len(), 11), (1, 5));
        assert_eq!(find_line_col(&ranges, txt.len(), 12), (2, 0));
        assert_eq!(find_line_col(&ranges, txt.len(), 99), (2, 1));
    }

    #[test]
    fn grapheme_boundary_handles_ascii_and_unicode() {
        let s = "ab\ncd — é";
        assert_eq!(prev_grapheme_boundary(s, 3), 2);
        assert_eq!(next_grapheme_boundary(s, 2), 3);
        let e_pos = s.len() - "é".len();
        assert_eq!(prev_grapheme_boundary(s, s.len()), e_pos);
        assert_eq!(next_grapheme_boundary(s, e_pos), s.len());
    }

    #[test]
    fn incremental_single_line_update_matches_full_recompute() {
        let mut s = "first\nsecond line\nthird".to_string();
        let mut ranges = compute_line_ranges(&s);
        // Replace "second" (bytes 6..12) with "updated"
        s.replace_range(6..12, "updated");
        let delta = "updated".len() as isize - "second".len() as isize;
        let new_end = (ranges[1].end as isize + delta) as usize;
        apply_single_line_range_update(&mut ranges, 1, new_end, delta);
        assert_eq!(ranges, compute_line_ranges(&s));
    }

    #[test]
    fn lenis_damp_step_is_framerate_independent() {
        let (one_60hz, _, _) = lenis_damp_step(0.0, 200.0, 1.0 / 60.0);
        let (half_1, _, _) = lenis_damp_step(0.0, 200.0, 1.0 / 120.0);
        let (two_120hz, _, _) = lenis_damp_step(half_1, 200.0, 1.0 / 120.0);
        assert!((one_60hz - two_120hz).abs() < 1e-4);
    }

    #[test]
    fn lenis_damp_step_converges_and_settles_both_directions() {
        let mut y = 0.0f32;
        let mut settled = false;
        for _ in 0..120 {
            let (next, _, done) = lenis_damp_step(y, 300.0, 1.0 / 60.0);
            assert!(next >= y);
            y = next;
            if done {
                settled = true;
                break;
            }
        }
        assert!(settled);
        assert_eq!(y, 300.0);

        let mut settled_up = false;
        for _ in 0..120 {
            let (next, _, done) = lenis_damp_step(y, 0.0, 1.0 / 60.0);
            assert!(next <= y);
            y = next;
            if done {
                settled_up = true;
                break;
            }
        }
        assert!(settled_up);
        assert_eq!(y, 0.0);
    }

    #[test]
    fn prev_word_boundary_handles_prose_spaces_indent_newlines_latex_and_unicode() {
        // Prose
        assert_eq!(prev_word_boundary("hello world", 11), 6);
        assert_eq!(prev_word_boundary("hello world", 6), 0);
        // Trailing horizontal spaces before word
        assert_eq!(prev_word_boundary("hello   ", 8), 0);
        // Leading indentation does not cross newline
        let indented = "alpha\n    beta";
        assert_eq!(prev_word_boundary(indented, 10), 6);
        // Immediately after newline deletes just the newline
        assert_eq!(prev_word_boundary("alpha\n", 6), 5);
        assert_eq!(prev_word_boundary(indented, 6), 5);
        // LaTeX command and delimiters
        let latex = r"\textbf{hello}";
        assert_eq!(prev_word_boundary(latex, latex.len()), latex.len() - 1); // `}`
        assert_eq!(prev_word_boundary(latex, latex.len() - 1), 8); // `hello`
        assert_eq!(prev_word_boundary(latex, 8), 7); // `{`
        assert_eq!(prev_word_boundary(latex, 7), 1); // `textbf`
        assert_eq!(prev_word_boundary(latex, 1), 0); // `\`
        // Unicode words
        let uni = "café résumé";
        let space_after_cafe = "café ".len();
        assert_eq!(prev_word_boundary(uni, uni.len()), space_after_cafe);
        assert_eq!(prev_word_boundary(uni, space_after_cafe), 0);
        // Mid-char offset clamps safely
        assert_eq!(prev_word_boundary("é", 1), 0);
        assert_eq!(prev_word_boundary("", 0), 0);
    }

    #[test]
    fn wrap_line_segments_handles_empty_short_word_hard_and_utf8() {
        assert_eq!(wrap_line_segments("", 10), vec![0..0]);
        assert_eq!(wrap_line_segments("short", 10), vec![0..5]);

        // Word-boundary wrap (max_cols clamped to >= 8)
        let s = "abc defghij";
        let segs = wrap_line_segments(s, 8);
        assert_eq!(segs, vec![0..4, 4..11]);
        assert_eq!(&s[segs[0].clone()], "abc ");
        assert_eq!(&s[segs[1].clone()], "defghij");

        // Hard wrap of unbroken token
        let long = "abcdefghijklmnop";
        let hard = wrap_line_segments(long, 8);
        assert_eq!(hard, vec![0..8, 8..16]);

        // Multi-byte UTF-8 boundaries
        let utf8 = "αβγδεζηθικ";
        let utf8_segs = wrap_line_segments(utf8, 8);
        assert_eq!(utf8_segs.len(), 2);
        for seg in &utf8_segs {
            assert!(!seg.is_empty());
            assert!(utf8.is_char_boundary(seg.start));
            assert!(utf8.is_char_boundary(seg.end));
        }
        assert_eq!(&utf8[utf8_segs[0].clone()], "αβγδεζηθ");
        assert_eq!(&utf8[utf8_segs[1].clone()], "ικ");
    }

    #[test]
    fn slice_text_runs_preserves_lengths_and_colors_across_wrap_boundaries() {
        let f = font(FONT_MONO);
        let line = r"\section{Intro} % comment across wrap boundary";
        let full_runs = highlight_latex_line(line, &f);
        let segs = wrap_line_segments(line, 20);
        assert!(segs.len() >= 2);
        for seg in segs {
            let sliced = slice_text_runs(&full_runs, seg.start, seg.end);
            let sum: usize = sliced.iter().map(|r| r.len).sum();
            assert_eq!(sum, seg.end - seg.start);
        }
        // Check a slice inside the comment preserves comment color
        let comment_start = line.find('%').unwrap();
        let comment_runs = slice_text_runs(&full_runs, comment_start + 2, line.len());
        assert_eq!(comment_runs.len(), 1);
        assert_eq!(comment_runs[0].color, full_runs.last().unwrap().color);
    }

    #[test]
    fn keystroke_bindings_parse_cleanly() {
        assert!(gpui::Keystroke::parse("alt-z").is_ok());
        assert!(gpui::Keystroke::parse("ctrl-backspace").is_ok());
        assert!(gpui::Keystroke::parse("alt-backspace").is_ok());
    }
}
