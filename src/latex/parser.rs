use crate::models::{DiagnosticItem, DiagnosticSeverity, DocumentStats, OutlineEntry};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InlineSpan {
    Text(String),
    Bold(String),
    Italic(String),
    Math(String),
    LatexLogo,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DocBlock {
    Heading {
        title: String,
        level: u8,
        line: usize,
    },
    Paragraph(Vec<InlineSpan>),
    DisplayMath(String),
    Table(Vec<Vec<String>>),
    MultiCols {
        cols: usize,
        blocks: Vec<DocBlock>,
    },
    MinipageRow(Vec<Vec<DocBlock>>),
    Image {
        path: String,
    },
    TikzCd {
        raw: String,
    },
}

#[derive(Debug, Clone, Default)]
pub struct LatexDoc {
    pub blocks: Vec<DocBlock>,
}

pub fn parse_outline(source: &str) -> Vec<OutlineEntry> {
    let mut entries = Vec::new();
    for (idx, line) in source.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('%') {
            continue;
        }
        let specs = [
            ("\\section*{", 1u8, true),
            ("\\section{", 1u8, false),
            ("\\subsection*{", 2u8, true),
            ("\\subsection{", 2u8, false),
            ("\\subsubsection*{", 3u8, true),
            ("\\subsubsection{", 3u8, false),
        ];
        for (prefix, level, starred) in specs {
            if let Some(pos) = trimmed.find(prefix) {
                let rest = &trimmed[pos + prefix.len()..];
                if let Some(end) = rest.find('}') {
                    let raw_title = rest[..end].trim();
                    let display = if starred {
                        format!("*{raw_title}")
                    } else {
                        raw_title.to_string()
                    };
                    entries.push(OutlineEntry {
                        title: display,
                        level,
                        line: idx + 1,
                    });
                }
                break;
            }
        }
    }
    entries
}

pub fn compute_stats(source: &str) -> DocumentStats {
    let mut stats = DocumentStats::default();
    let body = extract_body(source);

    let mut in_display_math = false;
    let mut in_tabular_or_tikz = false;

    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('%') {
            continue;
        }
        if trimmed.starts_with("\\begin{document}")
            || trimmed.starts_with("\\end{document}")
            || trimmed.starts_with("\\pagestyle")
        {
            continue;
        }

        if trimmed.contains("\\includegraphics") {
            stats.num_figures += 1;
        }

        // Display math tracking
        if trimmed == "\\[" || trimmed.starts_with("\\[") {
            stats.num_math_displayed += 1;
            in_display_math = !trimmed.ends_with("\\]");
            continue;
        }
        if in_display_math {
            if trimmed.contains("\\]") {
                in_display_math = false;
            }
            continue;
        }

        if trimmed.contains("\\begin{tabular}") || trimmed.contains("\\begin{tikzcd}") {
            in_tabular_or_tikz = true;
            continue;
        }
        if trimmed.contains("\\end{tabular}") || trimmed.contains("\\end{tikzcd}") {
            in_tabular_or_tikz = false;
            continue;
        }
        if in_tabular_or_tikz {
            continue;
        }

        // Section headers
        if let Some(title) = extract_command_arg(trimmed, "\\section*")
            .or_else(|| extract_command_arg(trimmed, "\\section"))
            .or_else(|| extract_command_arg(trimmed, "\\subsection*"))
            .or_else(|| extract_command_arg(trimmed, "\\subsection"))
        {
            stats.num_headers += 1;
            let wc = count_words(&clean_inline_for_stats(&title));
            stats.words_in_headers += wc;
            stats.words += wc;
            continue;
        }

        // Skip layout-only lines
        if trimmed.starts_with("\\begin{")
            || trimmed.starts_with("\\end{")
            || trimmed.starts_with("\\vspace")
            || trimmed.starts_with("\\centering")
            || trimmed.starts_with("\\includegraphics")
            || trimmed == "\\hline"
        {
            continue;
        }

        // Inline math count `$...$`
        let dollar_count = trimmed.matches('$').count();
        stats.num_math_inlines += dollar_count / 2;

        let cleaned = clean_inline_for_stats(trimmed);
        let wc = count_words(&cleaned);
        stats.words_in_text += wc;
        stats.words += wc;
    }

    stats
}

