use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffLineKind {
    Context,
    Removed,
    Added,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    pub old_line: Option<usize>,
    pub new_line: Option<usize>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedAiEdit {
    pub summary: String,
    pub updated_latex: Option<String>,
    pub reply_only: Option<String>,
}

fn split_normalized_lines(s: &str) -> Vec<&str> {
    if s.is_empty() {
        return Vec::new();
    }
    s.split('\n').collect()
}

/// Computes a line-by-line unified diff between `old` and `new` with 1-based line numbers.
pub fn compute_line_diff(old: &str, new: &str) -> Vec<DiffLine> {
    let old_norm = old.replace("\r\n", "\n");
    let new_norm = new.replace("\r\n", "\n");
    let a = split_normalized_lines(&old_norm);
    let b = split_normalized_lines(&new_norm);

    let mut prefix = 0usize;
    while prefix < a.len() && prefix < b.len() && a[prefix] == b[prefix] {
        prefix += 1;
    }

    let mut suffix = 0usize;
    while suffix + prefix < a.len()
        && suffix + prefix < b.len()
        && a[a.len() - 1 - suffix] == b[b.len() - 1 - suffix]
    {
        suffix += 1;
    }

    let mut out = Vec::with_capacity(a.len().max(b.len()) + 16);

    for idx in 0..prefix {
        out.push(DiffLine {
            kind: DiffLineKind::Context,
            old_line: Some(idx + 1),
            new_line: Some(idx + 1),
            text: a[idx].to_string(),
        });
    }

    let a_mid = &a[prefix..(a.len() - suffix)];
    let b_mid = &b[prefix..(b.len() - suffix)];

    if a_mid.len().saturating_mul(b_mid.len()) > 2_000_000 {
        for (offset, line) in a_mid.iter().enumerate() {
            out.push(DiffLine {
                kind: DiffLineKind::Removed,
                old_line: Some(prefix + offset + 1),
                new_line: None,
                text: (*line).to_string(),
            });
        }
        for (offset, line) in b_mid.iter().enumerate() {
            out.push(DiffLine {
                kind: DiffLineKind::Added,
                old_line: None,
                new_line: Some(prefix + offset + 1),
                text: (*line).to_string(),
            });
        }
    } else if !a_mid.is_empty() || !b_mid.is_empty() {
        let m = a_mid.len();
        let n = b_mid.len();
        let cols = n + 1;
        let mut dp = vec![0u32; (m + 1) * cols];

        for i in (0..m).rev() {
            for j in (0..n).rev() {
                dp[i * cols + j] = if a_mid[i] == b_mid[j] {
                    1 + dp[(i + 1) * cols + (j + 1)]
                } else {
                    dp[(i + 1) * cols + j].max(dp[i * cols + (j + 1)])
                };
            }
        }

        let mut i = 0usize;
        let mut j = 0usize;
        while i < m || j < n {
            if i < m && j < n && a_mid[i] == b_mid[j] {
                out.push(DiffLine {
                    kind: DiffLineKind::Context,
                    old_line: Some(prefix + i + 1),
                    new_line: Some(prefix + j + 1),
                    text: a_mid[i].to_string(),
                });
                i += 1;
                j += 1;
            } else if j < n && (i == m || dp[i * cols + (j + 1)] >= dp[(i + 1) * cols + j]) {
                out.push(DiffLine {
                    kind: DiffLineKind::Added,
                    old_line: None,
                    new_line: Some(prefix + j + 1),
                    text: b_mid[j].to_string(),
                });
                j += 1;
            } else {
                out.push(DiffLine {
                    kind: DiffLineKind::Removed,
                    old_line: Some(prefix + i + 1),
                    new_line: None,
                    text: a_mid[i].to_string(),
                });
                i += 1;
            }
        }
    }

    let a_suf_start = a.len() - suffix;
    let b_suf_start = b.len() - suffix;
    for k in 0..suffix {
        out.push(DiffLine {
            kind: DiffLineKind::Context,
            old_line: Some(a_suf_start + k + 1),
            new_line: Some(b_suf_start + k + 1),
            text: a[a_suf_start + k].to_string(),
        });
    }

    out
}

/// Returns `(added_lines, removed_lines)`.
pub fn diff_stats(lines: &[DiffLine]) -> (usize, usize) {
    let mut added = 0usize;
    let mut removed = 0usize;
    for l in lines {
        match l.kind {
            DiffLineKind::Added => added += 1,
            DiffLineKind::Removed => removed += 1,
            DiffLineKind::Context => {}
        }
    }
    (added, removed)
}

fn extract_json_object(raw: &str) -> Option<Value> {
    let trimmed = raw.trim();
    if let Ok(v) = serde_json::from_str::<Value>(trimmed)
        && v.is_object()
    {
        return Some(v);
    }

    // Look for fenced ```json ... ``` or ``` ... ``` block.
    let mut search_from = 0usize;
    while let Some(rel_start) = trimmed[search_from..].find("```") {
        let fence_start = search_from + rel_start + 3;
        let after_lang = match trimmed[fence_start..].find('\n') {
            Some(nl) => fence_start + nl + 1,
            None => break,
        };
        if let Some(rel_end) = trimmed[after_lang..].find("```") {
            let block = trimmed[after_lang..(after_lang + rel_end)].trim();
            if let Ok(v) = serde_json::from_str::<Value>(block)
                && v.is_object()
            {
                return Some(v);
            }
            search_from = after_lang + rel_end + 3;
        } else {
            break;
        }
    }

    // Fallback to outermost { ... }.
    let first = trimmed.find('{')?;
    let last = trimmed.rfind('}')?;
    if last > first
        && let Ok(v) = serde_json::from_str::<Value>(&trimmed[first..=last])
        && v.is_object()
    {
        return Some(v);
    }
    None
}

fn apply_search_replace_once(doc: &str, search: &str, replace: &str) -> Option<String> {
    let search_norm = search.replace("\r\n", "\n");
    let replace_norm = replace.replace("\r\n", "\n");

    if search_norm.is_empty() {
        return None;
    }

    if let Some(idx) = doc.find(&search_norm) {
        let mut out = String::with_capacity(doc.len() + replace_norm.len());
        out.push_str(&doc[..idx]);
        out.push_str(&replace_norm);
        out.push_str(&doc[idx + search_norm.len()..]);
        return Some(out);
    }

    // Fallback: match trimmed lines line-by-line across the document.
    let search_lines: Vec<&str> = search_norm.lines().map(str::trim).collect();
    if search_lines.is_empty() {
        return None;
    }
    let doc_lines: Vec<&str> = doc.split('\n').collect();
    if search_lines.len() > doc_lines.len() {
        return None;
    }

    let mut byte_starts = Vec::with_capacity(doc_lines.len() + 1);
    let mut pos = 0usize;
    for l in &doc_lines {
        byte_starts.push(pos);
        pos += l.len() + 1;
    }

    for i in 0..=(doc_lines.len() - search_lines.len()) {
        let matched = (0..search_lines.len()).all(|k| doc_lines[i + k].trim() == search_lines[k]);
        if matched {
            let start_byte = byte_starts[i];
            let end_line = i + search_lines.len() - 1;
            let end_byte = byte_starts[end_line] + doc_lines[end_line].len();
            let mut out = String::with_capacity(doc.len() + replace_norm.len());
            out.push_str(&doc[..start_byte]);
            out.push_str(&replace_norm);
            out.push_str(&doc[end_byte..]);
            return Some(out);
        }
    }

    None
}

fn extract_fenced_latex(raw: &str) -> Option<(String, String)> {
    let trimmed = raw.trim();
    for tag in ["```latex", "```tex"] {
        if let Some(start) = trimmed.find(tag) {
            let after_tag = &trimmed[start + tag.len()..];
            let content_start_offset = after_tag.find('\n').map(|n| n + 1).unwrap_or(0);
            let body = &after_tag[content_start_offset..];
            if let Some(end) = body.find("```") {
                let code = body[..end].trim().replace("\r\n", "\n");
                let prose_before = trimmed[..start].trim();
                let prose_after = body[end + 3..].trim();
                let summary = if !prose_before.is_empty() {
                    prose_before.to_string()
                } else if !prose_after.is_empty() {
                    prose_after.to_string()
                } else {
                    "Proposed LaTeX changes".to_string()
                };
                return Some((summary, code));
            }
        }
    }
    None
}

/// Parses an AI response from `send_ai_latex_edit` into proposed LaTeX changes and/or a concise summary.
pub fn parse_ai_latex_edit_response(original: &str, raw: &str) -> ParsedAiEdit {
    let orig_norm = original.replace("\r\n", "\n");
    if let Some(obj) = extract_json_object(raw) {
        let summary = obj
            .get("summary")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Proposed LaTeX changes")
            .to_string();

        if obj.get("no_changes").and_then(|v| v.as_bool()) == Some(true) {
            return ParsedAiEdit {
                summary: summary.clone(),
                updated_latex: None,
                reply_only: Some(summary),
            };
        }

        if let Some(edits) = obj.get("edits").and_then(|v| v.as_array())
            && !edits.is_empty()
        {
            let mut working = orig_norm.clone();
            let mut applied_any = false;
            for item in edits {
                let Some(search) = item.get("search").and_then(|v| v.as_str()) else {
                    continue;
                };
                let replace = item
                    .get("replace")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if let Some(next) = apply_search_replace_once(&working, search, replace) {
                    working = next;
                    applied_any = true;
                }
            }
            if applied_any && working != orig_norm {
                return ParsedAiEdit {
                    summary,
                    updated_latex: Some(working),
                    reply_only: None,
                };
            }
        }

        if let Some(full) = obj.get("updated_latex").and_then(|v| v.as_str()) {
            let full_norm = full.replace("\r\n", "\n");
            if !full_norm.trim().is_empty() && full_norm != orig_norm {
                return ParsedAiEdit {
                    summary,
                    updated_latex: Some(full_norm),
                    reply_only: None,
                };
            }
        }

        return ParsedAiEdit {
            summary: summary.clone(),
            updated_latex: None,
            reply_only: Some(summary),
        };
    }

    if let Some((summary, fenced)) = extract_fenced_latex(raw) {
        let orig_has_docclass = orig_norm.contains("\\documentclass");
        let fenced_looks_full =
            fenced.contains("\\documentclass") || !orig_has_docclass;
        if fenced_looks_full && fenced != orig_norm {
            return ParsedAiEdit {
                summary,
                updated_latex: Some(fenced),
                reply_only: None,
            };
        }
    }

    let trimmed = raw.trim();
    let fallback = if trimmed.is_empty() {
        "No changes proposed.".to_string()
    } else {
        trimmed.to_string()
    };
    ParsedAiEdit {
        summary: fallback.clone(),
        updated_latex: None,
        reply_only: Some(fallback),
    }
}

pub fn format_change_log_message(
    file_name: &str,
    accepted: bool,
    added: usize,
    removed: usize,
    summary: &str,
) -> String {
    let verb = if accepted { "Accepted" } else { "Declined" };
    let clean_summary = summary.trim();
    if clean_summary.is_empty() {
        format!("{verb} changes to {file_name} (+{added} / -{removed} lines)")
    } else {
        format!("{verb} changes to {file_name} (+{added} / -{removed} lines)\n\n{clean_summary}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_line_diff_tracks_context_removed_and_added_lines() {
        let old = "\\section{Intro}\nOld line one\nKeep me\nOld line two";
        let new = "\\section{Intro}\nNew line one\nExtra line\nKeep me\nOld line two";

        let diff = compute_line_diff(old, new);
        let (added, removed) = diff_stats(&diff);
        assert_eq!(added, 2);
        assert_eq!(removed, 1);

        assert_eq!(diff[0].kind, DiffLineKind::Context);
        assert_eq!(diff[0].old_line, Some(1));
        assert_eq!(diff[0].new_line, Some(1));

        assert!(diff.iter().any(|l| l.kind == DiffLineKind::Removed && l.text == "Old line one"));
        assert!(diff.iter().any(|l| l.kind == DiffLineKind::Added && l.text == "New line one"));
        assert!(diff.iter().any(|l| l.kind == DiffLineKind::Added && l.text == "Extra line"));
    }

    #[test]
    fn compute_line_diff_handles_identical_and_crlf() {
        let old = "a\r\nb\r\nc";
        let new = "a\nb\nc";
        let diff = compute_line_diff(old, new);
        assert_eq!(diff_stats(&diff), (0, 0));
        assert_eq!(diff.len(), 3);
    }

    #[test]
    fn parse_ai_edit_handles_targeted_edits_full_latex_fenced_and_no_changes() {
        let original = "\\documentclass{article}\n\\begin{document}\nHello world.\n\\end{document}";

        // 1. Targeted search/replace JSON inside ```json fence
        let resp_edits = r#"```json
{
  "summary": "Added an abstract section.",
  "edits": [
    {
      "search": "Hello world.",
      "replace": "\\begin{abstract}\nSummary here.\n\\end{abstract}\n\nHello world."
    }
  ]
}
```"#;
        let parsed = parse_ai_latex_edit_response(original, resp_edits);
        assert_eq!(parsed.summary, "Added an abstract section.");
        assert!(parsed.reply_only.is_none());
        let updated = parsed.updated_latex.unwrap();
        assert!(updated.contains("\\begin{abstract}"));
        assert!(updated.contains("Hello world."));

        // 2. Full updated_latex JSON
        let resp_full = r#"{"summary":"Rewrote body.","updated_latex":"\\documentclass{article}\n\\begin{document}\nUpdated!\n\\end{document}"}"#;
        let parsed_full = parse_ai_latex_edit_response(original, resp_full);
        assert!(parsed_full.updated_latex.unwrap().contains("Updated!"));

        // 3. No changes / Q&A
        let resp_qa = r#"{"summary":"Your document compiles with 0 errors.","no_changes":true}"#;
        let parsed_qa = parse_ai_latex_edit_response(original, resp_qa);
        assert!(parsed_qa.updated_latex.is_none());
        assert_eq!(
            parsed_qa.reply_only.unwrap(),
            "Your document compiles with 0 errors."
        );

        // 4. Fenced LaTeX fallback
        let resp_fence = "Added a title.\n```latex\n\\documentclass{article}\n\\title{Prism}\n\\begin{document}\nHello world.\n\\end{document}\n```";
        let parsed_fence = parse_ai_latex_edit_response(original, resp_fence);
        assert_eq!(parsed_fence.summary, "Added a title.");
        assert!(parsed_fence.updated_latex.unwrap().contains("\\title{Prism}"));
    }

    #[test]
    fn change_log_message_formats_accepted_and_declined() {
        let ok = format_change_log_message("main.tex", true, 4, 1, "Added abstract.");
        assert!(ok.starts_with("Accepted changes to main.tex (+4 / -1 lines)"));
        assert!(ok.contains("Added abstract."));

        let no = format_change_log_message("main.tex", false, 2, 0, "Added conclusion.");
        assert!(no.starts_with("Declined changes to main.tex (+2 / -0 lines)"));
    }
}
