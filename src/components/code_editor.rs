use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, GlobalElementId, KeyBinding,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point,
    ScrollWheelEvent, ShapedLine, SharedString, Style, TextRun, UTF16Selection, Window, actions,
    div, fill, font, point, prelude::*, px, relative, size,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::latex::highlight::highlight_latex_line;
use crate::theme::{
    BG_CODE, FONT_MONO, N450, TEXT_EDITOR_HINT, TEXT_PRIMARY, TEXT_SECONDARY, color, color_alpha,
};

actions!(
    prism_code_editor,
    [
        CeBackspace,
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
    ]
);

pub fn bind_code_editor_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("backspace", CeBackspace, Some("LatexCodeEditor")),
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
    ]);
}

#[derive(Debug, Clone)]
pub enum CodeEditorEvent {
    Changed(String),
    CursorMoved,
}

#[derive(Clone)]
struct LineRange {
    start: usize,
    end: usize, // excludes trailing '\n'
}

pub struct LatexCodeEditor {
    focus_handle: FocusHandle,
    content: String,
    line_ranges: Vec<LineRange>,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    undo_stack: Vec<(String, Range<usize>)>,
    redo_stack: Vec<(String, Range<usize>)>,
    scroll_y: f32,
    line_height: f32,
    font_size: f32,
    gutter_width: f32,
    last_bounds: Option<Bounds<Pixels>>,
    last_shaped_lines: Vec<(usize, ShapedLine)>, // (line_index, shaped)
    is_selecting: bool,
    bottom_padding_px: f32,
}

impl EventEmitter<CodeEditorEvent> for LatexCodeEditor {}

impl LatexCodeEditor {
    pub fn new(cx: &mut Context<Self>, initial: &str) -> Self {
        let normalized = initial.replace("\r\n", "\n");
        let line_ranges = compute_line_ranges(&normalized);
        Self {
            focus_handle: cx.focus_handle(),
            content: normalized,
            line_ranges,
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            scroll_y: 0.0,
            line_height: 22.0,
            font_size: 13.5,
            gutter_width: 48.0,
            last_bounds: None,
            last_shaped_lines: Vec::new(),
            is_selecting: false,
            bottom_padding_px: 190.0,
        }
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    pub fn set_text(&mut self, new_text: &str, cx: &mut Context<Self>) {
        let normalized = new_text.replace("\r\n", "\n");
        self.content = normalized;
        self.line_ranges = compute_line_ranges(&self.content);
        self.selected_range = 0..0;
        self.selection_reversed = false;
        self.marked_range = None;
        self.scroll_y = 0.0;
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
            self.selected_range = lr.start..lr.start;
            self.selection_reversed = false;
            let target_y = (idx as f32 * self.line_height - 100.0).max(0.0);
            self.scroll_y = target_y.min(self.max_scroll_y());
            cx.emit(CodeEditorEvent::CursorMoved);
            cx.notify();
        }
    }

    fn max_scroll_y(&self) -> f32 {
        let viewport_h = self
            .last_bounds
            .map(|b| f32::from(b.size.height))
            .unwrap_or(500.0);
        let total_h = self.line_ranges.len() as f32 * self.line_height + self.bottom_padding_px;
        (total_h - viewport_h).max(0.0)
    }

    fn clamp_scroll(&mut self) {
        self.scroll_y = self.scroll_y.clamp(0.0, self.max_scroll_y());
    }