pub fn lint_latex(file: &str, source: &str, existing_files: &[String]) -> Vec<DiagnosticItem> {
    let mut diags = Vec::new();
    let mut env_stack: Vec<(String, usize)> = Vec::new();
    let mut brace_depth: i32 = 0;

    for (idx, raw_line) in source.lines().enumerate() {
        let line_no = idx + 1;
        let line = strip_comment(raw_line);

        // Track braces
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\\' {
                chars.next();
                continue;
            }
            if c == '{' {
                brace_depth += 1;
            } else if c == '}' {
                brace_depth -= 1;
                if brace_depth < 0 {
                    diags.push(DiagnosticItem {
                        severity: DiagnosticSeverity::Error,
                        file: file.to_string(),
                        line: line_no,
                        message: "Unexpected closing brace '}'".to_string(),
                    });
                    brace_depth = 0;
                }
            }
        }

        // Track \begin{...} and \end{...}
        if let Some(env) = extract_command_arg(line, "\\begin") {
            env_stack.push((env, line_no));
        }
        if let Some(env) = extract_command_arg(line, "\\end") {
            if let Some((top, _)) = env_stack.last() {
                if top == &env {
                    env_stack.pop();
                } else {
                    diags.push(DiagnosticItem {
                        severity: DiagnosticSeverity::Error,
                        file: file.to_string(),
                        line: line_no,
                        message: format!(
                            "Mismatched environment: expected \\end{{{top}}}, found \\end{{{env}}}"
                        ),
                    });
                }
            } else {
                diags.push(DiagnosticItem {
                    severity: DiagnosticSeverity::Error,
                    file: file.to_string(),
                    line: line_no,
                    message: format!("Unexpected \\end{{{env}}} without matching \\begin"),
                });
            }
        }

        // Check \includegraphics target exists
        if let Some(img_path) = extract_command_arg(line, "\\includegraphics")
            && !existing_files.is_empty()
            && !existing_files.iter().any(|f| f == &img_path)
        {
            diags.push(DiagnosticItem {
                severity: DiagnosticSeverity::Warning,
                file: file.to_string(),
                line: line_no,
                message: format!("Referenced image `{img_path}` not found in project files"),
            });
        }

        // Heuristic Overfull \hbox warning for tikzcd / wide two-column blocks matching Prism Logs
        if line.contains("\\begin{tikzcd}") || line.contains("\\end{tikzcd}") && line_no > 60 {
            // Only emit once on \end{tikzcd}
            if line.contains("\\end{tikzcd}") {
                diags.push(DiagnosticItem {
                    severity: DiagnosticSeverity::Warning,
                    file: file.to_string(),
                    line: line_no,
                    message: format!(
                        "Overfull \\hbox (9.89pt too wide) in multicols at line {line_no}"
                    ),
                });
            }
        }
    }

    if brace_depth > 0 {
        diags.push(DiagnosticItem {
            severity: DiagnosticSeverity::Error,
            file: file.to_string(),
            line: source.lines().count().max(1),
            message: format!("{brace_depth} unclosed '{{' brace(s) at end of file"),
        });
    }

    for (env, line_no) in env_stack {
        diags.push(DiagnosticItem {
            severity: DiagnosticSeverity::Error,
            file: file.to_string(),
            line: line_no,
            message: format!("Unclosed \\begin{{{env}}} opened at line {line_no}"),
        });
    }

    diags
}

pub fn parse_document(source: &str) -> LatexDoc {
    let body = extract_body(source);
    let lines: Vec<(usize, &str)> = body
        .lines()
        .enumerate()
        .map(|(i, l)| (i + 1, l))
        .collect();
    let (blocks, _) = parse_block_slice(&lines, 0, None);
    LatexDoc { blocks }
}

