import hashlib
from functools import lru_cache
import json
from pathlib import Path
import re
import shutil

from .common import ROOT, STATE, AgentError, local_file, name, read_json, run


@lru_cache(maxsize=8)
def sdk_version(workspace=ROOT):
    options = ["--no-deps"] if workspace == ROOT else []
    metadata = json.loads(run(["cargo", "metadata", "--locked", "--offline", *options, "--format-version", "1"], cwd=workspace).stdout)
    versions = {package["version"] for package in metadata["packages"] if package["name"] == "ffcrate"}
    if len(versions) != 1:
        raise AgentError("Could not infer a single FFCrate SDK version. Set --version explicitly.")
    return versions.pop()


def docs_root(root=None, version=None):
    root = Path(root or ROOT / "target/docs-site").resolve()
    return root / "agents" / name(version or sdk_version())


def catalog(root=None, version=None):
    folder = docs_root(root, version)
    try:
        manifest = read_json(folder / "catalog.json")
    except FileNotFoundError as error:
        raise AgentError(f"Build the documentation for {version or sdk_version()} first: scripts/build-docs.sh") from error
    if manifest.get("version") != (version or sdk_version()) or manifest.get("schema") != 1:
        raise AgentError("The catalogue does not match the requested SDK version")
    return manifest


def search(query="", kind=None, root=None, version=None, limit=20):
    manifest = catalog(root, version)
    terms = query.casefold().split()
    matches = []
    for group in ("components", "stories", "libraries", "guides", "migrations"):
        if kind and kind != group:
            continue
        for item in manifest.get(group, ()):
            headline = (item["id"] + " " + item["title"]).casefold()
            summary = " ".join(item.get(key, "") for key in ("summary", "category", "categoryLabel", "route")).casefold()
            if not all(term in headline or term in summary for term in terms):
                continue
            score = sum(3 if term in headline else 1 for term in terms)
            matches.append((-score, item["title"], {"kind": group, **item}))
    matches.sort(key=lambda item: item[:2])
    return {"version": manifest["version"], "total": len(matches),
            "items": [item for _, _, item in matches[:min(100, max(1, limit))]]}


def document(identifier, root=None, version=None, kind=None):
    folder = docs_root(root, version)
    if identifier == "index":
        return (folder / "index.md").read_text(encoding="utf-8")
    manifest = catalog(root, version)
    groups = (kind,) if kind else ("guides", "libraries", "components", "stories", "migrations")
    matches = [item for group in groups for item in manifest.get(group, ()) if item["id"] == identifier]
    if len(matches) != 1:
        raise AgentError(f"Expected one document named {identifier!r}, found {len(matches)}")
    return local_file(folder, matches[0]["markdown"]).read_text(encoding="utf-8")


def check(package="ffcrate", target=None, test=False, workspace=ROOT):
    command = ["cargo", "test" if test else "check", "--locked", "--offline",
               "--message-format=json"]
    if package:
        command.extend(["-p", name(package)])
    else:
        command.append("--workspace")
    if target:
        command.extend(["--target", name(target)])
    result = run(command, timeout=300, check=False, cwd=workspace)
    diagnostics = []
    for line in result.stdout.splitlines():
        try:
            packet = json.loads(line)
        except ValueError:
            continue
        if isinstance(packet, dict) and packet.get("reason") == "compiler-message":
            message = packet["message"]
            if message["level"] not in ("error", "warning"):
                continue
            primary = next((span for span in message["spans"] if span["is_primary"]), {})
            diagnostics.append({"level": message["level"], "message": message["message"],
                                "file": primary.get("file_name"), "line": primary.get("line_start"),
                                "column": primary.get("column_start"), "code": (message["code"] or {}).get("code")})
    mode = "test" if test else "check"
    log = STATE / "checks" / f"{package}-{target or 'host'}-{mode}.log"
    log.parent.mkdir(parents=True, exist_ok=True)
    log.write_bytes(result.stdout + b"\n" + result.stderr)
    return {"passed": result.returncode == 0, "package": package, "workspace": str(workspace), "mode": mode,
            "target": target, "diagnostics": diagnostics, "log": str(log)}


def dependency_check():
    result = run(["cargo", "metadata", "--locked", "--offline", "--all-features", "--format-version", "1"])
    metadata = json.loads(result.stdout)
    packages = {item["id"]: item for item in metadata["packages"]}
    graph = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    production = set()
    pending = list(metadata["workspace_members"])
    while pending:
        identifier = pending.pop()
        if identifier in production:
            continue
        production.add(identifier)
        pending.extend(dep["pkg"] for dep in graph[identifier]["deps"]
                       if any(edge["kind"] != "dev" for edge in dep["dep_kinds"]))
    external = sorted({packages[identifier]["name"] for identifier in production
                       if packages[identifier]["source"] or
                       not Path(packages[identifier]["manifest_path"]).is_relative_to(ROOT)})
    return {"passed": not external, "workspacePackages": len(metadata["workspace_members"]),
            "externalProductionPackages": external}


def artifact_report(path):
    artifact = Path(path).resolve()
    digest = hashlib.sha256()
    with artifact.open("rb") as source:
        for block in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(block)
    return {"path": str(artifact), "bytes": artifact.stat().st_size, "sha256": digest.hexdigest()}


def doctor(root=None, version=None, workspace=ROOT):
    from .session import adb
    selected = version or sdk_version(workspace)
    directory = docs_root(root, selected)
    return {"version": selected, "cargo": shutil.which("cargo"), "adb": adb(),
            "simctl": shutil.which("xcrun"), "node": shutil.which("node"),
            "catalogueAvailable": (directory / "catalog.json").is_file(), "catalogueDirectory": str(directory)}


def migration(package="ffcrate", workspace=ROOT):
    result = check(package, workspace=workspace)
    result["diagnostics"] = [item for item in result["diagnostics"] if
                             item["code"] == "deprecated" or "deprecated" in item["message"].casefold()]
    result["version"] = sdk_version(workspace)
    return result


def skills(package=None):
    if package:
        metadata = json.loads(run(["cargo", "metadata", "--offline", "--locked", "--format-version", "1"]).stdout)
        matches = [item for item in metadata["packages"] if item["name"] == package]
        if len(matches) != 1:
            raise AgentError("Select an unambiguous Cargo package")
        # Inspect declared text as data. The agent chooses what to load.
        item = matches[0]
        base = Path(item["manifest_path"]).parent
        declared = item.get("metadata", {}).get("ffcrate", {}).get("skills", [])
        paths = [local_file(base, relative) for relative in declared]
    else:
        base = ROOT.parent / "docs/ffcrate-agent-skills"
        paths = sorted(base.glob("*/SKILL.md"))
    return [{"name": path.parent.name, "path": str(path),
             "text": path.read_text(encoding="utf-8")} for path in paths if path.is_file()]