    fn ensure_cursor_visible(&mut self) {
        let (line_idx, _) = self.line_col_for_offset(self.cursor_offset());
        let line_top = line_idx as f32 * self.line_height;
        let line_bottom = line_top + self.line_height;
        let viewport_h = self
            .last_bounds
            .map(|b| f32::from(b.size.height))
            .unwrap_or(500.0);
        let usable_h = (viewport_h - 140.0).max(self.line_height * 3.0);
        if line_top < self.scroll_y {
            self.scroll_y = line_top;
        } else if line_bottom > self.scroll_y + usable_h {
            self.scroll_y = line_bottom - usable_h;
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
        let clamped = offset.min(self.content.len());
        for (i, lr) in self.line_ranges.iter().enumerate() {
            if clamped <= lr.end || i + 1 == self.line_ranges.len() {
                return (i, clamped.saturating_sub(lr.start));
            }
        }
        (0, 0)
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
            .push((self.content.clone(), self.selected_range.clone()));
        if self.undo_stack.len() > 200 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    fn apply_edit(&mut self, range: Range<usize>, insert: &str, cx: &mut Context<Self>) {
        self.push_undo();
        let clean = insert.replace("\r\n", "\n");
        let start = range.start.min(self.content.len());
        let end = range.end.min(self.content.len());
        let mut next = String::with_capacity(self.content.len() + clean.len());
        next.push_str(&self.content[..start]);
        next.push_str(&clean);
        next.push_str(&self.content[end..]);
        self.content = next;
        self.line_ranges = compute_line_ranges(&self.content);
        let new_caret = start + clean.len();
        self.selected_range = new_caret..new_caret;
        self.selection_reversed = false;
        self.marked_range = None;
        self.ensure_cursor_visible();
        cx.emit(CodeEditorEvent::Changed(self.content.clone()));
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
        self.content
            .grapheme_indices(true)
            .rev()
            .find_map(|(idx, _)| (idx < offset).then_some(idx))
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .find_map(|(idx, _)| (idx > offset).then_some(idx))
            .unwrap_or(self.content.len())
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
        let (line, col) = self.line_col_for_offset(self.cursor_offset());
        if line > 0 {
            self.move_to(self.offset_for_line_col(line - 1, col), cx);
        } else {
            self.move_to(0, cx);
        }
    }

    fn down(&mut self, _: &CeDown, _: &mut Window, cx: &mut Context<Self>) {
        let (line, col) = self.line_col_for_offset(self.cursor_offset());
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
        let (line, col) = self.line_col_for_offset(self.cursor_offset());
        let target = if line > 0 {
            self.offset_for_line_col(line - 1, col)
        } else {
            0
        };
        self.select_to(target, cx);
    }

    fn select_down(&mut self, _: &CeSelectDown, _: &mut Window, cx: &mut Context<Self>) {
        let (line, col) = self.line_col_for_offset(self.cursor_offset());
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
        let (line, _) = self.line_col_for_offset(self.cursor_offset());
        self.move_to(self.line_ranges[line].start, cx);
    }

    fn end(&mut self, _: &CeEnd, _: &mut Window, cx: &mut Context<Self>) {
        let (line, _) = self.line_col_for_offset(self.cursor_offset());
        self.move_to(self.line_ranges[line].end, cx);
    }

    fn page_up(&mut self, _: &CePageUp, _: &mut Window, cx: &mut Context<Self>) {
        let (line, col) = self.line_col_for_offset(self.cursor_offset());
        let target_line = line.saturating_sub(20);
        self.move_to(self.offset_for_line_col(target_line, col), cx);
    }

    fn page_down(&mut self, _: &CePageDown, _: &mut Window, cx: &mut Context<Self>) {
        let (line, col) = self.line_col_for_offset(self.cursor_offset());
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
        if let Some((prev_text, prev_sel)) = self.undo_stack.pop() {
            self.redo_stack
                .push((self.content.clone(), self.selected_range.clone()));
            self.content = prev_text;
            self.line_ranges = compute_line_ranges(&self.content);
            self.selected_range = prev_sel;
            self.selection_reversed = false;
            self.ensure_cursor_visible();
            cx.emit(CodeEditorEvent::Changed(self.content.clone()));
            cx.notify();
        }
    }

    fn redo(&mut self, _: &CeRedo, _: &mut Window, cx: &mut Context<Self>) {
        if let Some((next_text, next_sel)) = self.redo_stack.pop() {
            self.undo_stack
                .push((self.content.clone(), self.selected_range.clone()));
            self.content = next_text;
            self.line_ranges = compute_line_ranges(&self.content);
            self.selected_range = next_sel;
            self.selection_reversed = false;
            self.ensure_cursor_visible();
            cx.emit(CodeEditorEvent::Changed(self.content.clone()));
            cx.notify();
        }
    }

    fn offset_for_mouse_position(&self, pos: Point<Pixels>) -> usize {
        let Some(bounds) = self.last_bounds else {
            return 0;
        };
        let rel_y = f32::from(pos.y - bounds.top()) + self.scroll_y;
        let line_idx = ((rel_y / self.line_height).floor() as isize)
            .clamp(0, self.line_ranges.len().saturating_sub(1) as isize)
            as usize;
        let lr = &self.line_ranges[line_idx];
        let text_left = bounds.left() + px(self.gutter_width + 12.0);
        let rel_x = (pos.x - text_left).max(px(0.0));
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
            self.select_to(offset, cx);
        }
    }

    fn on_scroll_wheel(
        &mut self,
        event: &ScrollWheelEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let delta_px = match event.delta {
            gpui::ScrollDelta::Lines(p) => -p.y * self.line_height * 2.5,
            gpui::ScrollDelta::Pixels(p) => -f32::from(p.y),
        };
        self.scroll_y = (self.scroll_y + delta_px).clamp(0.0, self.max_scroll_y());
        cx.notify();
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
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
    line_idx: usize,
    y: Pixels,
    line_num_shaped: ShapedLine,
    code_shaped: Option<ShapedLine>,
    hint_shaped: Option<ShapedLine>,
}

struct CodePrepaintState {
    lines: Vec<PaintedLine>,
    quads: Vec<PaintQuad>,
    cursor: Option<PaintQuad>,
    scrollbar: Option<PaintQuad>,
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
        let mono = font(FONT_MONO);
        let ui = font("Segoe UI");

        let viewport_h = f32::from(bounds.size.height).max(1.0);
        let first_line = (ed.scroll_y / lh).floor().max(0.0) as usize;
        let visible_count = ((viewport_h / lh).ceil() as usize) + 2;
        let last_line = (first_line + visible_count).min(ed.line_ranges.len());

        let cursor_offset = ed.cursor_offset();
        let (active_line_idx, _) = ed.line_col_for_offset(cursor_offset);
        let is_focused = ed.focus_handle.is_focused(window);
        let sel = ed.selected_range.clone();

        let mut quads = Vec::new();
        let mut painted_lines = Vec::with_capacity(last_line.saturating_sub(first_line));
        let mut cursor_quad = None;

        for line_idx in first_line..last_line {
            let lr = &ed.line_ranges[line_idx];
            let line_str = &ed.content[lr.start..lr.end];
            let y = bounds.top() + px(line_idx as f32 * lh - ed.scroll_y);

            if line_idx == active_line_idx {
                quads.push(fill(
                    Bounds::new(
                        point(bounds.left() + px(gutter_w + 6.0), y),
                        size(bounds.size.width - px(gutter_w + 14.0), px(lh)),
                    ),
                    color_alpha(0xffffff0a),
                ));
            }

            let num_text: SharedString = format!("{}", line_idx + 1).into();
            let num_color = if line_idx == active_line_idx {
                color(TEXT_SECONDARY)
            } else {
                color(N450)
            };
            let num_runs = [TextRun {
                len: num_text.len(),
                font: mono.clone(),
                color: num_color,
                background_color: None,
                underline: None,
                strikethrough: None,
            }];
            let line_num_shaped = window
                .text_system()
                .shape_line(num_text, px(12.5), &num_runs, None);

            let code_shaped = if !line_str.is_empty() {
                let runs = highlight_latex_line(line_str, &mono);
                let shared: SharedString = line_str.to_string().into();
                Some(window.text_system().shape_line(shared, font_sz, &runs, None))
            } else {
                None
            };

            // Selection highlight on this line
            if !sel.is_empty() && sel.end > lr.start && sel.start <= lr.end {
                let s_start = sel.start.saturating_sub(lr.start).min(line_str.len());
                let s_end = (sel.end - lr.start).min(line_str.len());
                let x0 = code_shaped
                    .as_ref()
                    .map(|s| s.x_for_index(s_start))
                    .unwrap_or(px(0.0));
                let x1 = if sel.end > lr.end {
                    code_shaped
                        .as_ref()
                        .map(|s| s.x_for_index(line_str.len()) + px(8.0))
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
            let hint_shaped = if line_idx == active_line_idx && line_str.is_empty() {
                let hint: SharedString = "press ctrl K to ask AI".into();
                let runs = [TextRun {
                    len: hint.len(),
                    font: ui.clone(),
                    color: color(TEXT_EDITOR_HINT),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                }];
                Some(
                    window
                        .text_system()
                        .shape_line(hint, px(13.0), &runs, None),
                )
            } else {
                None
            };

            // Cursor quad
            if is_focused && line_idx == active_line_idx && sel.is_empty() {
                let local_col = cursor_offset.saturating_sub(lr.start).min(line_str.len());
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
                line_idx,
                y,
                line_num_shaped,
                code_shaped,
                hint_shaped,
            });
        }

        // Subtle scrollbar thumb on right edge
        let total_h = ed.line_ranges.len() as f32 * lh + ed.bottom_padding_px;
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
            let num_w = pl.line_num_shaped.width;
            let num_x = (bounds.left() + px(gutter_w) - num_w).max(bounds.left() + px(4.0));
            let _ = pl
                .line_num_shaped
                .paint(point(num_x, pl.y + px(2.0)), lh, window, cx);

            let text_origin = point(bounds.left() + px(gutter_w + 12.0), pl.y);
            if let Some(hint) = pl.hint_shaped {
                let _ = hint.paint(text_origin + point(px(2.0), px(1.0)), lh, window, cx);
            }
            if let Some(code) = pl.code_shaped {
                let _ = code.paint(text_origin, lh, window, cx);
                cached_shapes.push((pl.line_idx, code));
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
        });
    }
}

impl Render for LatexCodeEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .key_context("LatexCodeEditor")
            .track_focus(&self.focus_handle)
            .cursor(CursorStyle::IBeam)
            .size_full()
            .bg(color(BG_CODE))
            .overflow_hidden()
            .on_action(cx.listener(Self::backspace))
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
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_scroll_wheel(cx.listener(Self::on_scroll_wheel))
            .child(CodeEditorElement {
                editor: cx.entity(),
            })
    }
}

impl Focusable for LatexCodeEditor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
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
