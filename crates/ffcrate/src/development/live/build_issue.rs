use std::{fs, io::Read, path::Path};

use crate::devtools::diagnostics::{Report, SourceFrame};

const MAX_SOURCE: u64 = 1024 * 1024;

pub(super) fn build_issue(root: &Path, output: &str) -> Report {
    for line in output.lines() {
        if let Some((file, row, column, message)) = rustc_error(line) {
            return Report {
                error: true,
                message: message.chars().take(400).collect(),
                source: Some(code_frame(root, file, row, column)),
            };
        }
    }
    let message = output
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("error"))
        .unwrap_or("Cargo did not produce a scene library.");
    Report {
        error: true,
        message: message.chars().take(400).collect(),
        source: None,
    }
}

// Cargo's short format keeps file coordinates on the same line as the error.
fn rustc_error(line: &str) -> Option<(&str, u32, u32, &str)> {
    let (position, error) = line.trim().split_once(": error")?;
    let mut position = position.rsplitn(3, ':');
    let column = position.next()?.parse().ok()?;
    let row = position.next()?.parse().ok()?;
    let file = position.next()?;
    let (_, message) = error.split_once(": ")?;
    Some((file, row, column, message))
}

fn code_frame(root: &Path, file: &str, row: u32, column: u32) -> SourceFrame {
    let frame = SourceFrame::new(file, row, column);
    let Some((root, path)) = root.canonicalize().ok().and_then(|root| {
        let path = root.join(file).canonicalize().ok()?;
        path.starts_with(&root).then_some((root, path))
    }) else {
        return frame;
    };
    let relative = path.strip_prefix(root).unwrap_or(&path);
    let frame = SourceFrame::new(&relative.to_string_lossy(), row, column);
    if !fs::metadata(&path).is_ok_and(|metadata| metadata.is_file() && metadata.len() <= MAX_SOURCE)
    {
        return frame;
    }
    let Ok(source) = fs::File::open(path) else {
        return frame;
    };
    let mut contents = String::new();
    if source
        .take(MAX_SOURCE)
        .read_to_string(&mut contents)
        .is_ok()
    {
        frame.excerpt(&contents)
    } else {
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rustc_locations_preserve_windows_drives_and_qualified_messages() {
        let line = r"C:\work\scene.rs:4:9: error[E0425]: cannot find value `count`";
        assert_eq!(
            rustc_error(line),
            Some((r"C:\work\scene.rs", 4, 9, "cannot find value `count`")),
        );
    }

    #[test]
    fn build_issue_reads_source_relative_to_the_workspace() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let report = build_issue(root, "examples/counter.rs:3:5: error: unresolved import");
        let source = report.source.unwrap();
        assert_eq!(source.file, "examples/counter.rs");
        assert_eq!(source.line, 3);
        assert!(
            source
                .lines
                .iter()
                .any(|(number, text)| *number == 3 && !text.is_empty())
        );

        let report = build_issue(root, "../ReadmeAI.md:2:1: error: demo");
        assert!(report.source.unwrap().lines.is_empty());
    }
}
