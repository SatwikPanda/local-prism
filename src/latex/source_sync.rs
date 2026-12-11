use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewEditTarget {
    pub range: Range<usize>,
    pub original_latex: String,
    pub editable_plain: String,
}

struct MapBuilder {
    plain: String,
    spans: Vec<(usize, usize)>,
    pending_space: Option<(usize, usize)>,
}

impl MapBuilder {
    fn new(cap: usize) -> Self {
        Self {
            plain: String::with_capacity(cap),
            spans: Vec::with_capacity(cap),
            pending_space: None,
        }
    }

    fn push_space(&mut self, src_start: usize, src_end: usize) {
        if self.plain.is_empty() {
            return;
        }
        match &mut self.pending_space {
            Some((_, end)) => *end = (*end).max(src_end),
            None => self.pending_space = Some((src_start, src_end)),
        }
    }

    fn push_explicit_space(&mut self, src_start: usize, src_end: usize) {
        if let Some((sp_start, sp_end)) = self.pending_space.take()
            && !self.plain.is_empty()
        {
            self.plain.push(' ');
            self.spans.push((sp_start, sp_end));
        }
        self.plain.push(' ');
        self.spans.push((src_start, src_end));
    }

    fn push_char(&mut self, ch: char, src_start: usize, src_end: usize) {
        if ch.is_whitespace() {
            self.push_space(src_start, src_end);
            return;
        }
        if let Some((sp_start, sp_end)) = self.pending_space.take()
            && !self.plain.is_empty()
        {
            self.plain.push(' ');
            self.spans.push((sp_start, sp_end));
        }
        let before = self.plain.len();
        self.plain.push(ch);
        let after = self.plain.len();
        for _ in before..after {
            self.spans.push((src_start, src_end));
        }
    }

    fn push_str_with_span(&mut self, s: &str, src_start: usize, src_end: usize) {
        for ch in s.chars() {
            self.push_char(ch, src_start, src_end);
        }
    }

    fn finish(self) -> (String, Vec<(usize, usize)>) {
        debug_assert_eq!(self.plain.len(), self.spans.len());
        (self.plain, self.spans)
    }
}

fn find_matching_brace(s: &str, open_idx: usize) -> Option<usize> {
    let mut depth = 0i32;
    let mut escaped = false;
    for (rel, ch) in s[open_idx..].char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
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

fn find_matching_bracket(s: &str, open_idx: usize) -> Option<usize> {
    let mut depth = 0i32;
    let mut escaped = false;
    for (rel, ch) in s[open_idx..].char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '[' {
            depth += 1;
        } else if ch == ']' {
            depth -= 1;
            if depth == 0 {
                return Some(open_idx + rel);
            }
        }
    }
    None
}

