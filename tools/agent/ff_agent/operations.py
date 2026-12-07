from dataclasses import dataclass

from . import project, reports
from .authoring import audit_accessibility, map_design, scaffold
from .common import AgentError, ROOT, local_file, read_json
from .scenarios import perform, replay, wait_for
from .session import Session


@dataclass(frozen=True)
class Tool:
    description: str
    fields: dict
    required: tuple = ()
    mutating: bool = False

    def describe(self, name):
        return {"name": name, "description": self.description,
                "inputSchema": {"type": "object", "properties": self.fields,
                                "required": list(self.required), "additionalProperties": False},
                "annotations": {"readOnlyHint": not self.mutating, "openWorldHint": False}}

    def validate(self, args):
        if not isinstance(args, dict):
            raise AgentError("Tool arguments must be an object")
        unknown = set(args) - self.fields.keys()
        missing = set(self.required) - args.keys()
        if unknown or missing:
            raise AgentError(f"Unknown arguments {sorted(unknown)}. Missing arguments {sorted(missing)}")
        for key, value in args.items():
            validate_field(key, value, self.fields[key])


def validate_field(key, value, schema):
    types = {"string": str, "object": dict, "array": list, "boolean": bool, "integer": int}
    if schema.get("type") in types and type(value) is not types[schema["type"]]:
        raise AgentError(f"{key} must have type {schema['type']}")
    if "enum" in schema and value not in schema["enum"]:
        raise AgentError(f"Unknown {key}: {value!r}")
    if isinstance(value, dict):
        if len(value) < schema.get("minProperties", 0):
            raise AgentError(f"Provide at least one field for {key}")
        properties = schema.get("properties", {})
        if schema.get("additionalProperties") is False and value.keys() - properties.keys():
            raise AgentError(f"Unexpected field in {key}")
        for field in value.keys() & properties.keys():
            validate_field(f"{key}.{field}", value[field], properties[field])
    if isinstance(value, list) and "items" in schema:
        if len(value) > schema.get("maxItems", len(value)):
            raise AgentError(f"Too many entries for {key}")
        for index, item in enumerate(value):
            validate_field(f"{key}[{index}]", item, schema["items"])


TEXT = {"type": "string"}
LIMIT = {"type": "integer"}
PATHS = {"type": "array", "items": TEXT, "maxItems": 24}
SESSION = {"session": TEXT, "window": TEXT}
GROUP = {"type": "string", "enum": ["components", "stories", "libraries", "guides", "migrations"]}
SELECTOR = {"type": "object", "properties": {"id": TEXT, "role": TEXT, "name": TEXT},
            "additionalProperties": False, "minProperties": 1}
BOOL = {"type": "boolean"}
EXPECT = {"type": "object", "properties": {"selector": SELECTOR, "route": TEXT, "value": TEXT, "focused": BOOL,
          "enabled": BOOL, "aboveKeyboard": BOOL, "presented": BOOL,
          "keyboard": {"type": "string", "enum": ["shown", "hidden"]}},
          "additionalProperties": False, "minProperties": 1}

