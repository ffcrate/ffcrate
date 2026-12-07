use super::{Inspector, MAX_EDIT_BYTES, Row, row_source};
use crate::{Model, Rect};
use alloc::{format, string::String, vec::Vec};

pub(crate) use super::quote;

fn bounds(frame: Option<Rect>) -> String {
    match frame {
        Some(frame) => format!("[{},{},{},{}]", frame.x, frame.y, frame.width, frame.height),
        None => "null".into(),
    }
}

fn row_json(row: &Row, frame: Option<Rect>) -> String {
    let values = row
        .values
        .iter()
        .filter(|value| value.kind != "Location")
        .map(|value| {
            format!(
                "{{\"name\":{},\"kind\":{},\"value\":{},\"editable\":{}}}",
                quote(&value.name),
                quote(&value.kind),
                quote(&value.value),
                value.slot.is_some()
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let source = row_source(row).unwrap_or("null".into());
    let global_id = row
        .global
        .map_or("null".into(), |value| quote(&format!("{}", value.0)));
    #[cfg(feature = "desktop")]
    let key = format!("{}", row.native_key);
    #[cfg(not(feature = "desktop"))]
    let key = row.dom_id.clone();
    format!(
        "{{\"identity\":{},\"name\":{},\"kind\":\"{}\",\"depth\":{},\"key\":{},\"domId\":{},\"path\":{},\"globalId\":{global_id},\"frame\":{},\"source\":{source},\"values\":[{values}]}}",
        quote(&row.identity),
        quote(&row.name),
        if row.component_depth.is_some() {
            "component"
        } else {
            "view"
        },
        row.depth,
        quote(&key),
        quote(&row.dom_id),
        quote(&row.position),
        bounds(frame),
    )
}

impl Inspector {
    /// Serialize the current inspector state for a development tool.
    pub fn agent_snapshot(&self, window: u64, _frame: impl Fn(u64) -> Option<Rect>) -> String {
        let Some(tree) = self.trees.get(&window) else {
            return "null".into();
        };
        let rows = tree
            .rows
            .iter()
            .map(|row| {
                #[cfg(feature = "desktop")]
                let frame = _frame(row.native_key);
                #[cfg(not(feature = "desktop"))]
                let frame = None;
                row_json(row, frame)
            })
            .collect::<Vec<_>>()
            .join(",");
        let commits = self.agent_commits(window, 16);
        let threads = self
            .lanes
            .iter()
            .map(|(name, lane)| {
                let callbacks = lane.history.last().copied().unwrap_or_default();
                format!(
                    "{{\"name\":{},\"callbacksPerSecond\":{callbacks},\"finished\":{}}}",
                    quote(name),
                    lane.finished
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let memory = self
            .memory
            .map_or("null".into(), |(bytes, _)| format!("{bytes}"));
        let issues = self.diagnostics.agent_report();
        format!(
            "{{\"components\":[{rows}],\"commits\":[{commits}],\"threads\":[{threads}],\"drawn\":{},\"mounted\":{},\"evaluated\":{},\"memoryBytes\":{memory},\"diagnostics\":{issues}}}",
            tree.drawn,
            tree.total_views(),
            tree.evaluated
        )
    }

    fn agent_commits(&self, window: u64, limit: usize) -> String {
        self.commits
            .iter()
            .rev()
            .filter(|commit| commit.window == window)
            .take(limit)
            .map(|commit| {
                let changes = commit
                    .changes
                    .iter()
                    .map(|change| quote(change))
                    .collect::<Vec<_>>()
                    .join(",");
                format!(
                    "{{\"atMs\":{},\"costMs\":{},\"summary\":{},\"changes\":[{changes}]}}",
                    commit.time,
                    commit.cost,
                    quote(&commit.summary)
                )
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    /// A compact report for the component currently selected in DevTools.
    pub fn agent_selected_context(&self) -> Option<String> {
        let window = self.window()?;
        let tree = self.tree()?;
        let row = self.picked(tree)?;
        let element = row_json(row, None);
        let commits = self.agent_commits(window, 4);
        Some(format!(
            "{{\"version\":{},\"window\":\"{window}\",\"route\":{},\"component\":{element},\"commits\":[{commits}]}}",
            quote(crate::SDK_VERSION),
            quote(&tree.route)
        ))
    }

    /// Apply a typed debug edit to a currently mounted component.
    pub fn agent_edit_hook(
        &self,
        window: u64,
        identity: &str,
        name: &str,
        draft: &str,
        model: &mut Model,
    ) -> Result<(), String> {
        if draft.len() > MAX_EDIT_BYTES {
            return Err("The hook value exceeds 4 KiB".into());
        }
        let tree = self
            .trees
            .get(&window)
            .ok_or("The window has no component tree")?;
        let mut rows = tree
            .rows
            .iter()
            .filter(|row| row.identity == identity && row.component_depth.is_some());
        let row = rows.next().ok_or("The component is no longer mounted")?;
        if rows.next().is_some() {
            return Err("The component identity is ambiguous".into());
        }
        let (slot, schema) = row
            .values
            .iter()
            .find(|value| value.name == name)
            .and_then(|value| value.slot.as_ref())
            .ok_or("The hook is read-only or absent")?;
        let value = crate::hooks::decode_debug_edit(schema, draft)
            .ok_or("The value does not match the Rust type")?;
        model.set(slot, format!("{schema}\0{value}"));
        Ok(())
    }

    /// Start or stop the development trace recorder.
    pub fn agent_trace(&mut self, recording: bool, now: f64) {
        if self.trace.recording() != recording {
            self.trace_notice = None;
            self.trace.toggle(now);
        }
    }
}