fn skip_ws(s: &str, mut i: usize) -> usize {
    let bytes = s.as_bytes();
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

fn skip_optional_bracket(s: &str, i: usize) -> usize {
    let ws = skip_ws(s, i);
    if ws < s.len()
        && s.as_bytes()[ws] == b'['
        && let Some(end) = find_matching_bracket(s, ws)
    {
        return end + 1;
    }
    i
}

fn skip_braced_arg(s: &str, i: usize) -> Option<usize> {
    let ws = skip_ws(s, i);
    if ws < s.len()
        && s.as_bytes()[ws] == b'{'
        && let Some(end) = find_matching_brace(s, ws)
    {
        return Some(end + 1);
    }
    None
}

fn is_unwrap_command(cmd: &str) -> bool {
    matches!(
        cmd,
        "textbf"
            | "textit"
            | "emph"
            | "underline"
            | "texttt"
            | "textsc"
            | "textsf"
            | "textrm"
            | "textsl"
            | "textnormal"
            | "textsuperscript"
            | "textsubscript"
            | "bf"
            | "it"
            | "em"
            | "tt"
            | "sc"
            | "section"
            | "subsection"
            | "subsubsection"
            | "chapter"
            | "paragraph"
            | "subparagraph"
            | "caption"
            | "title"
            | "author"
            | "date"
            | "sout"
            | "mbox"
    )
}

fn is_block_boundary_command(cmd: &str) -> bool {
    matches!(
        cmd,
        "section"
            | "subsection"
            | "subsubsection"
            | "chapter"
            | "paragraph"
            | "subparagraph"
            | "caption"
            | "title"
            | "author"
            | "date"
    )
}

fn is_skip_no_arg_command(cmd: &str) -> bool {
    matches!(
        cmd,
        "centering"
            | "noindent"
            | "maketitle"
            | "hline"
            | "toprule"
            | "midrule"
            | "bottomrule"
            | "clearpage"
            | "newpage"
            | "pagebreak"
            | "raggedright"
            | "raggedleft"
            | "par"
            | "medskip"
            | "bigskip"
            | "smallskip"
            | "hfill"
            | "vfill"
            | "normalfont"
            | "bfseries"
            | "itshape"
            | "slshape"
            | "scshape"
            | "mdseries"
            | "upshape"
            | "rmfamily"
            | "sffamily"
            | "ttfamily"
            | "Huge"
            | "huge"
            | "LARGE"
            | "Large"
            | "large"
            | "normalsize"
            | "small"
            | "footnotesize"
            | "scriptsize"
            | "tiny"
            | "qedhere"
            | "tableofcontents"
            | "listoffigures"
            | "listoftables"
    )
}

fn is_skip_one_arg_command(cmd: &str) -> bool {
    matches!(
        cmd,
        "usepackage"
            | "documentclass"
            | "vspace"
            | "hspace"
            | "label"
            | "includegraphics"
            | "pagestyle"
            | "thispagestyle"
            | "bibliographystyle"
            | "bibliography"
            | "geometry"
            | "hypersetup"
            | "pagenumbering"
            | "ref"
            | "eqref"
            | "pageref"
            | "cite"
            | "citep"
            | "citet"
            | "autoref"
            | "nameref"
            | "input"
            | "include"
            | "lstset"
            | "setlist"
    )
}

fn is_skip_two_arg_command(cmd: &str) -> bool {
    matches!(cmd, "setlength" | "setcounter" | "addtocounter" | "definecolor")
}

/// Scans a slice of LaTeX source (`source[base_offset..]`) and appends visible characters
/// with exact source byte spans into `out`.
fn map_latex_slice(slice: &str, base_offset: usize, out: &mut MapBuilder) {
    let bytes = slice.as_bytes();
    let len = slice.len();
    let mut i = 0usize;

    while i < len {
        let b = bytes[i];

        // `%` comment (unescaped)
        if b == b'%' {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }

        // Collapse whitespace
        if b.is_ascii_whitespace() {
            let start = i;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            out.push_space(base_offset + start, base_offset + i);
            continue;
        }

        // Non-breaking space `~`
        if b == b'~' {
            out.push_space(base_offset + i, base_offset + i + 1);
            i += 1;
            continue;
        }

        // Table cell separator `&`
        if b == b'&' {
            out.push_space(base_offset + i, base_offset + i + 1);
            i += 1;
            continue;
        }

        // Typography: `` -> ", '' -> ", --- -> —, -- -> –
        if slice[i..].starts_with("``") {
            out.push_char('"', base_offset + i, base_offset + i + 2);
            i += 2;
            continue;
        }
        if slice[i..].starts_with("''") {
            out.push_char('"', base_offset + i, base_offset + i + 2);
            i += 2;
            continue;
        }
        if slice[i..].starts_with("---") {
            out.push_char('—', base_offset + i, base_offset + i + 3);
            i += 3;
            continue;
        }
        if slice[i..].starts_with("--") {
            out.push_char('–', base_offset + i, base_offset + i + 2);
            i += 2;
            continue;
        }

        // Brace delimiters for grouping (not emitted as visible characters)
        if b == b'{' || b == b'}' {
            i += 1;
            continue;
        }

        // Inline math delimiters `$`
        if b == b'$' {
            i += 1;
            continue;
        }

        // Backslash commands & escapes
        if b == b'\\' && i + 1 < len {
            let next_b = bytes[i + 1];

            // Line break `\\` with optional `[...]`
            if next_b == b'\\' {
                let start = i;
                i += 2;
                let after_opt = skip_optional_bracket(slice, i);
                i = after_opt;
                out.push_space(base_offset + start, base_offset + i);
                continue;
            }

            // Escaped punctuation
            if matches!(next_b, b'%' | b'&' | b'_' | b'$' | b'#' | b'{' | b'}') {
                out.push_char(next_b as char, base_offset + i, base_offset + i + 2);
                i += 2;
                continue;
            }

            // Escaped spacing
            if next_b == b' ' {
                out.push_explicit_space(base_offset + i, base_offset + i + 2);
                i += 2;
                continue;
            }
            if matches!(next_b, b',' | b';' | b':') {
                out.push_space(base_offset + i, base_offset + i + 2);
                i += 2;
                continue;
            }

            // Ignored micro-commands `\!`, `\-`, `\(`, `\)`, `\[`, `\]`
            if matches!(next_b, b'!' | b'-' | b'(' | b')' | b'[' | b']') {
                i += 2;
                continue;
            }

            if next_b.is_ascii_alphabetic() {
                let cmd_start = i;
                let mut cmd_end = i + 1;
                while cmd_end < len && bytes[cmd_end].is_ascii_alphabetic() {
                    cmd_end += 1;
                }
                let cmd = &slice[i + 1..cmd_end];
                let mut after_cmd = cmd_end;
                if after_cmd < len && bytes[after_cmd] == b'*' {
                    after_cmd += 1;
                }

                if cmd == "LaTeX" {
                    let mut end = after_cmd;
                    if slice[end..].starts_with("{}") {
                        end += 2;
                    }
                    out.push_str_with_span("LaTeX", base_offset + cmd_start, base_offset + end);
                    i = end;
                    continue;
                }

                if cmd == "TeX" {
                    let mut end = after_cmd;
                    if slice[end..].starts_with("{}") {
                        end += 2;
                    }
                    out.push_str_with_span("TeX", base_offset + cmd_start, base_offset + end);
                    i = end;
                    continue;
                }

                if matches!(cmd, "ldots" | "dots") {
                    let mut end = after_cmd;
                    if slice[end..].starts_with("{}") {
                        end += 2;
                    }
                    out.push_char('…', base_offset + cmd_start, base_offset + end);
                    i = end;
                    continue;
                }

                if cmd == "textbackslash" {
                    let mut end = after_cmd;
                    if slice[end..].starts_with("{}") {
                        end += 2;
                    }
                    out.push_char('\\', base_offset + cmd_start, base_offset + end);
                    i = end;
                    continue;
                }

                if cmd == "item" {
                    let after_opt = skip_optional_bracket(slice, after_cmd);
                    out.push_space(base_offset + cmd_start, base_offset + after_opt);
                    i = after_opt;
                    continue;
                }

                if cmd == "begin" {
                    let env_start = skip_ws(slice, after_cmd);
                    if env_start < len
                        && bytes[env_start] == b'{'
                        && let Some(env_end) = find_matching_brace(slice, env_start)
                    {
                        let env_name = slice[env_start + 1..env_end].trim();
                        let mut cur = env_end + 1;
                        if matches!(
                            env_name,
                            "figure" | "table" | "itemize" | "enumerate" | "theorem" | "lemma"
                                | "definition" | "proposition" | "corollary" | "remark"
                                | "proof" | "example" | "tabular" | "minipage" | "lstlisting"
                        ) {
                            cur = skip_optional_bracket(slice, cur);
                        }
                        if matches!(env_name, "tabular" | "minipage" | "multicols")
                            && let Some(next_pos) = skip_braced_arg(slice, cur)
                        {
                            cur = next_pos;
                        }
                        if matches!(env_name, "tikzcd") {
                            if let Some(rel_end) = slice[cur..].find("\\end{tikzcd}") {
                                cur += rel_end + "\\end{tikzcd}".len();
                            }
                        }
                        out.push_space(base_offset + cmd_start, base_offset + cur);
                        i = cur;
                        continue;
                    }
                }

                if cmd == "end" {
                    if let Some(after_env) = skip_braced_arg(slice, after_cmd) {
                        out.push_space(base_offset + cmd_start, base_offset + after_env);
                        i = after_env;
                        continue;
                    }
                }

                if cmd == "href" {
                    let cur = skip_optional_bracket(slice, after_cmd);
                    if let Some(after_url) = skip_braced_arg(slice, cur) {
                        let label_ws = skip_ws(slice, after_url);
                        if label_ws < len
                            && bytes[label_ws] == b'{'
                            && let Some(label_end) = find_matching_brace(slice, label_ws)
                        {
                            map_latex_slice(
                                &slice[label_ws + 1..label_end],
                                base_offset + label_ws + 1,
                                out,
                            );
                            i = label_end + 1;
                            continue;
                        }
                        i = after_url;
                        continue;
                    }
                }

                if is_unwrap_command(cmd) {
                    let cur = skip_optional_bracket(slice, after_cmd);
                    let arg_ws = skip_ws(slice, cur);
                    if arg_ws < len
                        && bytes[arg_ws] == b'{'
                        && let Some(arg_end) = find_matching_brace(slice, arg_ws)
                    {
                        if is_block_boundary_command(cmd) {
                            out.push_space(base_offset + cmd_start, base_offset + arg_ws + 1);
                        }
                        map_latex_slice(
                            &slice[arg_ws + 1..arg_end],
                            base_offset + arg_ws + 1,
                            out,
                        );
                        if is_block_boundary_command(cmd) {
                            out.push_space(base_offset + arg_end, base_offset + arg_end + 1);
                        }
                        i = arg_end + 1;
                        continue;
                    }
                }

                if is_skip_two_arg_command(cmd) {
                    let mut cur = skip_optional_bracket(slice, after_cmd);
                    if let Some(after_1) = skip_braced_arg(slice, cur) {
                        cur = after_1;
                        if let Some(after_2) = skip_braced_arg(slice, cur) {
                            cur = after_2;
                        }
                    }
                    i = cur;
                    continue;
                }

                if is_skip_one_arg_command(cmd) {
                    let mut cur = skip_optional_bracket(slice, after_cmd);
                    if let Some(after_1) = skip_braced_arg(slice, cur) {
                        cur = after_1;
                    }
                    i = cur;
                    continue;
                }

                if matches!(cmd, "newcommand" | "renewcommand" | "providecommand") {
                    let mut cur = after_cmd;
                    if let Some(a1) = skip_braced_arg(slice, cur) {
                        cur = skip_optional_bracket(slice, a1);
                        if let Some(a2) = skip_braced_arg(slice, cur) {
                            cur = a2;
                        }
                    }
                    i = cur;
                    continue;
                }

                if is_skip_no_arg_command(cmd) {
                    i = after_cmd;
                    continue;
                }

                // Other unknown command (e.g. \alpha, \foo): skip command name
                i = after_cmd;
                continue;
            }
        }

        // Normal visible character
        let ch = slice[i..].chars().next().unwrap();
        let ch_len = ch.len_utf8();
        out.push_char(ch, base_offset + i, base_offset + i + ch_len);
        i += ch_len;
    }
}

fn find_preamble_command_arg_range(preamble: &str, cmd: &str) -> Option<(usize, usize)> {
    let mut search_from = 0usize;
    while let Some(rel) = preamble[search_from..].find(cmd) {
        let pos = search_from + rel;
        // Skip if on a commented line
        let line_start = preamble[..pos].rfind('\n').map(|p| p + 1).unwrap_or(0);
        if let Some(pct_rel) = preamble[line_start..pos].find('%') {
            let pct_abs = line_start + pct_rel;
            if pct_abs == line_start || preamble.as_bytes()[pct_abs - 1] != b'\\' {
                search_from = pos + cmd.len();
                continue;
            }
        }
        let after_cmd = pos + cmd.len();
        if preamble[after_cmd..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
        {
            search_from = after_cmd;
            continue;
        }
        let cur = skip_optional_bracket(preamble, after_cmd);
        let brace_pos = skip_ws(preamble, cur);
        if brace_pos < preamble.len()
            && preamble.as_bytes()[brace_pos] == b'{'
            && let Some(end) = find_matching_brace(preamble, brace_pos)
        {
            return Some((brace_pos + 1, end));
        }
        search_from = after_cmd;
    }
    None
}

/// Builds a linear plain-text projection of `source` together with per-byte `(src_start, src_end)`
/// spans mapping every byte of the emitted plain text back to its exact byte range in `source`.
pub fn build_source_text_map(source: &str) -> (String, Vec<(usize, usize)>) {
    let mut builder = MapBuilder::new(source.len());
    if let Some(doc_begin) = source.find("\\begin{document}") {
        let preamble = &source[..doc_begin];
        for (idx, cmd) in ["\\title", "\\author", "\\date"].iter().enumerate() {
            if let Some((a, b)) = find_preamble_command_arg_range(preamble, cmd) {
                if idx > 0 {
                    builder.push_space(a, a);
                }
                map_latex_slice(&source[a..b], a, &mut builder);
                builder.push_space(b, b);
            }
        }
        let body_start = doc_begin + "\\begin{document}".len();
        let body_end = source.rfind("\\end{document}").unwrap_or(source.len());
        if body_start <= body_end {
            map_latex_slice(&source[body_start..body_end], body_start, &mut builder);
        } else {
            map_latex_slice(source, 0, &mut builder);
        }
    } else {
        map_latex_slice(source, 0, &mut builder);
    }
    builder.finish()
}

fn normalize_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for word in s.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

fn normalize_ws_preserve_edges(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_ws = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !in_ws {
                out.push(' ');
                in_ws = true;
            }
        } else {
            out.push(ch);
            in_ws = false;
        }
    }
    out
}