TOOLS = {
    "ffcrate_catalog": Tool("Find version-matched stories, UI components, libraries and migration guides.",
                           {"query": TEXT, "kind": GROUP, "limit": LIMIT}),
    "ffcrate_docs": Tool("Read one complete version-matched Markdown page. Use index for the overview.",
                        {"id": TEXT, "kind": GROUP}, ("id",)),
    "ffcrate_tokens": Tool("Read the installed SDK's semantic palette with light and dark values.", {}),
    "ffcrate_windows": Tool("List application windows in the selected debug session.", SESSION),
    "ffcrate_inspect": Tool("Inspect the presented semantic tree, live props, hooks, render changes and diagnostics.",
                           {**SESSION, "details": {"type": "boolean"}}),
    "ffcrate_find": Tool("Find exactly one presented element by semantic role, name or ID.",
                        {**SESSION, "selector": SELECTOR}, ("selector",)),
    "ffcrate_open_story": Tool("Open a Storybook route through normal application routing.",
                              {**SESSION, "route": TEXT}, ("route",), True),
    "ffcrate_preview": Tool("Open a story from the installed catalogue and return its rendered tree and screenshot after its heading is visible.",
                           {**SESSION, "id": TEXT}, ("id",), True),
    "ffcrate_ui": Tool("Send input through the debug UI. For tap, focus, activate, swipe and semantic scrolling use a selector.",
                      {**SESSION, "op": {"type": "string", "enum": [
                          "tap", "focus", "activate", "type", "key", "keyboard", "swipe", "scroll-forward", "scroll-backward"]},
                       "selector": SELECTOR, "text": TEXT, "key": TEXT, "state": TEXT, "direction": TEXT},
                      ("op",), True),
    "ffcrate_wait": Tool("Wait for a presented element and keyboard or value assertions.",
                        {**SESSION, "expect": EXPECT}, ("expect",)),
    "ffcrate_screenshot": Tool("Return a screenshot of the selected application on the actual device or browser.",
                              {**SESSION, "name": TEXT}, (), True),
    "ffcrate_edit_hook": Tool("Edit an explicitly inspectable hook using its Rust type.",
                             {**SESSION, "component": TEXT, "hook": TEXT, "value": TEXT},
                             ("component", "hook", "value"), True),
    "ffcrate_reload": Tool("Apply the latest staged Fast Refresh module and reevaluate the current scene.",
                          SESSION, (), True),
    "ffcrate_trace": Tool("Start or stop a performance trace. Stop returns an artifact path.",
                         {**SESSION, "state": {"type": "string", "enum": ["start", "stop"]}}, ("state",), True),
    "ffcrate_test": Tool("Run a repeatable, ordered UI scenario and save evidence.",
                        {**SESSION, "scenario": TEXT}, ("scenario",), True),
    "ffcrate_accessibility": Tool("Check rendered controls for accessible names, duplicate IDs and invalid focus.",
                                 SESSION),
    "ffcrate_element_context": Tool("Get a selected element, matching component state, source and recent commits.",
                                   {**SESSION, "selector": SELECTOR}, ("selector",)),
    "ffcrate_check": Tool("Run Cargo check or test and collect structured compiler errors.",
                         {"package": TEXT, "target": TEXT, "test": {"type": "boolean"}}, (), True),
    "ffcrate_release_dependencies": Tool("Check the locked normal and build dependency graph.", {}),
    "ffcrate_migrations": Tool("Find deprecation diagnostics against the installed SDK.", {"package": TEXT}, (), True),
    "ffcrate_build_artifact": Tool("Return size and SHA-256 for a build or signed OTA artifact under the workspace.",
                                  {"path": TEXT}, ("path",)),
    "ffcrate_verify": Tool("Write a local CI report covering release dependencies, artifacts, replay evidence and optional package tests.",
                           {"replays": PATHS, "artifacts": PATHS, "output": TEXT, "package": TEXT}, (), True),
    "ffcrate_evaluate": Tool("Aggregate replay results by platform and scenario without mixing failing samples into timing statistics.",
                             {"reports": PATHS, "baseline": PATHS}, ("reports",)),
    "ffcrate_trace_summary": Tool("Summarize a local FFCrate trace by phase, memory, view and thread counters.",
                                  {"path": TEXT}, ("path",)),
    "ffcrate_crash_report": Tool("Read a local Apple, Android, Sentry or FFCrate crash export. Optionally resolve exact-build native symbols.",
                                 {"path": TEXT, "symbols": TEXT}, ("path",)),
    "ffcrate_scaffold": Tool("Generate a JSX screen, story, or typed form from FFCrate APIs.",
                            {"kind": {"type": "string", "enum": ["screen", "story", "form"]}, "name": TEXT},
                            ("kind", "name")),
    "ffcrate_map_design": Tool("Map a local Figma JSON export to existing FFCrate components and color roles.",
                              {"input": TEXT, "mapping": TEXT}, ("input", "mapping")),
    "ffcrate_skills": Tool("Discover framework recipes or a package's explicitly declared local skills.", {"package": TEXT}),
    "ffcrate_doctor": Tool("Report local CLI, SDK and documentation availability.", {}),
}


def scenario_file(file):
    if file in ("chat-composer", "counter"):
        return ROOT / "tools/agent/scenarios" / (file + ".json")
    return local_file(ROOT, file)


