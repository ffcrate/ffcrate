import argparse
import json
from pathlib import Path
import sys

from . import mcp
from .common import APP_ID, AgentError, ROOT, STATE
from .migrate import migrate
from .operations import TOOLS, call
from .new_project import new_project
from .session import Session, launch


def configure(args):
    command = sys.executable
    argv = [str(ROOT / "tools/agent/ffcrate-agent")]
    for option in ("session", "docs", "version", "project"):
        value = getattr(args, option)
        if value:
            argv.extend(("--" + option, str(Path(value).resolve()) if option in ("docs", "project") else value))
    argv.append("mcp")
    if args.client == "codex":
        return "[mcp_servers.ffcrate]\ncommand = " + json.dumps(command) + "\nargs = " + json.dumps(argv)
    config = {"command": command, "args": argv}
    if args.client == "vscode":
        return {"servers": {"ffcrate": {"type": "stdio", **config}}}
    return {"mcpServers": {"ffcrate": config}}


def main(argv=None):
    parser = argparse.ArgumentParser(prog="ffcrate-agent", description="Local FFCrate development and UI verification")
    parser.add_argument("--session", help="Default debug session")
    parser.add_argument("--docs", help="Local generated documentation directory")
    parser.add_argument("--version", help="Documentation SDK version")
    parser.add_argument("--project", type=Path, help="Cargo project used for SDK detection and compiler diagnostics")
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("mcp", help="Serve MCP over stdio")
    commands.add_parser("tools", help="List tool contracts")
    commands.add_parser("sessions", help="List saved debug sessions")
    create = commands.add_parser("new", help="Create an application and its Storybook")
    create.add_argument("name", help="Cargo project name, such as inventory-app")
    create.add_argument("--directory", type=Path, help="New directory for the project")
    create.add_argument("--no-storybook", action="store_true", help="Create only the application")
    port = commands.add_parser("migrate", help="Inventory a JavaScript workspace and generate a Rust migration pilot")
    port.add_argument("source", type=Path, help="Repository or monorepo directory")
    port.add_argument("--package", type=Path, help="Inspect one member directory within the source")
    port.add_argument("--out", type=Path, help="New directory for a separate, buildable Cargo workspace")
    port.add_argument("--typescript", type=Path, help="Use this TypeScript package or lib/typescript.js")
    start = commands.add_parser("launch", help="Install or attach a debug Storybook")
    start.add_argument("platform", choices=("ios", "android", "macos", "windows", "web"))
    start.add_argument("--device", help="Device ID, or local Chromium DevTools port for web")
    start.add_argument("--artifact", help="App, APK, executable, or local Storybook URL")
    start.add_argument("--app-id", default=APP_ID, help="Bundle or package ID for a native mobile app")
    start.add_argument("--activity", default="dev.ffcrate.MobileActivity", help="Android launcher activity class")
    config = commands.add_parser("config", help="Print configuration for an installed agent")
    config.add_argument("client", choices=("codex", "claude", "cursor", "vscode"))
    invoke = commands.add_parser("call", help="Call any tool from the command line")
    invoke.add_argument("tool", choices=tuple(TOOLS))
    invoke.add_argument("--args", default="{}", help="JSON object of tool arguments")
    test = commands.add_parser("test", help="Replay a UI scenario")
    test.add_argument("scenario", help="chat-composer or a workspace-relative JSON path")
    inspect = commands.add_parser("inspect", help="Inspect a debug session")
    inspect.add_argument("--details", action="store_true", help="Include component and hook data")
    inspect.add_argument("--window", default="0")
    search = commands.add_parser("search", help="Search version-matched docs and stories")
    search.add_argument("query", nargs="?", default="")
    search.add_argument("--kind", choices=("components", "stories", "libraries", "guides", "migrations"))
    search.add_argument("--limit", type=int, default=20)
    document = commands.add_parser("doc", help="Read a version-matched page")
    document.add_argument("id", nargs="?", default="index")
    document.add_argument("--kind", choices=("components", "stories", "libraries", "guides", "migrations"))
    commands.add_parser("doctor", help="Check local tool availability")
    args = parser.parse_args(argv)
    try:
        if args.project is not None:
            args.project = args.project.resolve(strict=True)
            if not (args.project / "Cargo.toml").is_file():
                raise AgentError("Select a directory with Cargo.toml")
        if args.command == "mcp":
            mcp.serve(sys.stdin.buffer, sys.stdout, args)
            return 0
        if args.command == "tools":
            result = {"tools": [tool.describe(name) for name, tool in TOOLS.items()]}
        elif args.command == "new":
            result = new_project(args.name, args.directory, not args.no_storybook)
        elif args.command == "migrate":
            result = migrate(args.source, args.package, args.out, args.typescript)
        elif args.command == "sessions":
            result = [Session.read(path.stem).public() for path in sorted((STATE / "sessions").glob("*.json"))]
        elif args.command == "launch":
            result = launch(args.platform, args.device, args.artifact, args.app_id, args.activity)
        elif args.command == "config":
            result = configure(args)
        elif args.command == "inspect":
            result = call("ffcrate_inspect", {"details": args.details, "window": args.window}, args)
        elif args.command == "test":
            result = call("ffcrate_test", {"scenario": args.scenario}, args)
        elif args.command == "search":
            fields = {"query": args.query, "limit": args.limit}
            if args.kind:
                fields["kind"] = args.kind
            result = call("ffcrate_catalog", fields, args)
        elif args.command == "doc":
            fields = {"id": args.id}
            if args.kind:
                fields["kind"] = args.kind
            result = call("ffcrate_docs", fields, args)["markdown"]
        elif args.command == "doctor":
            result = call("ffcrate_doctor", {}, args)
        else:
            result = call(args.tool, json.loads(args.args), args)
        print(result if isinstance(result, str) else json.dumps(result, indent=2, ensure_ascii=False, allow_nan=False))
        return int(isinstance(result, dict) and result.get("passed") is False)
    except (AgentError, OSError, ValueError, KeyError) as error:
        print(f"ffcrate-agent: {error}", file=sys.stderr)
        return 1