fn normalize_quotes(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '“' | '”' => '"',
            '‘' | '’' => '\'',
            _ => c,
        })
        .collect()
}

/// Strips a leading generated section number such as `"1.2  Introduction"` -> `"Introduction"`.
fn strip_leading_section_number(s: &str) -> Option<&str> {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let mut saw_digit = false;
    while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
        if bytes[i].is_ascii_digit() {
            saw_digit = true;
        }
        i += 1;
    }
    if !saw_digit || i == 0 || i >= bytes.len() || !bytes[i].is_ascii_whitespace() {
        return None;
    }
    let rest = s[i..].trim_start();
    if rest.is_empty() { None } else { Some(rest) }
}

fn common_suffix_chars(haystack: &str, needle: &str) -> usize {
    haystack
        .chars()
        .rev()
        .zip(needle.chars().rev())
        .take_while(|(a, b)| a == b)
        .count()
}

fn common_prefix_chars(haystack: &str, needle: &str) -> usize {
    haystack
        .chars()
        .zip(needle.chars())
        .take_while(|(a, b)| a == b)
        .count()
}

fn find_all_occurrences(haystack: &str, needle: &str) -> Vec<(usize, usize)> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos <= haystack.len() - needle.len() {
        if let Some(rel) = haystack[pos..].find(needle) {
            let start = pos + rel;
            let end = start + needle.len();
            out.push((start, end));
            let step = haystack[start..].chars().next().map_or(1, char::len_utf8);
            pos = start + step;
        } else {
            break;
        }
    }
    out
}

