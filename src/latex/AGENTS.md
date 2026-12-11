# `src/latex/` — LaTeX Engine, Highlighting, Sync & Export

Handles everything related to LaTeX parsing, syntax highlighting, linting, compilation (built-in AST + external TeX engines), built-in PDF binary generation, AI line diffs, and preview-to-source synchronization.

## Files

- **`mod.rs`**: Exports `compiler`, `diff`, `highlight`, `parser`, `pdf_export`, `source_sync`.
- **`parser.rs`**: Core LaTeX parser and analyzer:
  - AST types: `LatexDoc`, `DocBlock`, `DocStyle`, `InlineSpan`, `ListBullet`, `ListItem`, `ColAlign`, `TableRow`.
  - Document parsing (`parse_document`, `parse_inline_spans`, `spans_plain_text`), math Unicode prettification (`pretty_math`), section outline (`parse_outline`), word/math/figure statistics (`compute_stats`), and diagnostics (`lint_latex`).
- **`compiler.rs`**: Project compilation orchestrator (`compile_project`, `CompileResult`, `CompileStatus`). Runs built-in AST compilation (`parse_document` + `lint_latex`) and optionally invokes external `pdflatex`, `xelatex`, or `lualatex` when configured and present on `PATH`.
- **`highlight.rs`**: Real-time single-line tokenizer (`highlight_latex_line`) returning GPUI `TextRun`s styled with `crate::ui::theme::SYNTAX_*` tokens.
  - **Invariant**: Sum of `run.len` MUST exactly equal `line.len()` (bytes), and every boundary MUST land on valid UTF-8 char boundaries.
- **`pdf_export.rs`**: Built-in pure-Rust PDF generator (`generate_builtin_pdf_bytes`, `generate_builtin_pdf_bytes_with_page_size`) and `export_project_pdf` (writes `.pdf` using built-in generator or external TeX engine output).
- **`source_sync.rs`**: Preview-to-source bidirectional mapping (`build_source_text_map`, `find_editable_latex_range`, `build_safe_latex_replacement`, `PreviewEditTarget`).
  - **Invariant**: Preserves consecutive spaces, leading/trailing spaces, `\textbf`/`\textit`/`\href` wrappers, and brace balance when editing selected PDF preview text back into `.tex` source.
- **`diff.rs`**: AI edit response parser and line-level diff engine (`compute_line_diff`, `diff_stats`, `parse_ai_latex_edit_response`, `format_change_log_message`, `DiffLine`, `DiffLineKind`, `ParsedAiEdit`).

## Maintenance Rule

Update this `AGENTS.md` (and `src/AGENTS.md` if modules change) whenever files or major LaTeX pipeline responsibilities change in `src/latex/`.