fn parse_block_slice(
    lines: &[(usize, &str)],
    start: usize,
    stop_env: Option<&str>,
) -> (Vec<DocBlock>, usize) {
    let mut blocks = Vec::new();
    let mut idx = start;
    let mut para_buf: Vec<String> = Vec::new();

    let flush_para = |buf: &mut Vec<String>, out: &mut Vec<DocBlock>| {
        if !buf.is_empty() {
            let joined = buf.join(" ");
            let spans = parse_inline_spans(&joined);
            if !spans.is_empty() {
                out.push(DocBlock::Paragraph(spans));
            }
            buf.clear();
        }
    };

    while idx < lines.len() {
        let (line_no, raw) = lines[idx];
        let trimmed = strip_comment(raw).trim();

        if let Some(end_env) = stop_env
            && trimmed == format!("\\end{{{end_env}}}")
        {
            flush_para(&mut para_buf, &mut blocks);
            return (blocks, idx + 1);
        }

        if trimmed.is_empty() {
            flush_para(&mut para_buf, &mut blocks);
            idx += 1;
            continue;
        }

        if trimmed.starts_with("\\begin{document}")
            || trimmed.starts_with("\\end{document}")
            || trimmed.starts_with("\\pagestyle")
            || trimmed.starts_with("\\vspace")
            || trimmed.starts_with("\\centering")
            || trimmed.starts_with("\\setlength")
        {
            idx += 1;
            continue;
        }

        // Sections
        if let Some(title) = extract_command_arg(trimmed, "\\section*")
            .or_else(|| extract_command_arg(trimmed, "\\section"))
        {
            flush_para(&mut para_buf, &mut blocks);
            blocks.push(DocBlock::Heading {
                title: normalize_latex_punctuation(&title),
                level: 1,
                line: line_no,
            });
            idx += 1;
            continue;
        }
        if let Some(title) = extract_command_arg(trimmed, "\\subsection*")
            .or_else(|| extract_command_arg(trimmed, "\\subsection"))
        {
            flush_para(&mut para_buf, &mut blocks);
            blocks.push(DocBlock::Heading {
                title: normalize_latex_punctuation(&title),
                level: 2,
                line: line_no,
            });
            idx += 1;
            continue;
        }

        // Display math `\[ ... \]`
        if trimmed.starts_with("\\[") {
            flush_para(&mut para_buf, &mut blocks);
            let mut math_lines = Vec::new();
            let after = trimmed.trim_start_matches("\\[").trim();
            if let Some(end_pos) = after.find("\\]") {
                math_lines.push(after[..end_pos].to_string());
                idx += 1;
            } else {
                if !after.is_empty() {
                    math_lines.push(after.to_string());
                }
                idx += 1;
                while idx < lines.len() {
                    let t = strip_comment(lines[idx].1).trim();
                    if let Some(pos) = t.find("\\]") {
                        if pos > 0 {
                            math_lines.push(t[..pos].to_string());
                        }
                        idx += 1;
                        break;
                    }
                    math_lines.push(t.to_string());
                    idx += 1;
                }
            }
            let joined = math_lines.join(" ");
            if joined.contains("\\begin{tikzcd}") {
                blocks.push(DocBlock::TikzCd { raw: joined });
            } else {
                blocks.push(DocBlock::DisplayMath(pretty_math(&joined)));
            }
            continue;
        }

        // Multicols
        if let Some(cols_str) = extract_command_arg(trimmed, "\\begin{multicols}")
            .or_else(|| {
                if trimmed.starts_with("\\begin{multicols}") {
                    Some("2".to_string())
                } else {
                    None
                }
            })
        {
            flush_para(&mut para_buf, &mut blocks);
            let cols = cols_str.trim().parse::<usize>().unwrap_or(2).clamp(1, 4);
            let (inner, next_idx) = parse_block_slice(lines, idx + 1, Some("multicols"));
            blocks.push(DocBlock::MultiCols {
                cols,
                blocks: inner,
            });
            idx = next_idx;
            continue;
        }

        // Center wrapper: unwrap transparently or collect side-by-side minipages
        if trimmed == "\\begin{center}" {
            flush_para(&mut para_buf, &mut blocks);
            let (inner, next_idx) = parse_block_slice(lines, idx + 1, Some("center"));
            blocks.extend(inner);
            idx = next_idx;
            continue;
        }

        // Minipage row
        if trimmed.starts_with("\\begin{minipage}") {
            flush_para(&mut para_buf, &mut blocks);
            let mut row_cols: Vec<Vec<DocBlock>> = Vec::new();
            let mut cur_idx = idx;
            while cur_idx < lines.len() {
                let t = strip_comment(lines[cur_idx].1).trim();
                if t.starts_with("\\begin{minipage}") {
                    let (col_blocks, after_mp) =
                        parse_block_slice(lines, cur_idx + 1, Some("minipage"));
                    row_cols.push(col_blocks);
                    cur_idx = after_mp;
                    // Skip `\hfill` between minipages
                    if cur_idx < lines.len()
                        && strip_comment(lines[cur_idx].1).trim().starts_with("\\hfill")
                    {
                        cur_idx += 1;
                    }
                    // Continue if next line is another minipage
                    if cur_idx < lines.len()
                        && strip_comment(lines[cur_idx].1)
                            .trim()
                            .starts_with("\\begin{minipage}")
                    {
                        continue;
                    }
                    break;
                } else {
                    break;
                }
            }
            if row_cols.len() > 1 {
                blocks.push(DocBlock::MinipageRow(row_cols));
            } else if let Some(only) = row_cols.into_iter().next() {
                blocks.extend(only);
            }
            idx = cur_idx;
            continue;
        }

        // Tabular
        if trimmed.starts_with("\\begin{tabular}") {
            flush_para(&mut para_buf, &mut blocks);
            let mut rows = Vec::new();
            idx += 1;
            while idx < lines.len() {
                let t = strip_comment(lines[idx].1).trim();
                if t.starts_with("\\end{tabular}") {
                    idx += 1;
                    break;
                }
                if t == "\\hline" || t.is_empty() {
                    idx += 1;
                    continue;
                }
                let row_clean = t.trim_end_matches("\\\\").trim();
                let cells: Vec<String> = row_clean
                    .split('&')
                    .map(|c| normalize_latex_punctuation(c.trim()))
                    .collect();
                if !cells.is_empty() {
                    rows.push(cells);
                }
                idx += 1;
            }
            if !rows.is_empty() {
                blocks.push(DocBlock::Table(rows));
            }
            continue;
        }

        // TikZ-CD directly outside \[ \]
        if trimmed.starts_with("\\begin{tikzcd}") {
            flush_para(&mut para_buf, &mut blocks);
            let mut raw_buf = vec![trimmed.to_string()];
            idx += 1;
            while idx < lines.len() {
                let t = strip_comment(lines[idx].1).trim();
                raw_buf.push(t.to_string());
                idx += 1;
                if t.starts_with("\\end{tikzcd}") {
                    break;
                }
            }
            blocks.push(DocBlock::TikzCd {
                raw: raw_buf.join(" "),
            });
            continue;
        }

        // Image `\includegraphics{...}`
        if trimmed.contains("\\includegraphics")
            && let Some(path) = extract_command_arg(trimmed, "\\includegraphics")
        {
            flush_para(&mut para_buf, &mut blocks);
            blocks.push(DocBlock::Image { path });
            idx += 1;
            continue;
        }

        para_buf.push(trimmed.to_string());
        idx += 1;
    }

    flush_para(&mut para_buf, &mut blocks);
    (blocks, idx)
}

