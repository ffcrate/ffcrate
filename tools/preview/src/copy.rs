use ffcrate::{Node, i18n::Locale};
use std::collections::BTreeMap;

const NUMBER: &str = "⟦0⟧";

struct CountLabel {
    prefix: String,
    suffix: String,
    localized: String,
}

#[derive(Default)]
pub(super) struct Labels {
    locale: Locale,
    plain: BTreeMap<String, String>,
    counts: Vec<CountLabel>,
}

impl Labels {
    pub(super) fn new(packet: &str) -> Self {
        let mut fields = packet.split('\0');
        let mut labels = Self {
            locale: fields.next().and_then(Locale::from_tag).unwrap_or_default(),
            ..Self::default()
        };
        while let (Some(source), Some(value)) = (fields.next(), fields.next()) {
            if let Some((prefix, suffix)) = source.split_once(NUMBER) {
                if (!prefix.is_empty() || !suffix.is_empty()) && value.contains(NUMBER) {
                    labels.counts.push(CountLabel {
                        prefix: prefix.into(),
                        suffix: suffix.into(),
                        localized: value.into(),
                    });
                }
            } else if !source.is_empty() && !value.is_empty() {
                labels.plain.insert(source.into(), value.into());
            }
        }
        labels
    }

    pub(super) fn apply(&self, mut tree: Node) -> Node {
        if !self.plain.is_empty() || !self.counts.is_empty() {
            tree.localize_labels(&|text| {
                self.plain.get(text).cloned().or_else(|| {
                    self.counts.iter().find_map(|label| {
                        let raw = text
                            .strip_prefix(&label.prefix)?
                            .strip_suffix(&label.suffix)?;
                        let value = raw.parse::<i64>().ok()?;
                        let mut number = self.locale.integer(value);
                        if raw.as_bytes().first() == Some(&b'0') && raw.len() == 2 {
                            number.insert_str(0, &self.locale.integer(0));
                        }
                        Some(label.localized.replace(NUMBER, &number))
                    })
                })
            });
        }
        if self.locale.direction() == ffcrate::i18n::TextDirection::Rtl {
            tree.reading_direction(self.locale.direction())
        } else {
            tree
        }
    }
}