fn find_occurrences_with_variants(plain: &str, query: &str) -> Vec<(usize, usize)> {
    let exact = find_all_occurrences(plain, query);
    if !exact.is_empty() {
        return exact;
    }

    if let Some(stripped) = strip_leading_section_number(query) {
        let m = find_all_occurrences(plain, stripped);
        if !m.is_empty() {
            return m;
        }
    }

    let q_quotes = normalize_quotes(query);
    if q_quotes != query {
        let m = find_all_occurrences(plain, &q_quotes);
        if !m.is_empty() {
            return m;
        }
    }

    // ASCII case-insensitive fallback (`to_ascii_lowercase` preserves UTF-8 byte offsets 1:1)
    let plain_lower = plain.to_ascii_lowercase();
    let mut candidates = vec![q_quotes.to_ascii_lowercase()];
    if let Some(stripped) = strip_leading_section_number(&q_quotes) {
        candidates.push(stripped.to_ascii_lowercase());
    }
    for cand in candidates {
        let m = find_all_occurrences(&plain_lower, &cand);
        if !m.is_empty() {
            return m;
        }
    }

    Vec::new()
}

/// Counts `(unmatched_open_brace_positions, unmatched_close_count)` in `latex`,
/// ignoring escaped `\{` and `\}`.
fn analyze_braces(latex: &str) -> (Vec<usize>, usize) {
    let mut open_stack: Vec<usize> = Vec::new();
    let mut unmatched_close = 0usize;
    let mut escaped = false;

    for (idx, ch) in latex.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '{' {
            open_stack.push(idx);
        } else if ch == '}' {
            if open_stack.pop().is_none() {
                unmatched_close += 1;
            }
        }
    }
    (open_stack, unmatched_close)
}

