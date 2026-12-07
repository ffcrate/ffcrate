use std::fmt::Write;

use ffcrate::web::escape_html;
use ffcrate_gallery_scene::catalog::{self, Platform, Section};

pub fn navigation(base: &str, assets: &str, current: &str) -> String {
    let active = Section::of(current);
    let routes = catalog::listed(Platform::Web);
    let mut html = format!(
        r#"<aside class="wb-catalogue" id="wb-catalogue">
<a class="wb-brand" href="{base}"><img src="{assets}mark.svg" width="30" height="30" alt=""><span>FFCrate <small>Storybook</small></span></a>
<label class="wb-search"><span class="wb-sr">Find a story</span><input type="search" placeholder="Find a story" autocomplete="off" data-wb-search><kbd>/</kbd></label>
<nav aria-label="Story catalogue">"#
    );
    for section in Section::ALL {
        let open = if section == active || section == Section::Start {
            " open"
        } else {
            ""
        };
        write!(
            html,
            r#"<details data-wb-group="{}"{open}><summary>{}</summary>"#,
            section.id(),
            section.label()
        )
        .unwrap();
        let mut group = "";
        for route in routes
            .iter()
            .filter(|route| Section::of(route.pattern) == section)
        {
            if let Some(component) = ffcrate_gallery_scene::components::from_path(route.pattern)
                && component.group != group
            {
                group = component.group;
                let mut title = String::new();
                escape_html(&mut title, group);
                write!(html, r#"<small class="wb-story-group">{title}</small>"#).unwrap();
            }
            let mut label = String::new();
            escape_html(&mut label, route.page.label);
            let mut summary = String::new();
            escape_html(&mut summary, route.page.summary);
            let path = route.pattern.trim_start_matches('/');
            let selected = if current == route.pattern
                || route.pattern != "/" && current.starts_with(route.pattern)
            {
                r#" aria-current="page""#
            } else {
                ""
            };
            write!(html, r#"<a href="{base}{path}" data-ff-route data-wb-story="{}" data-wb-summary="{summary}"{selected}><span>{label}</span></a>"#, route.pattern).unwrap();
        }
        html.push_str("</details>");
    }
    write!(html, r#"</nav><p class="wb-empty" data-wb-empty hidden>No stories match your search.</p><div class="wb-version">SDK {}</div></aside>"#, ffcrate::SDK_VERSION).unwrap();
    html
}

pub fn toolbar(base: &str, route: &str, theme: u64, inline: bool, docs_url: &str) -> String {
    let mut documentation = String::new();
    escape_html(&mut documentation, docs_url);
    let docs_target = if inline {
        r#" target="_blank" rel="noopener""#
    } else {
        ""
    };
    let more = if inline {
        format!(
            r#"<a data-wb-open href="{base}{}" target="_blank" rel="noopener">Full Storybook ↗</a>"#,
            route.trim_start_matches('/')
        )
    } else {
        format!(
            r#"<a data-wb-open href="{base}embed{route}" target="_blank" rel="noopener">Open canvas ↗</a>"#
        )
    };
    let menu = if inline {
        ""
    } else {
        r#"<button data-wb-menu aria-controls="wb-catalogue" aria-expanded="false">Stories</button>"#
    };
    #[cfg(debug_assertions)]
    let inspect = if inline {
        String::new()
    } else {
        format!(
            r#"<button data-wb-inspect data-ff-action="{}" aria-controls="ff-inspector" aria-expanded="false" hidden>Inspect</button>"#,
            ffcrate::devtools::TOGGLE
        )
    };
    #[cfg(not(debug_assertions))]
    let inspect = "";
    format!(
        r#"<header class="wb-bar">{menu}
  <nav role="tablist" aria-label="Story workspace">
    <button role="tab" id="wb-canvas-tab" aria-selected="true" aria-controls="wb-canvas" data-wb-pane="canvas">Canvas</button>
    <button role="tab" id="wb-docs-tab" aria-selected="false" aria-controls="wb-docs" data-wb-pane="docs" tabindex="-1">Docs</button>
    <button role="tab" id="wb-checks-tab" aria-selected="false" aria-controls="wb-checks" data-wb-pane="checks" tabindex="-1">Checks</button>
    <button role="tab" id="wb-agents-tab" aria-selected="false" aria-controls="wb-agents" data-wb-pane="agents" tabindex="-1">Agents</button>
  </nav>
  <div class="wb-tools">
    <button data-wb-controls-toggle aria-controls="wb-controls" aria-expanded="false" hidden>Controls</button>
    <label><span class="wb-sr">Platform preview</span><select data-wb-device aria-label="Platform preview">
      <option value="web">Web</option><option value="ios">iOS</option><option value="android">Android</option>
      <option value="macos">macOS</option><option value="windows">Windows</option>
    </select></label>
    <button data-wb-rotate aria-label="Rotate device preview" hidden>Rotate</button>
    <button data-wb-theme="{theme}">Dark theme</button>{inspect}{more}
    <a class="ff-docs-link" href="{documentation}"{docs_target}>Documentation <span aria-hidden="true">↗</span></a>
  </div>
</header>"#
    )
}

pub const PROFILE: &str = r#"<section class="wb-profile" data-wb-profile hidden>
  <p data-wb-device-status role="status">Canvas preview</p>
  <div class="wb-device-frame"><canvas tabindex="0" aria-label="Interactive device preview"></canvas>
  <textarea class="wb-editor" aria-label="Device preview text input" tabindex="-1"></textarea></div>
</section>"#;

pub const PANELS: &str = r#"<section id="wb-docs" role="tabpanel" aria-labelledby="wb-docs-tab" class="wb-panel" hidden>
  <h2 data-wb-title>Story details</h2><p data-wb-summary-text></p>
  <dl><dt>Route</dt><dd><code data-wb-route-text></code></dd><dt>Category</dt><dd data-wb-category></dd>
  <dt>Story targets</dt><dd data-wb-targets></dd></dl><div data-wb-doc-libraries></div>
  <a data-wb-doc-link href="/libraries/storybook/" hidden>Storybook documentation ↗</a>
</section>
<section id="wb-checks" role="tabpanel" aria-labelledby="wb-checks-tab" class="wb-panel" hidden>
  <h2>Preview checks</h2><p>Check that this story rendered and that its interactive controls have accessible names.</p>
  <button data-wb-check>Run checks</button><output data-wb-check-output aria-live="polite"></output>
</section>
<section id="wb-agents" role="tabpanel" aria-labelledby="wb-agents-tab" class="wb-panel" hidden>
  <h2>Story context</h2><p>Copy the route and preview settings for a local agent session.</p>
  <pre data-wb-context></pre><button data-wb-copy>Copy context</button><output data-wb-copy-result aria-live="polite"></output>
</section>"#;

pub const CONTROLS: &str = r#"<aside class="wb-controls" id="wb-controls" aria-label="Story Controls" hidden>
  <div class="wb-controls-head"><h2>Controls</h2><button type="button" data-wb-reset>Reset controls</button></div>
  <div data-wb-presets class="wb-presets" aria-label="Variants"></div>
  <form data-wb-fields aria-label="Story parameters"></form>
  <div class="wb-control-links"><button type="button" data-wb-copy-link>Copy link</button><a data-wb-source hidden>Component API ↗</a></div>
  <output data-wb-control-status aria-live="polite"></output>
  <details class="wb-event-log"><summary>Actions</summary><ol data-wb-events></ol></details>
</aside>"#;
