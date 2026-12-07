"""Inventory JavaScript workspaces and emit a separate FFCrate pilot."""

import json
import os
from pathlib import Path
import re
import shutil

from .common import AgentError, ROOT, read_json, run


GUIDES = {
    "react": "react", "react-dom": "react", "react-native": "react-native", "expo": "expo",
    "next": "nextjs", "nuxt": "nuxt", "vue": "vue", "@angular/core": "angular",
    "svelte": "svelte", "@sveltejs/kit": "svelte", "solid-js": "solidjs",
    "electron": "electron", "@tauri-apps/api": "tauri", "@ionic/react": "ionic",
    "@ionic/angular": "ionic", "@ionic/vue": "ionic", "@capacitor/core": "ionic",
}
PORTABLE = {"react", "react-native", "expo", "nextjs"}
LIBRARIES = {
    "axios": ("react", "axios"), "react-router": ("react", "react-router"),
    "react-router-dom": ("react", "react-router"), "@tanstack/react-query": ("react", "tanstack-query"),
    "react-hook-form": ("react", "react-hook-form"), "@reduxjs/toolkit": ("react", "redux-toolkit"),
    "zustand": ("react", "zustand"), "react-native-gesture-handler": ("react-native", "gesture-handler"),
    "react-native-reanimated": ("react-native", "reanimated"), "expo-router": ("expo", "expo-router"),
    "@react-navigation/native": ("react-native", "react-navigation"),
    "vue-router": ("vue", "vue-router"), "pinia": ("vue", "pinia"),
    "@angular/router": ("angular", "angular-router"), "rxjs": ("angular", "rxjs"),
}
SKIP = {
    "node_modules", "vendor", "target", "dist", "build", "coverage", "Pods", "DerivedData",
    "storybook-static", "out", "fixtures", "__tests__", "__mocks__",
}
MAX_FILES = 8_000
MAX_SOURCE = 1_000_000


def inventory(root, selected):
    packages, candidates, notices = {}, [], []
    for folder, directories, files in os.walk(selected):
        path = Path(folder)
        directories[:] = sorted(
            name for name in directories
            if not name.startswith(".") and name not in SKIP and not (path / name).is_symlink()
        )
        manifest = path / "package.json"
        if "package.json" in files and not manifest.is_symlink():
            try:
                data = read_json(manifest)
                dependencies = {
                    name for field in ("dependencies", "devDependencies", "peerDependencies", "optionalDependencies")
                    for name in (data.get(field) or {}) if isinstance(name, str)
                }
            except (AgentError, OSError, TypeError, ValueError, AttributeError) as error:
                notices.append({"path": manifest.relative_to(root).as_posix(), "reason": str(error)})
                data, dependencies = {}, set()
            packages[path] = {
                "path": path.relative_to(root).as_posix(),
                "name": str(data.get("name") or path.name),
                "ecosystems": sorted({GUIDES[name] for name in dependencies if name in GUIDES}),
                "libraries": [
                    {"package": name, "guide": "/migrate/" + "/".join(LIBRARIES[name]) + "/"}
                    for name in sorted(dependencies & LIBRARIES.keys())
                ],
            }
        owner = next((base for base in (path, *path.parents) if base in packages), None)
        if owner is None or not PORTABLE.intersection(packages[owner]["ecosystems"]):
            continue
        for name in sorted(files):
            source = path / name
            if source.suffix not in {".tsx", ".jsx", ".js"} or name.startswith(".") or source.is_symlink():
                continue
            relative = source.relative_to(root).as_posix()
            if re.search(r"\.(?:test|spec|stories|config)\.[jt]sx?$", name):
                continue
            if len(candidates) >= MAX_FILES:
                raise AgentError(f"Too many source files. Pass --package to scan a smaller workspace member ({MAX_FILES} files).")
            if source.stat().st_size > MAX_SOURCE:
                notices.append({"path": relative, "reason": "Source exceeds the migration size limit"})
                continue
            candidates.append({"path": relative, "package": packages[owner]["path"]})
    return list(packages.values()), candidates, notices


def typescript_path(root, supplied):
    locations = []
    if supplied is not None:
        locations.append(supplied.resolve())
    else:
        locations += [base / "node_modules/typescript/lib/typescript.js" for base in (root, *root.parents)]
        if installed := shutil.which("tsc"):
            locations.append(Path(installed).resolve().parents[1] / "lib/typescript.js")
    for path in locations:
        if path.is_dir():
            path = path / "lib/typescript.js"
        if path.is_file():
            return path.resolve()
    if supplied is not None:
        raise AgentError("TypeScript was not found at --typescript. Pass a TypeScript package directory or lib/typescript.js.")
    return None