/// Resolves a rendered preview selection back to an editable byte range in `source`.
pub fn find_editable_latex_range(
    source: &str,
    selected_text: &str,
    context_before: &str,
    context_after: &str,
    occurrence_hint: usize,
) -> Option<PreviewEditTarget> {
    let norm_sel = normalize_ws(selected_text);
    if norm_sel.is_empty() {
        return None;
    }
    let norm_before = normalize_quotes(&normalize_ws_preserve_edges(context_before));
    let norm_after = normalize_quotes(&normalize_ws_preserve_edges(context_after));

    let (plain, spans) = build_source_text_map(source);
    if plain.is_empty() || spans.len() != plain.len() {
        return None;
    }

    let occurrences = {
        let trimmed_sel = selected_text.trim();
        let exact_preserving_spaces = if !trimmed_sel.is_empty() && trimmed_sel != norm_sel {
            find_occurrences_with_variants(&plain, trimmed_sel)
        } else {
            Vec::new()
        };
        if !exact_preserving_spaces.is_empty() {
            exact_preserving_spaces
        } else {
            find_occurrences_with_variants(&plain, &norm_sel)
        }
    };
    if occurrences.is_empty() {
        return None;
    }

    let want_leading_space = selected_text.starts_with(char::is_whitespace);
    let want_trailing_space = selected_text.ends_with(char::is_whitespace);

    let mut best_idx = 0usize;
    let mut best_score = isize::MIN;
    for (occ_idx, &(p_start, p_end)) in occurrences.iter().enumerate() {
        let mut before_score = common_suffix_chars(&plain[..p_start], &norm_before) * 4;
        if before_score == 0 && !norm_before.trim_end().is_empty() {
            before_score =
                common_suffix_chars(plain[..p_start].trim_end(), norm_before.trim_end()) * 4;
        }
        let mut after_score = common_prefix_chars(&plain[p_end..], &norm_after) * 4;
        if after_score == 0 && !norm_after.trim_start().is_empty() {
            after_score =
                common_prefix_chars(plain[p_end..].trim_start(), norm_after.trim_start()) * 4;
        }
        let dist_penalty = occ_idx.abs_diff(occurrence_hint) as isize;
        let score = (before_score + after_score) as isize - dist_penalty;
        if score > best_score {
            best_score = score;
            best_idx = occ_idx;
        }
    }

    let (mut p_start, mut p_end) = occurrences[best_idx];
    while p_start < p_end {
        let ch = plain[p_start..].chars().next()?;
        if ch.is_whitespace() {
            p_start += ch.len_utf8();
        } else {
            break;
        }
    }
    while p_end > p_start {
        let ch = plain[..p_end].chars().next_back()?;
        if ch.is_whitespace() {
            p_end -= ch.len_utf8();
        } else {
            break;
        }
    }
    if p_start >= p_end {
        return None;
    }

    if want_leading_space && p_start > 0 && plain.as_bytes()[p_start - 1] == b' ' {
        let (sp_s, sp_e) = spans[p_start - 1];
        if sp_s < sp_e
            && source
                .get(sp_s..sp_e)
                .is_some_and(|s| s.chars().all(|c| c == ' ' || c == '\t') || s == "\\ ")
        {
            p_start -= 1;
        }
    }
    if want_trailing_space && p_end < plain.len() && plain.as_bytes()[p_end] == b' ' {
        let (sp_s, sp_e) = spans[p_end];
        if sp_s < sp_e
            && source
                .get(sp_s..sp_e)
                .is_some_and(|s| s.chars().all(|c| c == ' ' || c == '\t') || s == "\\ ")
        {
            p_end += 1;
        }
    }

    let src_start = spans.get(p_start)?.0;
    let mut src_end = spans.get(p_end - 1)?.1;
    if src_start >= src_end || src_end > source.len() {
        return None;
    }

    // Brace-boundary adjustment: if selection has unmatched `{` and the character immediately at
    // `src_end` is `}`, include that closing `}` to restore balance.
    let (mut open_stack, mut unmatched_close) = analyze_braces(&source[src_start..src_end]);
    while !open_stack.is_empty()
        && unmatched_close == 0
        && source[src_end..].starts_with('}')
    {
        src_end += 1;
        let next = analyze_braces(&source[src_start..src_end]);
        open_stack = next.0;
        unmatched_close = next.1;
    }

    let original_latex = source[src_start..src_end].to_string();
    let editable_plain = plain[p_start..p_end].to_string();

    Some(PreviewEditTarget {
        range: src_start..src_end,
        original_latex,
        editable_plain,
    })
}