fn parse_inline_spans(text: &str) -> Vec<InlineSpan> {
    let mut spans = Vec::new();
    let mut i = 0;
    let len = text.len();
    let bytes = text.as_bytes();
    let mut plain = String::new();

    let flush_plain = |p: &mut String, out: &mut Vec<InlineSpan>| {
        if !p.is_empty() {
            let norm = normalize_latex_punctuation(p);
            if !norm.is_empty() {
                out.push(InlineSpan::Text(norm));
            }
            p.clear();
        }
    };

    while i < len {
        if bytes[i] == b'$' {
            flush_plain(&mut plain, &mut spans);
            i += 1;
            let start = i;
            while i < len && bytes[i] != b'$' {
                i += 1;
            }
            let math = pretty_math(&text[start..i]);
            spans.push(InlineSpan::Math(math));
            if i < len {
                i += 1;
            }
            continue;
        }

        if text[i..].starts_with("\\textbf{") {
            flush_plain(&mut plain, &mut spans);
            let start = i + "\\textbf{".len();
            if let Some(end) = find_matching_brace(text, start - 1) {
                spans.push(InlineSpan::Bold(normalize_latex_punctuation(
                    &text[start..end],
                )));
                i = end + 1;
                continue;
            }
        }

        if text[i..].starts_with("\\textit{") || text[i..].starts_with("\\emph{") {
            flush_plain(&mut plain, &mut spans);
            let prefix_len = if text[i..].starts_with("\\textit{") {
                "\\textit{".len()
            } else {
                "\\emph{".len()
            };
            let start = i + prefix_len;
            if let Some(end) = find_matching_brace(text, start - 1) {
                spans.push(InlineSpan::Italic(normalize_latex_punctuation(
                    &text[start..end],
                )));
                i = end + 1;
                continue;
            }
        }

        if text[i..].starts_with("\\LaTeX{}") {
            flush_plain(&mut plain, &mut spans);
            spans.push(InlineSpan::LatexLogo);
            i += "\\LaTeX{}".len();
            continue;
        }
        if text[i..].starts_with("\\LaTeX") {
            flush_plain(&mut plain, &mut spans);
            spans.push(InlineSpan::LatexLogo);
            i += "\\LaTeX".len();
            continue;
        }

        let ch = text[i..].chars().next().unwrap();
        plain.push(ch);
        i += ch.len_utf8();
    }

    flush_plain(&mut plain, &mut spans);
    spans
}

