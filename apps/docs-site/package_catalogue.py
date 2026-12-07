"""Inventory the crates that actually participate in the locked SDK workspace."""
from __future__ import annotations

from dataclasses import dataclass
import json
from pathlib import Path
import subprocess


GROUPS = (
    ("foundation", "Ядро и примитивы"),
    ("components", "Компоненты"),
    ("data", "Данные и сеть"),
    ("platform", "Платформы"),
    ("tools", "Инструменты"),
    ("apps", "Приложения Storybook"),
    ("examples", "Examples"),
)


@dataclass(frozen=True)
class Package:
    name: str
    version: str
    manifest: str
    group: str
    summary: str
    rustdoc: str | None

    @property
    def card(self):
        return f"/api/#{self.name}"


def load_packages(root, rustdoc, summaries):
    metadata = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--offline", "--no-deps", "--format-version", "1",
    ], cwd=root))
    members = set(metadata["workspace_members"])
    packages = []
    for package in metadata["packages"]:
        if package["id"] not in members:
            continue
        manifest = Path(package["manifest_path"]).relative_to(root)
        top, *rest = manifest.parts
        if top == "crates" and rest[0] in {"components", "data", "platform"}:
            group = rest[0]
        elif top in {"db", "files"}:
            group = "data"
        elif top in {"apps", "tools", "examples"}:
            group = top
        else:
            group = "foundation"
        name = package["name"]
        targets = sorted((target for target in package["targets"] if target["doc"]), key=lambda target: "bin" in target["kind"])
        folders = (target["name"].replace("-", "_") for target in targets)
        page = next((name for name in folders if (rustdoc / name / "index.html").is_file()), None)
        url = f"/api/rust/{page}/" if page else None
        summary = summaries.get(name) or package["description"] or name
        packages.append(Package(name, package["version"], manifest.as_posix(), group, summary, url))
    if len(packages) != len(members) or len({package.name for package in packages}) != len(packages):
        raise ValueError("Every Cargo workspace member must have a unique package entry")
    return tuple(sorted(packages, key=lambda package: package.name))