def write_pilot(destination, packages, converted, report):
    package_info = {package["path"]: package for package in packages}
    grouped = {}
    for component in converted:
        grouped.setdefault(component["package"], []).append(component)
    if not grouped:
        raise AgentError("No complete components can be generated. Run without --out to inspect the migration report.")

    template = (ROOT / "tools/agent/templates/migration/main.rs").read_text(encoding="utf-8")
    files, members = {}, []
    for index, (package, components) in enumerate(grouped.items(), 1):
        stem = re.sub(r"[^a-z0-9]+", "-", package_info[package]["name"].lower()).strip("-")[:40]
        name = f"pilot-{index}-{stem or 'app'}"
        member = f"apps/{name}"
        members.append(member)
        sdk = Path(os.path.relpath(ROOT, destination / member)).as_posix()
        files[member + "/Cargo.toml"] = (
            f'[package]\nname = "{name}"\nversion = "0.1.0"\nedition = "2024"\n\n'
            f'[dependencies]\nffcrate = {{ path = {json.dumps(sdk, ensure_ascii=False)} }}\n'
        )
        scenes = []
        for number, component in enumerate(components):
            files[f"{member}/src/scene_{number}.rs"] = component.pop("rust")
            scenes.append(f"mod scene_{number};")
            component["generated"] = f"{member}/src/scene_{number}.rs"
        lines = [
            f"    ({json.dumps(component['name'], ensure_ascii=False)}, scene_{number}::view),"
            for number, component in enumerate(components)
        ]
        files[member + "/src/main.rs"] = "\n".join(scenes) + "\n\n" + template.replace("    // generated scenes", "\n".join(lines))
    files["Cargo.toml"] = '[workspace]\nresolver = "3"\nmembers = ' + json.dumps(members) + "\n"
    files[".gitignore"] = "/target/\n"
    run_commands = "\n".join(f"cargo run --offline --package {Path(member).name}" for member in members)
    files["README.md"] = (
        "# FFCrate migration pilot\n\nEach desktop app previews the components migrated from one source package. "
        "See migration-report.json for original locations and items requiring a manual port.\n\n"
        f"```sh\ncargo check --offline --workspace\n{run_commands}\n```\n"
    )
    report["output"] = str(destination)
    files["migration-report.json"] = json.dumps(report, ensure_ascii=False, indent=2) + "\n"
    destination.mkdir(parents=True, exist_ok=False)
    for relative, content in files.items():
        file = destination / relative
        file.parent.mkdir(parents=True, exist_ok=True)
        with file.open("x", encoding="utf-8") as stream:
            stream.write(content)


def migrate(source, member=None, output=None, typescript=None):
    root = source.resolve(strict=True)
    if not root.is_dir():
        raise AgentError("Select a repository or workspace directory")
    selected = (root / member).resolve(strict=True) if member else root
    if not selected.is_relative_to(root) or not selected.is_dir():
        raise AgentError("--package must point to a member directory within the source workspace")
    destination = output.resolve() if output is not None else None
    if destination is not None and (destination.is_relative_to(root) or destination.exists() or output.is_symlink()):
        raise AgentError("--out must be a new directory outside the source workspace")
    packages, files, notices = inventory(root, selected)
    compiler = typescript_path(root, typescript)
    converted, manual = [], []
    if files and compiler is not None:
        payload = json.dumps({"root": str(root), "files": files}).encode()
        helper = ROOT / "tools/agent/migrate-react.cjs"
        result = run(["node", helper, compiler], data=payload, cwd=ROOT, timeout=90)
        scans = json.loads(result.stdout)
        converted, manual = scans["converted"], scans["manual"]
    elif files:
        notices.append({"path": ".", "reason": "TypeScript unavailable. Use --typescript to inspect and convert JSX."})
        if output is not None:
            raise AgentError("TypeScript is required for --out. Use --typescript or install TypeScript in the source workspace.")
    report = {
        "source": str(root), "workspace": packages, "filesDiscovered": len(files),
        "filesAnalyzed": len(files) if compiler is not None else 0,
        "converted": converted, "manual": manual, "notices": notices,
    }
    if destination is not None:
        write_pilot(destination, packages, converted, report)
    else:
        for component in converted:
            component.pop("rust")
    return report
