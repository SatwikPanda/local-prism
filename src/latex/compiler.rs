use std::collections::HashSet;
use std::path::Path;
use std::process::Command;

use crate::latex::parser::{DocBlock, LatexDoc, lint_latex, parse_document};
use crate::models::{DiagnosticItem, DiagnosticSeverity, TexEngine};

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompileStatus {
    CompiledLivePreview,
    CompiledExternalPdf,
    Warning,
    Error,
}

#[derive(Debug, Clone)]
pub struct CompileResult {
    #[allow(dead_code)]
    pub status: CompileStatus,
    pub engine_label: String,
    pub diagnostics: Vec<DiagnosticItem>,
    pub doc: LatexDoc,
    pub existing_images: HashSet<String>,
}

fn collect_existing_images<'a>(
    project_dir: &Path,
    blocks: &'a [DocBlock],
    visited: &mut HashSet<&'a str>,
    out: &mut HashSet<String>,
) {
    for block in blocks {
        match block {
            DocBlock::Image { path } => {
                if visited.insert(path.as_str()) && project_dir.join(path).exists() {
                    out.insert(path.clone());
                }
            }
            DocBlock::Centered(inner)
            | DocBlock::Abstract(inner)
            | DocBlock::Quote(inner)
            | DocBlock::Theorem { blocks: inner, .. }
            | DocBlock::MultiCols { blocks: inner, .. } => {
                collect_existing_images(project_dir, inner, visited, out);
            }
            DocBlock::List { items, .. } => {
                for item in items {
                    collect_existing_images(project_dir, &item.blocks, visited, out);
                }
            }
            DocBlock::MinipageRow(cols) => {
                for col in cols {
                    collect_existing_images(project_dir, col, visited, out);
                }
            }
            _ => {}
        }
    }
}

fn command_exists(cmd: &str) -> bool {
    Command::new(cmd)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn compile_project(
    project_dir: &Path,
    main_file: &str,
    source: &str,
    existing_files: &[String],
    engine: TexEngine,
    prefer_external: bool,
) -> CompileResult {
    let doc = parse_document(source);
    let mut existing_images = HashSet::new();
    let mut visited_images = HashSet::new();
    collect_existing_images(
        project_dir,
        &doc.blocks,
        &mut visited_images,
        &mut existing_images,
    );
    let mut diagnostics = lint_latex(main_file, source, existing_files);

    if prefer_external && command_exists(engine.command_name()) {
        let build_dir = project_dir.join("build");
        let _ = std::fs::create_dir_all(&build_dir);
        let output = Command::new(engine.command_name())
            .current_dir(project_dir)
            .arg("-interaction=nonstopmode")
            .arg("-halt-on-error")
            .arg("-output-directory=build")
            .arg(main_file)
            .output();

        if let Ok(out) = output {
            let has_errors = !out.status.success();
            if has_errors {
                diagnostics.push(DiagnosticItem {
                    severity: DiagnosticSeverity::Error,
                    file: main_file.to_string(),
                    line: 1,
                    message: format!("{} exited with non-zero status", engine.label()),
                });
            }
            return CompileResult {
                status: if has_errors {
                    CompileStatus::Error
                } else {
                    CompileStatus::CompiledExternalPdf
                },
                engine_label: engine.label().to_string(),
                diagnostics,
                doc,
                existing_images,
            };
        }
    }

    let has_err = diagnostics
        .iter()
        .any(|d| d.severity == DiagnosticSeverity::Error);
    let has_warn = diagnostics
        .iter()
        .any(|d| d.severity == DiagnosticSeverity::Warning);
    let status = if has_err {
        CompileStatus::Error
    } else if has_warn {
        CompileStatus::Warning
    } else {
        CompileStatus::CompiledLivePreview
    };

    CompileResult {
        status,
        engine_label: format!("{} (Live)", engine.label()),
        diagnostics,
        doc,
        existing_images,
    }
}
