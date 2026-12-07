use alloc::{string::String, vec, vec::Vec};

use crate::{Document, Element, HtmlNode};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InlineMarks {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
}

/// An ordered text run from an authoritative structured document, such as ProseMirror.
pub struct TextRun<'a> {
    pub text: &'a str,
    pub marks: InlineMarks,
}

impl Document {
    /// Restore lost inline marks while the two text streams agree in order.
    /// Match decoded text, treating NBSP and other whitespace as layout.
    pub fn restore_inline_marks(&mut self, runs: &[TextRun<'_>]) -> usize {
        let text = self.root.text();
        let mut actual = text.chars().filter(|c| !c.is_whitespace());
        let mut aligned = Vec::new();
        let plain = InlineMarks::default();
        let mut count = 0;
        for run in runs {
            let start = aligned.len();
            let mut matches = true;
            for character in run.text.chars().filter(|c| !c.is_whitespace()) {
                if actual.next() != Some(character) {
                    matches = false;
                    break;
                }
                aligned.push(run.marks);
            }
            if !matches {
                aligned.truncate(start);
                break;
            }
            if run.marks != plain && aligned.len() != start {
                count += 1;
            }
        }
        if count != 0 {
            let mut at = 0;
            restore(&mut self.root, &aligned, &mut at);
        }
        count
    }
}

fn restore(element: &mut Element, marks: &[InlineMarks], at: &mut usize) {
    let mut children = Vec::new();
    for child in core::mem::take(&mut element.children) {
        match child {
            HtmlNode::Element(mut child) => {
                if *at < marks.len() {
                    restore(&mut child, marks, at);
                }
                children.push(HtmlNode::Element(child));
            }
            HtmlNode::Text(text) if *at < marks.len() => {
                let mut previous = InlineMarks::default();
                let mut group = String::new();
                for character in text.chars() {
                    let current = if character.is_whitespace() {
                        previous
                    } else {
                        let current = marks.get(*at).copied().unwrap_or_default();
                        *at += 1;
                        current
                    };
                    if current != previous {
                        append(&mut children, core::mem::take(&mut group), previous);
                        previous = current;
                    }
                    group.push(character);
                }
                append(&mut children, group, previous);
            }
            child => children.push(child),
        }
    }
    element.children = children;
}

fn append(children: &mut Vec<HtmlNode>, text: String, marks: InlineMarks) {
    if text.is_empty() {
        return;
    }
    let mut child = HtmlNode::Text(text);
    for (enabled, tag) in [
        (marks.bold, "strong"),
        (marks.italic, "em"),
        (marks.underline, "u"),
        (marks.strike, "s"),
    ] {
        if enabled {
            let mut element = Element::new(tag);
            element.children = vec![child];
            child = HtmlNode::Element(element);
        }
    }
    children.push(child);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_repeated_runs_do_not_jump_after_a_mismatch() {
        let mut document = Document::parse("<table><tr><td>q&nbsp;1<td>λ q</table>").unwrap();
        let count = document.restore_inline_marks(&[
            TextRun {
                text: "q",
                marks: InlineMarks::default(),
            },
            TextRun {
                text: " 1",
                marks: InlineMarks {
                    bold: true,
                    ..InlineMarks::default()
                },
            },
            TextRun {
                text: "missing q",
                marks: InlineMarks {
                    italic: true,
                    ..InlineMarks::default()
                },
            },
            TextRun {
                text: "q",
                marks: InlineMarks {
                    strike: true,
                    ..InlineMarks::default()
                },
            },
        ]);
        assert_eq!(count, 1);
        assert_eq!(document.root.text(), "q\u{a0}1λ q");
        let table = document.root.elements().next().unwrap();
        let row = table.elements().next().unwrap();
        let mut cells = row.elements();
        assert_eq!(
            cells.next().unwrap().elements().next().unwrap().tag,
            "strong"
        );
        assert!(cells.next().unwrap().elements().next().is_none());
    }
}