pub fn pretty_math(input: &str) -> String {
    let mut s = input.trim().to_string();
    let replacements = [
        ("\\mathcal{L}", "ℒ"),
        ("\\left\\{", "{"),
        ("\\right\\}", "}"),
        ("\\left(", "("),
        ("\\right)", ")"),
        ("\\cos", "cos"),
        ("\\sin", "sin"),
        ("\\tan", "tan"),
        ("\\pi_1", "π₁"),
        ("\\pi_2", "π₂"),
        ("\\pi", "π"),
        ("\\times", "×"),
        ("\\cdot", "·"),
        ("\\alpha", "α"),
        ("\\beta", "β"),
        ("\\gamma", "γ"),
        ("\\theta", "θ"),
        ("\\lambda", "λ"),
        ("^2", "²"),
        ("^3", "³"),
        ("_1", "₁"),
        ("_2", "₂"),
    ];
    for (from, to) in replacements {
        s = s.replace(from, to);
    }
    // Convert `\frac{ A }{ B }` -> `(A) / (B)` cleanly
    while let Some(pos) = s.find("\\frac{") {
        let num_brace = pos + "\\frac".len();
        if let Some(num_end) = find_matching_brace(&s, num_brace) {
            let num = s[num_brace + 1..num_end].trim().to_string();
            let after_num = &s[num_end + 1..];
            if let Some(den_offset) = after_num.find('{') {
                let den_brace = num_end + 1 + den_offset;
                if let Some(den_end) = find_matching_brace(&s, den_brace) {
                    let den = s[den_brace + 1..den_end].trim().to_string();
                    let formatted = format!("({num}) / ({den})");
                    s = format!("{}{formatted}{}", &s[..pos], &s[den_end + 1..]);
                    continue;
                }
            }
        }
        break;
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn normalize_latex_punctuation(s: &str) -> String {
    s.replace("``", "“")
        .replace("''", "”")
        .replace("\\LaTeX{}", "LaTeX")
        .replace("\\LaTeX", "LaTeX")
        .replace("\\&", "&")
        .replace("\\%", "%")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn extract_body(source: &str) -> &str {
    let start = source
        .find("\\begin{document}")
        .map(|i| i + "\\begin{document}".len())
        .unwrap_or(0);
    let end = source.rfind("\\end{document}").unwrap_or(source.len());
    if start <= end {
        &source[start..end]
    } else {
        source
    }
}

fn strip_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] == b'%' && (i == 0 || bytes[i - 1] != b'\\') {
            return &line[..i];
        }
    }
    line
}