/// Extracts the command+brace prefix immediately preceding an unmatched `{` at `brace_idx`.
fn opening_command_prefix(latex: &str, brace_idx: usize) -> &str {
    let bytes = latex.as_bytes();
    let mut start = brace_idx;
    while start > 0 && bytes[start - 1].is_ascii_whitespace() {
        start -= 1;
    }
    if start > 0 && bytes[start - 1] == b'*' {
        start -= 1;
    }
    let mut cmd_pos = start;
    while cmd_pos > 0 && bytes[cmd_pos - 1].is_ascii_alphabetic() {
        cmd_pos -= 1;
    }
    if cmd_pos > 0 && bytes[cmd_pos - 1] == b'\\' {
        start = cmd_pos - 1;
    } else {
        start = brace_idx;
    }
    &latex[start..=brace_idx]
}

fn encode_extra_spaces_for_latex(text: &str) -> String {
    if !text.contains("  ") {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() + 8);
    let mut prev_was_space = false;
    for ch in text.chars() {
        if ch == ' ' {
            if prev_was_space {
                out.push_str("\\ ");
            } else {
                out.push(' ');
                prev_was_space = true;
            }
        } else {
            out.push(ch);
            prev_was_space = false;
        }
    }
    out
}

/// If `latex` (after optional leading ASCII spaces) consists solely of a single `\cmd{...}`
/// wrapper (optionally with a `*` or `[...]` argument) spanning to the end of `latex`,
/// returns `(leading_ws, open_prefix, inner, "}")`.
fn peel_outer_command_wrapper(latex: &str) -> Option<(&str, &str, &str, &str)> {
    let trimmed_start = latex.trim_start_matches(' ');
    let leading_ws = &latex[..latex.len() - trimmed_start.len()];
    if !trimmed_start.starts_with('\\') {
        return None;
    }
    let bytes = trimmed_start.as_bytes();
    let mut i = 1usize;
    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
        i += 1;
    }
    if i == 1 {
        return None;
    }
    if i < bytes.len() && bytes[i] == b'*' {
        i += 1;
    }
    let mut brace_idx = skip_optional_bracket(trimmed_start, i);
    brace_idx = skip_ws(trimmed_start, brace_idx);
    if brace_idx < trimmed_start.len()
        && bytes[brace_idx] == b'{'
        && let Some(close_idx) = find_matching_brace(trimmed_start, brace_idx)
        && close_idx == trimmed_start.len() - 1
    {
        let open_prefix = &trimmed_start[..=brace_idx];
        let inner = &trimmed_start[brace_idx + 1..close_idx];
        return Some((leading_ws, open_prefix, inner, "}"));
    }
    None
}

