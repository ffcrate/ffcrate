use alloc::{
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use core::iter::Peekable;
use core::str::Chars;
use ffcrate::{Align, ColorRole, Direction, Node, Size};

struct Atom {
    view: Node,
    size: Size,
}

pub(crate) fn render(source: &str, em: f32, available: f32) -> (Node, Size) {
    let mut parser = Parser(source.chars().peekable());
    let atom = if source.len() <= 4096 {
        parser.sequence(em, 0)
    } else {
        text(source, em)
    };
    if atom.size.width <= available {
        return (atom.view, atom.size);
    }
    let size = Size::new(available, atom.size.height + 4.0);
    (
        Node::scroll_view()
            .direction(Direction::Row)
            .width(size.width)
            .height(size.height)
            .child(atom.view),
        size,
    )
}

fn text(value: &str, em: f32) -> Atom {
    let width = (value.chars().count() as f32 * em * 0.63).max(1.0);
    let height = em * 1.36;
    Atom {
        view: Node::label()
            .text(value)
            .font_size(em)
            .width(width)
            .height(height),
        size: Size::new(width, height),
    }
}

fn row(atoms: Vec<Atom>, em: f32) -> Atom {
    let width = atoms
        .iter()
        .map(|atom| atom.size.width)
        .sum::<f32>()
        .max(1.0);
    let height = atoms
        .iter()
        .map(|atom| atom.size.height)
        .fold(em * 1.36, f32::max);
    Atom {
        view: Node::row()
            .align_items(Align::Center)
            .width(width)
            .height(height)
            .children(atoms.into_iter().map(|atom| atom.view)),
        size: Size::new(width, height),
    }
}

struct Parser<'a>(Peekable<Chars<'a>>);

impl Parser<'_> {
    fn sequence(&mut self, em: f32, depth: u8) -> Atom {
        let mut atoms = Vec::new();
        while let Some(ch) = self.0.peek() {
            if *ch == '}' {
                self.0.next();
                break;
            }
            let atom = self.atom(em, depth);
            let mut scripts = Vec::new();
            while self.0.peek().is_some_and(|c| matches!(c, '^' | '_')) {
                let mark = self.0.next().unwrap();
                scripts.push((mark, self.atom(em * 0.72, depth + 1)));
                if scripts.len() == 2 {
                    break;
                }
            }
            if scripts.is_empty() {
                atoms.push(atom);
            } else {
                scripts.sort_by_key(|(mark, _)| *mark);
                let width = scripts
                    .iter()
                    .map(|(_, atom)| atom.size.width)
                    .fold(0.0, f32::max);
                let height = scripts
                    .iter()
                    .map(|(_, atom)| atom.size.height)
                    .sum::<f32>()
                    .max(atom.size.height);
                let top = scripts[0].0 == '^';
                let align = if scripts.len() == 2 || top {
                    ffcrate::Distribution::Start
                } else {
                    ffcrate::Distribution::End
                };
                let annotated = Atom {
                    view: Node::column()
                        .width(width)
                        .height(height)
                        .justify_content(align)
                        .children(scripts.into_iter().map(|(_, script)| script.view)),
                    size: Size::new(width, height),
                };
                atoms.push(row(vec![atom, annotated], em));
            }
        }
        row(atoms, em)
    }

    fn atom(&mut self, em: f32, depth: u8) -> Atom {
        let Some(ch) = self.0.next() else {
            return text("", em);
        };
        if depth >= 16 {
            return text(&ch.to_string(), em);
        }
        match ch {
            '{' => self.sequence(em, depth + 1),
            '\\' => {
                let mut name = String::new();
                while self
                    .0
                    .peek()
                    .is_some_and(|value| value.is_ascii_alphabetic())
                {
                    name.push(self.0.next().unwrap());
                }
                if name.is_empty() {
                    return text(&self.0.next().unwrap_or('\\').to_string(), em);
                }
                while self.0.peek().is_some_and(|c| c.is_ascii_whitespace()) {
                    self.0.next();
                }
                match name.as_str() {
                    "frac" | "dfrac" | "tfrac" => {
                        let upper = self.atom(em * 0.82, depth + 1);
                        let lower = self.atom(em * 0.82, depth + 1);
                        let width = upper.size.width.max(lower.size.width) + 6.0;
                        let height = upper.size.height + lower.size.height + 5.0;
                        Atom {
                            view: Node::column()
                                .width(width)
                                .height(height)
                                .gap(2.0)
                                .align_items(Align::Center)
                                .child(upper.view)
                                .child(
                                    Node::view()
                                        .width(width)
                                        .height(1.0)
                                        .background_role(ColorRole::Text),
                                )
                                .child(lower.view),
                            size: Size::new(width, height),
                        }
                    }
                    "sqrt" => {
                        let inner = self.atom(em, depth + 1);
                        let content = Atom {
                            view: Node::column()
                                .width(inner.size.width)
                                .height(inner.size.height + 2.0)
                                .child(Node::view().height(1.0).background_role(ColorRole::Text))
                                .child(inner.view),
                            size: Size::new(inner.size.width, inner.size.height + 2.0),
                        };
                        row(vec![text("√", em), content], em)
                    }
                    "text" | "mathrm" | "mathbf" | "mathit" | "left" | "right" => {
                        self.atom(em, depth + 1)
                    }
                    _ => {
                        let symbol = match name.as_str() {
                            "times" => "×",
                            "div" => "÷",
                            "cdot" => "·",
                            "pm" => "±",
                            "neq" | "ne" => "≠",
                            "le" | "leq" => "≤",
                            "ge" | "geq" => "≥",
                            "infty" => "∞",
                            "pi" => "π",
                            "lambda" => "λ",
                            "alpha" => "α",
                            "beta" => "β",
                            "gamma" => "γ",
                            "delta" => "δ",
                            "theta" => "θ",
                            "sum" => "∑",
                            "int" => "∫",
                            "to" | "rightarrow" => "→",
                            "tg" | "ctg" | "arctg" | "arcctg" | "sin" | "cos" | "tan" | "cot"
                            | "ln" | "log" => &name,
                            _ => return text(&format!("\\{name}"), em),
                        };
                        text(symbol, em)
                    }
                }
            }
            _ => {
                let mut value = ch.to_string();
                while self.0.peek().is_some_and(|c| c.is_alphanumeric()) && ch.is_alphanumeric() {
                    value.push(self.0.next().unwrap());
                }
                text(&value, em)
            }
        }
    }
}
