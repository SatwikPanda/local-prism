use gpui::{Font, Hsla, TextRun};

use crate::ui::theme::{
    SYNTAX_COMMAND, SYNTAX_COMMENT, SYNTAX_DELIM, SYNTAX_MATH, SYNTAX_OPTION, SYNTAX_PLAIN, color,
};

/// Produces GPUI `TextRun`s for a single LaTeX line.
/// Guarantees that the sum of `run.len` equals `line.len()` and every slice is on UTF-8 char boundaries.
pub fn highlight_latex_line(line: &str, font: &Font) -> Vec<TextRun> {
    if line.is_empty() {
        return Vec::new();
    }

    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut runs: Vec<TextRun> = Vec::with_capacity(8);
    let col_comment = color(SYNTAX_COMMENT);
    let col_math = color(SYNTAX_MATH);
    let col_command = color(SYNTAX_COMMAND);
    let col_delim = color(SYNTAX_DELIM);
    let col_option = color(SYNTAX_OPTION);
    let col_plain = color(SYNTAX_PLAIN);
    let mut i = 0;

    while i < len {
        // 1. Comment `%` (unless escaped `\%`)
        if bytes[i] == b'%' {
            push_run(&mut runs, len - i, font, col_comment);
            break;
        }

        // 2. Inline math `$ ... $`
        if bytes[i] == b'$' {
            let start = i;
            i += 1;
            if i < len && bytes[i] == b'$' {
                i += 1;
            }
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'$' {
                    i += 1;
                    if i < len && bytes[i] == b'$' {
                        i += 1;
                    }
                    break;
                }
                i += 1;
            }
            push_run(&mut runs, i - start, font, col_math);
            continue;
        }

        // 3. Backslash command `\cmd` or `\[` / `\]` / `\{` / `\}`
        if bytes[i] == b'\\' {
            let start = i;
            i += 1;
            if i < len {
                if matches!(bytes[i], b'[' | b']') {
                    i += 1;
                    push_run(&mut runs, i - start, font, col_math);
                    continue;
                } else if bytes[i].is_ascii_alphabetic() {
                    while i < len && (bytes[i].is_ascii_alphabetic() || bytes[i] == b'*') {
                        i += 1;
                    }
                    let cmd = &line[start..i];
                    let cmd_color = if is_math_command(cmd) {
                        col_math
                    } else {
                        col_command
                    };
                    push_run(&mut runs, i - start, font, cmd_color);
                    continue;
                } else {
                    // Single non-ASCII or escaped char (`\\`, `\%`, `\{`, `\}`)
                    let ch_len = if bytes[i] < 0x80 {
                        1
                    } else {
                        line[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1)
                    };
                    i += ch_len;
                    push_run(&mut runs, i - start, font, col_command);
                    continue;
                }
            } else {
                push_run(&mut runs, 1, font, col_command);
                continue;
            }
        }

        // 4. Bracketed option `[...]` on same line
        if bytes[i] == b'[' {
            push_run(&mut runs, 1, font, col_delim);
            i += 1;
            let opt_start = i;
            while i < len && bytes[i] != b']' && bytes[i] != b'\\' && bytes[i] != b'%' {
                i += 1;
            }
            if i > opt_start {
                push_run(&mut runs, i - opt_start, font, col_option);
            }
            if i < len && bytes[i] == b']' {
                push_run(&mut runs, 1, font, col_delim);
                i += 1;
            }
            continue;
        }

        // 5. Braces & brackets
        if matches!(bytes[i], b'{' | b'}' | b']') {
            push_run(&mut runs, 1, font, col_delim);
            i += 1;
            continue;
        }

        // 6. Plain UTF-8 run up to next special delimiter (ASCII fast-path)
        let start = i;
        while i < len && !matches!(bytes[i], b'\\' | b'%' | b'$' | b'{' | b'}' | b'[' | b']') {
            if bytes[i] < 0x80 {
                i += 1;
            } else {
                let ch_len = line[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
                i += ch_len;
            }
        }
        push_run(&mut runs, i - start, font, col_plain);
    }

    runs
}

fn push_run(runs: &mut Vec<TextRun>, len: usize, font: &Font, col: Hsla) {
    if len == 0 {
        return;
    }
    if let Some(last) = runs.last_mut()
        && last.color == col
    {
        last.len += len;
        return;
    }
    runs.push(TextRun {
        len,
        font: font.clone(),
        color: col,
        background_color: None,
        underline: None,
        strikethrough: None,
    });
}

fn is_math_command(cmd: &str) -> bool {
    matches!(
        cmd,
        "\\mathcal"
            | "\\frac"
            | "\\left"
            | "\\right"
            | "\\cos"
            | "\\sin"
            | "\\tan"
            | "\\sum"
            | "\\int"
            | "\\prod"
            | "\\pi"
            | "\\alpha"
            | "\\beta"
            | "\\gamma"
            | "\\theta"
            | "\\lambda"
            | "\\times"
            | "\\cdot"
            | "\\arrow"
            | "\\sqrt"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::storage::EXAMPLE_MAIN_TEX;
    use gpui::font;

    #[test]
    fn highlight_preserves_exact_byte_lengths_for_example() {
        let f = font("Consolas");
        for (idx, line) in EXAMPLE_MAIN_TEX.lines().enumerate() {
            let runs = highlight_latex_line(line, &f);
            let sum: usize = runs.iter().map(|r| r.len).sum();
            assert_eq!(sum, line.len(), "byte length mismatch on line {}", idx + 1);
            let mut offset = 0;
            for r in &runs {
                offset += r.len;
                assert!(line.is_char_boundary(offset), "bad utf8 boundary on line {}", idx + 1);
            }
        }
    }

    #[test]
    fn highlight_handles_utf8_text() {
        let f = font("Consolas");
        let line = r"\textbf{Prism} — α + β % comment — naïve";
        let runs = highlight_latex_line(line, &f);
        let sum: usize = runs.iter().map(|r| r.len).sum();
        assert_eq!(sum, line.len());
    }
}