/// Builds a brace-balanced LaTeX replacement string for `original_latex` from `new_plain`.
pub fn build_safe_latex_replacement(original_latex: &str, new_plain: &str) -> String {
    let (open_stack, unmatched_close) = analyze_braces(original_latex);
    if open_stack.is_empty() && unmatched_close == 0 {
        if let Some((orig_ws, open_prefix, _inner, close_suffix)) =
            peel_outer_command_wrapper(original_latex)
            && !orig_ws.is_empty()
        {
            let new_trimmed = new_plain.trim_start_matches(' ');
            let new_leading = &new_plain[..new_plain.len() - new_trimmed.len()];
            let (inner_head, new_trailing) = {
                let t = new_trimmed.trim_end_matches(' ');
                (t, &new_trimmed[t.len()..])
            };
            return format!(
                "{}{}{}{}{}",
                encode_extra_spaces_for_latex(new_leading),
                open_prefix,
                encode_extra_spaces_for_latex(inner_head),
                close_suffix,
                encode_extra_spaces_for_latex(new_trailing),
            );
        }
        return encode_extra_spaces_for_latex(new_plain);
    }

    let mut rest = new_plain;
    let leading_ws = if !open_stack.is_empty() {
        let len = rest.len() - rest.trim_start_matches(' ').len();
        let (ws, tail) = rest.split_at(len);
        rest = tail;
        ws
    } else {
        ""
    };
    let trailing_ws = if unmatched_close > 0 {
        let trimmed_len = rest.trim_end_matches(' ').len();
        let (head, ws) = rest.split_at(trimmed_len);
        rest = head;
        ws
    } else {
        ""
    };

    let mut out = String::with_capacity(new_plain.len() + open_stack.len() * 12 + unmatched_close + 8);
    out.push_str(&encode_extra_spaces_for_latex(leading_ws));
    for &open_idx in &open_stack {
        out.push_str(opening_command_prefix(original_latex, open_idx));
    }
    out.push_str(&encode_extra_spaces_for_latex(rest));
    for _ in 0..unmatched_close {
        out.push('}');
    }
    out.push_str(&encode_extra_spaces_for_latex(trailing_ws));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_paragraph_edit_maps_exact_bytes() {
        let src = "\\documentclass{article}\n\\begin{document}\nHello local Prism world.\n\\end{document}";
        let target = find_editable_latex_range(src, "local Prism", "Hello ", " world.", 0)
            .expect("should match plain paragraph");
        assert_eq!(&src[target.range.clone()], "local Prism");
        assert_eq!(target.original_latex, "local Prism");
        assert_eq!(target.editable_plain, "local Prism");
    }

    #[test]
    fn inner_textbf_and_textit_edit_preserves_markup_wrapper() {
        let src = "\\begin{document}\nHello \\textbf{Prism} and \\textit{LaTeX} users.\n\\end{document}";
        let t_bold = find_editable_latex_range(src, "Prism", "Hello ", " and", 0)
            .expect("should match inside textbf");
        assert_eq!(&src[t_bold.range.clone()], "Prism");
        assert_eq!(
            build_safe_latex_replacement(&t_bold.original_latex, "Atlas"),
            "Atlas"
        );

        let t_italic = find_editable_latex_range(src, "LaTeX", "and ", " users", 0)
            .expect("should match inside textit");
        assert_eq!(&src[t_italic.range.clone()], "LaTeX");
    }

    #[test]
    fn section_heading_matches_with_and_without_number_prefix() {
        let src = "\\begin{document}\n\\section{Introduction}\nBody text.\n\\end{document}";
        let t1 = find_editable_latex_range(src, "Introduction", "", " Body", 0)
            .expect("should match section title directly");
        assert_eq!(&src[t1.range.clone()], "Introduction");

        let t2 = find_editable_latex_range(src, "1  Introduction", "", " Body", 0)
            .expect("should match section title with generated prefix");
        assert_eq!(&src[t2.range.clone()], "Introduction");
        assert_eq!(t2.editable_plain, "Introduction");

        let t3 = find_editable_latex_range(src, "1.2  Introduction", "", "", 0)
            .expect("should match multi-level number prefix");
        assert_eq!(&src[t3.range.clone()], "Introduction");
    }

    #[test]
    fn preamble_title_and_author_are_editable() {
        let src = "\\documentclass{article}\n\\title{Local Paper}\n\\author{Satwik}\n\\begin{document}\n\\maketitle\nHello.\n\\end{document}";
        let t = find_editable_latex_range(src, "Local Paper", "", " Satwik", 0)
            .expect("should match preamble title");
        assert_eq!(&src[t.range.clone()], "Local Paper");

        let a = find_editable_latex_range(src, "Satwik", "Local Paper ", " Hello", 0)
            .expect("should match preamble author");
        assert_eq!(&src[a.range.clone()], "Satwik");
    }

    #[test]
    fn href_skips_url_and_maps_label() {
        let src = "\\begin{document}\nVisit \\href{https://example.com}{our website} today.\n\\end{document}";
        let t = find_editable_latex_range(src, "our website", "Visit ", " today.", 0)
            .expect("should match href label");
        assert_eq!(&src[t.range.clone()], "our website");
    }

    #[test]
    fn multiline_wrapped_paragraph_matches_normalized_selection() {
        let src = "\\begin{document}\nThis is a long\nwrapped paragraph\nacross lines.\n\\end{document}";
        let t = find_editable_latex_range(
            src,
            "long wrapped paragraph",
            "This is a ",
            " across lines.",
            0,
        )
        .expect("should match across newlines");
        assert_eq!(&src[t.range.clone()], "long\nwrapped paragraph");
        assert_eq!(t.editable_plain, "long wrapped paragraph");
    }

    #[test]
    fn duplicate_words_disambiguated_by_context_and_occurrence_hint() {
        let src = "\\begin{document}\nFirst alpha one. Second alpha two. Third alpha three.\n\\end{document}";
        let t_ctx = find_editable_latex_range(src, "alpha", "Second ", " two.", 0)
            .expect("should pick second alpha by context");
        assert_eq!(&src[t_ctx.range.clone()], "alpha");
        let second_pos = src.find("Second alpha").unwrap() + "Second ".len();
        assert_eq!(t_ctx.range.start, second_pos);

        let t_hint = find_editable_latex_range(src, "alpha", "", "", 2)
            .expect("should pick third alpha by occurrence hint");
        let third_pos = src.find("Third alpha").unwrap() + "Third ".len();
        assert_eq!(t_hint.range.start, third_pos);
    }

    #[test]
    fn brace_crossing_selection_produces_balanced_replacement() {
        let src = "\\begin{document}\n\\textbf{Prism}, a local editor.\n\\end{document}";
        let t = find_editable_latex_range(src, "Prism, a local", "", " editor.", 0)
            .expect("should match across closing brace");
        assert_eq!(&src[t.range.clone()], "Prism}, a local");

        let repl = build_safe_latex_replacement(&t.original_latex, "Atlas, a fast");
        assert_eq!(repl, "Atlas, a fast}");
        let mut updated = src.to_string();
        updated.replace_range(t.range, &repl);
        assert_eq!(
            updated,
            "\\begin{document}\n\\textbf{Atlas, a fast} editor.\n\\end{document}"
        );

        let open_prefix_repl = build_safe_latex_replacement("\\textbf{Prism", "Atlas");
        assert_eq!(open_prefix_repl, "\\textbf{Atlas");
    }

    #[test]
    fn non_editable_generated_text_returns_none() {
        let src = "\\begin{document}\n\\section{Intro}\nHello world.\n\\end{document}";
        assert!(find_editable_latex_range(src, "Page 1 of 2", "", "", 0).is_none());
        assert!(find_editable_latex_range(src, "Figure 1:", "", "", 0).is_none());
        assert!(find_editable_latex_range(src, "   ", "", "", 0).is_none());
    }

    #[test]
    fn leading_and_trailing_spaces_are_preserved_when_selected() {
        let src = "\\begin{document}\nHello local Prism world.\n\\end{document}";
        let t = find_editable_latex_range(src, " local ", "Hello", "Prism", 0)
            .expect("should match with leading and trailing spaces");
        assert_eq!(&src[t.range.clone()], " local ");
        assert_eq!(t.editable_plain, " local ");

        let repl = build_safe_latex_replacement(&t.original_latex, " fast ");
        assert_eq!(repl, " fast ");
    }

    #[test]
    fn brace_crossing_keeps_exterior_spaces_outside_braces() {
        let src = "\\begin{document}\nHello \\textbf{Prism} is great.\n\\end{document}";
        let t_trail = find_editable_latex_range(src, "Prism ", "Hello ", "is great.", 0)
            .expect("should match Prism with trailing space");
        assert_eq!(&src[t_trail.range.clone()], "Prism} ");
        assert_eq!(t_trail.editable_plain, "Prism ");

        let repl_keep = build_safe_latex_replacement(&t_trail.original_latex, "Atlas ");
        assert_eq!(repl_keep, "Atlas} ");

        let repl_del = build_safe_latex_replacement(&t_trail.original_latex, "Atlas");
        assert_eq!(repl_del, "Atlas}");

        let t_lead = find_editable_latex_range(src, " Prism", "Hello", " is great.", 0)
            .expect("should match Prism with leading space");
        assert_eq!(&src[t_lead.range.clone()], " \\textbf{Prism}");
        assert_eq!(t_lead.editable_plain, " Prism");
        assert_eq!(
            build_safe_latex_replacement(&t_lead.original_latex, " Nova"),
            " \\textbf{Nova}"
        );
        assert_eq!(
            build_safe_latex_replacement(&t_lead.original_latex, "Nova"),
            "\\textbf{Nova}"
        );
    }

    #[test]
    fn consecutive_spaces_encode_and_roundtrip_in_source_map() {
        let src = "\\begin{document}\nHello world.\n\\end{document}";
        let t = find_editable_latex_range(src, "Hello world", "", ".", 0).unwrap();
        let repl = build_safe_latex_replacement(&t.original_latex, "Hello   world");
        assert_eq!(repl, "Hello \\ \\ world");

        let mut updated = src.to_string();
        updated.replace_range(t.range, &repl);
        let t2 = find_editable_latex_range(&updated, "Hello   world", "", ".", 0)
            .expect("should round-trip consecutive spaces");
        assert_eq!(t2.editable_plain, "Hello   world");
        assert_eq!(&updated[t2.range], "Hello \\ \\ world");
    }
}
