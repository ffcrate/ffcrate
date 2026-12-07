use super::*;

impl Element {
    pub(super) fn html(&self, out: &mut String) {
        write!(out, "<{} data-ff-id=\"{}\"", self.tag, self.id).unwrap();
        for (key, value) in &self.attrs {
            write!(out, " {key}=\"").unwrap();
            escape_html(out, value);
            out.push('"');
        }
        out.push('>');
        if matches!(self.tag, "input" | "img") {
            return;
        }
        if self.tag == "textarea" {
            // The HTML parser strips one leading newline from textarea content.
            out.push('\n');
            if let Some(value) = self.attrs.get("data-ff-value") {
                escape_html(out, value);
            }
        } else {
            escape_html(out, &self.text);
            for child in &self.children {
                child.html(out);
            }
        }
        write!(out, "</{}>", self.tag).unwrap();
    }

    pub(super) fn json(&self, out: &mut String) {
        self.json_node(out, true);
    }

    fn json_node(&self, out: &mut String, deep: bool) {
        out.push('[');
        json_string(out, &self.id);
        out.push(',');
        json_string(out, self.tag);
        out.push(',');
        self.attributes(out);
        out.push(',');
        json_string(out, &self.text);
        out.push_str(",[");
        if deep {
            for (index, element) in self.children.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                element.json(out);
            }
        }
        out.push_str("]]");
    }

    fn attributes(&self, out: &mut String) {
        out.push('{');
        for (index, (key, value)) in self.attrs.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            json_string(out, key);
            out.push(':');
            json_string(out, value);
        }
        out.push('}');
    }

    pub(super) fn index<'a>(&'a self, mounted: &mut BTreeMap<&'a str, &'a Self>) {
        mounted.insert(&self.id, self);
        for child in &self.children {
            child.index(mounted);
        }
    }

    pub(super) fn diff(&self, mounted: &BTreeMap<&str, &Self>, out: &mut String) {
        let previous = mounted
            .get(self.id.as_str())
            .copied()
            .filter(|node| node.tag == self.tag);
        if previous == Some(self) {
            return;
        }
        let start = |out: &mut String, op: &str| {
            out.push('[');
            json_string(out, op);
            out.push(',');
            json_string(out, &self.id);
            out.push(',');
        };
        if let Some(previous) = previous {
            if self.attrs != previous.attrs {
                start(out, "attrs");
                self.attributes(out);
                out.push_str("],");
            }
            if self.text != previous.text {
                start(out, "text");
                json_string(out, &self.text);
                out.push_str("],");
            }
        } else {
            start(out, "create");
            self.json_node(out, false);
            out.push_str("],");
        }
        if previous.map_or(!self.children.is_empty(), |old| {
            !self
                .children
                .iter()
                .map(|child| (&child.id, child.tag))
                .eq(old.children.iter().map(|child| (&child.id, child.tag)))
        }) {
            start(out, "children");
            out.push('[');
            for (index, child) in self.children.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                json_string(out, &child.id);
            }
            out.push_str("]],");
        }
        for child in &self.children {
            child.diff(mounted, out);
        }
    }
}