def call(name, args, context):
    if name not in TOOLS:
        raise AgentError(f"Unknown tool {name!r}")
    TOOLS[name].validate(args)
    workspace = getattr(context, "project", None) or ROOT
    docs_version = getattr(context, "version", None)
    if name in ("ffcrate_catalog", "ffcrate_docs", "ffcrate_tokens", "ffcrate_map_design", "ffcrate_preview"):
        docs_version = docs_version or project.sdk_version(workspace)
    if name == "ffcrate_catalog":
        return project.search(args.get("query", ""), args.get("kind"), context.docs, docs_version, args.get("limit", 20))
    if name == "ffcrate_docs":
        return {"markdown": project.document(args["id"], context.docs, docs_version, args.get("kind"))}
    if name == "ffcrate_tokens":
        manifest = project.catalog(context.docs, docs_version)
        return {"version": manifest["version"], "tokens": manifest["tokens"]}
    if name == "ffcrate_check":
        return project.check(args.get("package", "ffcrate" if workspace == ROOT else None), args.get("target"),
                             args.get("test", False), workspace)
    if name == "ffcrate_release_dependencies":
        return project.dependency_check()
    if name == "ffcrate_migrations":
        return project.migration(args.get("package", "ffcrate" if workspace == ROOT else None), workspace)
    if name == "ffcrate_build_artifact":
        return project.artifact_report(local_file(ROOT, args["path"]))
    if name == "ffcrate_verify":
        return reports.verification(args.get("replays", []), args.get("artifacts", []),
                                    args.get("output", "verification"), args.get("package"))
    if name == "ffcrate_evaluate":
        if "baseline" in args:
            return reports.compare_replays(args["reports"], args["baseline"])
        return reports.evaluation(args["reports"])
    if name == "ffcrate_trace_summary":
        return reports.trace_summary(args["path"])
    if name == "ffcrate_crash_report":
        return reports.crash_report(args["path"], args.get("symbols"))
    if name == "ffcrate_scaffold":
        return {"rust": scaffold(args["kind"], args["name"])}
    if name == "ffcrate_map_design":
        manifest = project.catalog(context.docs, docs_version)
        return map_design(args["input"], args["mapping"], manifest["tokens"])
    if name == "ffcrate_skills":
        return {"skills": project.skills(args.get("package"))}
    if name == "ffcrate_doctor":
        return project.doctor(context.docs, docs_version, workspace)
    identifier = args.get("session") or context.session
    if not identifier:
        raise AgentError("Select a launched debug session")
    session = Session.read(identifier)
    window = args.get("window", "0")
    if name == "ffcrate_windows":
        return session.rpc("windows")
    if name == "ffcrate_inspect":
        snapshot = session.snapshot(window)
        if not args.get("details") and snapshot.get("devtools"):
            snapshot["devtools"].pop("components", None)
        return snapshot
    if name == "ffcrate_find":
        return session.select(args["selector"], window)
    if name == "ffcrate_open_story":
        return {"accepted": session.rpc("open", window, args["route"])}
    if name == "ffcrate_preview":
        catalogue = project.catalog(context.docs, docs_version)
        running_version = session.record.get("sdkVersion")
        if running_version and running_version != catalogue["version"]:
            raise AgentError(f"The running SDK is {running_version}; use its documentation catalogue")
        story = next((story for story in catalogue["stories"] if story["id"] == args["id"]), None)
        if story is None or session.public()["platform"] not in story["platforms"]:
            raise AgentError("This story is not available on the selected platform")
        session.rpc("open", window, story["route"])
        _, snapshot = wait_for(session, {"selector": {"role": "Heading", "name": story["title"]}}, window)
        return {"story": story, "preview": snapshot, **session.screenshot("preview-" + story["id"], window)}
    if name == "ffcrate_ui":
        return {"accepted": perform(session, args, window)}
    if name == "ffcrate_wait":
        element, snapshot = wait_for(session, args["expect"], window)
        return {"element": element, "keyboardInset": snapshot["keyboardInset"], "viewport": snapshot["viewport"]}
    if name == "ffcrate_screenshot":
        return session.screenshot(args.get("name", "screenshot"), window)
    if name == "ffcrate_edit_hook":
        return {"accepted": session.rpc("edit-hook", window, args["component"], args["hook"], args["value"])}
    if name == "ffcrate_reload":
        return session.rpc("reload", window)
    if name == "ffcrate_trace":
        result = perform(session, {"op": "trace", "state": args["state"]}, window)
        return result if isinstance(result, dict) else {"recording": True}
    if name == "ffcrate_test":
        return replay(session, read_json(scenario_file(args["scenario"])), window)
    if name == "ffcrate_accessibility":
        return audit_accessibility(session.snapshot(window))
    if name == "ffcrate_element_context":
        snapshot = session.snapshot(window)
        element = session.select(args["selector"], window, snapshot)
        details = snapshot.get("devtools") or {}
        keys = {element["id"]}
        elements = {item["id"]: item for item in snapshot["elements"]}
        parent = element["parent"]
        while parent in elements and parent not in keys:
            keys.add(parent)
            parent = elements[parent]["parent"]
        all_rows = details.get("components", [])
        matching = [row for row in all_rows if row["key"] in keys or row.get("domId") in keys]
        identities = {row["identity"] for row in matching}
        ancestry = {row["path"] for row in matching if row.get("path")}
        rows = [row for row in all_rows if row["identity"] in identities or row.get("path") and row["kind"] == "component" and
                any(path == row["path"] or path.startswith(row["path"] + ".") for path in ancestry)]
        return {"element": element, "components": rows, "commits": details.get("commits", [])[:4], "route": snapshot["route"]}
    raise AgentError(f"Unknown tool {name!r}")