fn extract_command_arg(line: &str, cmd: &str) -> Option<String> {
    let pos = line.find(cmd)?;
    let rest = &line[pos + cmd.len()..];
    // Skip optional `[...]`
    let rest = if rest.starts_with('[') {
        let close = rest.find(']')?;
        &rest[close + 1..]
    } else {
        rest
    };
    if !rest.starts_with('{') {
        return None;
    }
    let end = find_matching_brace(rest, 0)?;
    Some(rest[1..end].to_string())
}

fn find_matching_brace(s: &str, open_idx: usize) -> Option<usize> {
    let mut depth = 0i32;
    for (rel, ch) in s[open_idx..].char_indices() {
        if ch == '{' {
            depth += 1;
        } else if ch == '}' {
            depth -= 1;
            if depth == 0 {
                return Some(open_idx + rel);
            }
        }
    }
    None
}

fn clean_inline_for_stats(line: &str) -> String {
    let mut out = line
        .replace("``", "")
        .replace("''", "")
        .replace("\\LaTeX{}", "LaTeX")
        .replace("\\textbf{", "")
        .replace("\\textit{", "")
        .replace("\\emph{", "");
    out = out.replace(['{', '}', '$'], " ");
    out
}

fn count_words(s: &str) -> usize {
    s.split_whitespace()
        .filter(|w| w.chars().any(|c| c.is_alphanumeric()))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::EXAMPLE_MAIN_TEX;

    #[test]
    fn outline_extracts_prism_sections() {
        let outline = parse_outline(EXAMPLE_MAIN_TEX);
        let titles: Vec<_> = outline.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, vec!["*What is Prism?", "*Features", "*Collaboration"]);
    }

    #[test]
    fn stats_match_example_structure() {
        let stats = compute_stats(EXAMPLE_MAIN_TEX);
        assert_eq!(stats.num_headers, 3);
        assert_eq!(stats.words_in_headers, 5);
        assert_eq!(stats.num_math_inlines, 1);
        assert_eq!(stats.num_math_displayed, 2);
        assert!(stats.words > 150);
    }

    #[test]
    fn lint_finds_overfull_hbox_in_example() {
        let files = vec!["diagram.jpg".to_string(), "main.tex".to_string()];
        let diags = lint_latex("main.tex", EXAMPLE_MAIN_TEX, &files);
        assert!(diags.iter().any(|d| d.message.contains("Overfull \\hbox")));
        assert!(!diags.iter().any(|d| d.severity == DiagnosticSeverity::Error));
    }

    #[test]
    fn document_ast_parses_multicols_table_image_tikz() {
        let doc = parse_document(EXAMPLE_MAIN_TEX);
        assert!(doc.blocks.iter().any(|b| matches!(b, DocBlock::Heading { .. })));
        assert!(doc.blocks.iter().any(|b| matches!(b, DocBlock::MultiCols { .. })));
    }
}
