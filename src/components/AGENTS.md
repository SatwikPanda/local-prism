# `src/components/` — Reusable GPUI Widgets & Panels

Contains stateful GPUI entities (`LatexCodeEditor`, `TextInput`) and stateless render components wired via `*Actions` callback structs.

## Files

- **`mod.rs`**: Exports `ai_dock`, `code_editor`, `pdf_preview`, `settings_panel`, `text_input`, `titlebar`, `tools_panel`.
- **`code_editor.rs`**: Custom GPUI LaTeX code editor entity (`LatexCodeEditor`, `CodeEditorEvent`, `bind_code_editor_keys`):
  - Full text editing, undo/redo stack, clipboard copy/cut/paste, mouse selection, and `Ctrl+Backspace` / `Alt+Backspace` word deletion (`prev_word_boundary`).
  - Toggleable visual word wrap (`Alt+Z`) with wrapped-row navigation, mouse hit-testing, and primary-line gutter numbers.
  - Per-line syntax highlighting via `crate::latex::highlight::highlight_latex_line` and Lenis smooth vertical scrolling.
- **`text_input.rs`**: Single-line reusable GPUI input (`TextInput`, `TextInputEvent`, `bind_text_input_keys`) supporting masked password display (`masked_offset_roundtrip`), horizontal scroll, IME/UTF-16 selection, and clipboard/word-delete bindings.
- **`pdf_preview.rs`**: Live HiDPI PDF preview viewport (`render_pdf_preview`, `PdfPreviewViewState`, `PdfPreviewActions`, `PreviewInlineEditView`):
  - Renders rasterized page images from `RenderedDocumentSnapshot`, progressive Gaussian blur behind floating top/bottom toolbars (`PreviewBlurCache`), search match counting/highlighting (`apply_search_highlights`), and pagination helpers (`paginate_blocks`, `page_scroll_y_offset`, `page_for_scroll_y`, `preview_content_height`).
  - Supports text drag/word/line selection overlays and the floating inline edit popover synced back to `.tex` source.
- **`ai_dock.rs`**: Floating bottom AI prompt dock (`render_floating_ai_dock`, `AiDockActions`) over the code editor and full chat thread view (`render_chat_tab_view`, `ChatTabActions`) for the left sidebar's AI tab.
- **`tools_panel.rs`**: Right/sidebar tools drawer (`render_tools_panel`, `ToolsPanelActions`) covering Document Outline, Word/Math/Figure Stats, Diagnostics/Linting, Version Snapshots, and Line-Anchored Comments.
- **`settings_panel.rs`**: Full-screen modal settings UI (`render_settings_modal`, `SettingsTab`) with tabs for Editor, Preview/TeX Engine, and AI Providers (Gemini, OpenAI, Anthropic, Ollama), including API key masking, model discovery, and connection testing.
- **`titlebar.rs`**: Floating custom window controls (`render_floating_window_controls`: minimize, maximize/restore, close) adapting to light or dark surfaces.

## Conventions & Gotchas

- **Keybinding Contexts**: Both `LatexCodeEditor` and `TextInput` register GPUI `actions!` and `bind_*_keys(cx)` functions that must remain called from `src/main.rs`.
- **Stateless Renderers**: `ai_dock`, `pdf_preview`, `settings_panel`, `titlebar`, and `tools_panel` take view structs + `Rc<dyn Fn(...)>` action callbacks rather than owning app state.

## Maintenance Rule

Update this `AGENTS.md` (and `src/AGENTS.md` if modules change) whenever files or major component boundaries change in `src/components/`.
