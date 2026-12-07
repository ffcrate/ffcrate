#!/usr/bin/env python3
"""Verify the permissions selected for an application against its native declarations."""

import argparse
import plistlib
from pathlib import Path
import subprocess
import xml.etree.ElementTree as ET


def verify(platform, manifest, features, entitlements):
    workspace = Path(__file__).resolve().parents[1]
    output = subprocess.check_output(
        ["cargo", "run", "--quiet", "--offline", "--locked", "--target-dir", str(workspace / "target/native-manifest-tools"),
         "-p", "ffcrate-build-properties",
         "--", "requirements", platform, *features],
        cwd=workspace,
        text=True,
    )
    android = "{http://schemas.android.com/apk/res/android}"
    if platform == "android":
        xml = ET.parse(manifest)
        declared = {node.get(android + "name") for node in xml.findall("uses-permission")}
        filters = {
            action.get(android + "name")
            for group in xml.findall("./application/activity/intent-filter")
            if group.findall("data") and any(node.get(android + "name") == "android.intent.category.DEFAULT"
                                            for node in group.findall("category"))
            for action in group.findall("action")
        }
        configured = {
            "android:supportsPictureInPicture"
            for node in xml.findall("./application/activity")
            if node.get(android + "supportsPictureInPicture") == "true"
        }
        configured.update(node.get(android + "name") for node in xml.findall("./application/receiver/meta-data")
                          if node.get(android + "resource"))
        for kind in ("activity", "service", "receiver"):
            configured.update(f"{kind}:{node.get(android + 'name')}"
                              for node in xml.findall(f"./application/{kind}")
                              if node.get(android + "name"))
        configured.update(f"{kind}:{node.get(android + 'name')}"
                          for node in xml.findall("./application/service") if node.get(android + "name")
                          for kind in (node.get(android + "foregroundServiceType") or "").split("|") if kind)
        fields = {"permission": declared, "filter": filters, "configuration": configured}
    else:
        with manifest.open("rb") as stream:
            plist = plistlib.load(stream)
        usage = {key for key, value in plist.items() if isinstance(value, str) and value.strip()}
        signed = {}
        if entitlements:
            with entitlements.open("rb") as stream:
                signed = {key: value for key, value in plistlib.load(stream).items() if value}
        groups = signed.get("com.apple.security.application-groups", [])
        for capability, key in [("share-target", "FFCrateShareAppGroup"), ("widgets", "FFCrateWidgetAppGroup")]:
            if capability in features and plist.get(key) not in groups:
                usage.discard(key)
        fields = {"usage": usage, "entitlement": signed,
                  "configuration": {f"UIBackgroundModes:{mode}" for mode in plist.get("UIBackgroundModes", [])}}
    absent = [key for line in output.splitlines() for kind, key in [line.split(" ", 1)]
              if key not in fields.get(kind, set())]
    if absent:
        raise SystemExit("Missing application declarations: " + ", ".join(absent))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("platform", choices=("ios", "macos", "android"))
    parser.add_argument("manifest", type=Path)
    parser.add_argument("features", nargs="+")
    parser.add_argument("--entitlements", type=Path)
    args = parser.parse_args()
    verify(args.platform, args.manifest, args.features, args.entitlements)
