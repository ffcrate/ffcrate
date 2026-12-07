#!/usr/bin/env python3
"""Convert downloaded primary-source indexes into a reviewable offline snapshot."""
import argparse
from html import unescape
import json
from pathlib import Path
import re
from urllib.parse import urljoin

FLUTTER = "https://api.flutter.dev/"
SWM = "https://swmansion.com/products/"


def clean(value):
    return " ".join(unescape(re.sub(r"<[^>]+>", "", value)).split())


def slug(value):
    return re.sub(r"[^a-z0-9]+", "-", value.casefold()).strip("-")


def record(source, key, title, group, url, package=""):
    return dict(source=source, key=key, title=title, group=group, url=url, package=package)


def expo_entries(raw):
    markdown = (raw / "expo-sdk.md").read_text()
    version = re.search(r"Reference \((v[\d.]+)\)", markdown)[1]
    group = "SDK"
    rows = []
    documented = set()
    for line in markdown.splitlines():
        if line == "</AgentInstructions>" and rows:
            break
        if line.startswith("### "):
            group = line[4:]
        match = re.match(r"^- \[([^\]]+)\]\((https://docs\.expo\.dev/versions/latest/sdk/[^)]+)\)$", line)
        if not match:
            continue
        name, url = match.groups()
        key = url.split("/sdk/", 1)[1].removesuffix(".md")
        package = name if name.startswith(("@", "react-native-")) else ""
        if "/" not in key and group != "Third-party libraries":
            package = {
                "ui": "@expo/ui", "av": "expo-av", "application": "expo-application",
                "filesystem": "expo-file-system", "securestore": "expo-secure-store",
                "filesystem-legacy": "expo-file-system", "media-library-legacy": "expo-media-library",
                "devicemotion": "expo-sensors", "accelerometer": "expo-sensors",
                "barometer": "expo-sensors", "gyroscope": "expo-sensors",
                "magnetometer": "expo-sensors", "pedometer": "expo-sensors",
                "lightsensor": "expo-sensors", "speech": "expo-speech",
                "imagemanipulator": "expo-image-manipulator", "imagepicker": "expo-image-picker",
                "webbrowser": "expo-web-browser", "storereview": "expo-store-review",
                "intentlauncher": "expo-intent-launcher",
                "third-party-overview": "",
            }.get(key, "expo-" + key)
            documented.add(package)
        path = key.split("/")
        if len(path) > 1:
            parents = [item.replace("-", " ").title() for item in path[:-1]]
            name = " / ".join((*parents, name))
        if key == "router":
            name = "Expo Router"
        elif key == "ui":
            name = "Expo UI"
        elif key == "third-party-overview":
            continue
        rows.append(record("expo", key, name, group, url.removesuffix(".md"), package))

    for module in read_json(raw, "expo-packages.json"):
        name = module["name"]
        if module["type"] == "dir" and name not in documented:
            rows.append(record("expo", f"package/{name}", name, "Репозиторий Expo",
                               module["html_url"], name))
    for key, title, url in (
        ("cli", "Expo CLI", "https://docs.expo.dev/more/expo-cli/"),
        ("create", "Create Expo App", "https://docs.expo.dev/more/create-expo/"),
        ("go", "Expo Go", "https://expo.dev/go"),
        ("snack", "Snack", "https://snack.expo.dev/"),
        ("orbit", "Expo Orbit", "https://expo.dev/orbit"),
        ("mcp", "Expo MCP", "https://docs.expo.dev/mcp/"),
        ("build", "Expo Build", "https://docs.expo.dev/build/introduction/"),
        ("submit", "Expo Submit", "https://docs.expo.dev/submit/introduction/"),
        ("update", "Expo Update", "https://docs.expo.dev/eas-update/introduction/"),
        ("hosting", "Expo Hosting", "https://docs.expo.dev/eas/hosting/introduction/"),
        ("workflows", "Expo Workflows", "https://docs.expo.dev/eas/workflows/introduction/"),
        ("observe", "Expo Observe", "https://expo.dev/observe"),
        ("launch", "Expo Launch", "https://launch.expo.dev/"),
        ("simulators", "Expo Simulators", "https://expo.dev/simulators"),
        ("eas-cli", "EAS CLI", "https://docs.expo.dev/eas/cli/"),
        ("expo-modules-api", "Expo Modules API", "https://docs.expo.dev/modules/overview/"),
        ("development-builds", "Development builds", "https://docs.expo.dev/develop/development-builds/introduction/"),
    ):
        rows.append(record("expo", "tool/" + key, title, "Сервисы и инструменты", url))
    return version, rows


def flutter_entries(raw):
    html = (raw / "flutter-sdk.html").read_text()
    catalog = html[html.index("<h2>Libraries</h2>"):]
    rows = {}
    current = ""
    for match in re.finditer(r"<h2>(.*?)</h2>|<dt\b[^>]*>(.*?)</dt>", catalog, re.S):
        if match[1]:
            current = clean(match[1])
            continue
        term = re.search(r'<a\b[^>]+href="([^"]+)"[^>]*>(.*?)</a>', match[2], re.S)
        if not term:
            continue
        url = urljoin(FLUTTER, unescape(term[1]))
        title = clean(re.sub(r"<span\b[^>]*>.*?</span>", "", term[2], flags=re.S))
        if title and url.startswith(("https://api.flutter.dev/", "https://pub.dev/")) and url not in rows:
            key = "sdk/" + slug(title)
            group = "Библиотеки SDK" if current in ("Libraries", "Dart") else "Пакеты из SDK"
            rows[url] = record("flutter", key, title, group, url)
    tree = read_json(raw, "flutter-packages.json")
    if tree.get("truncated"):
        raise ValueError("Flutter repository response is truncated")
    for entry in tree["tree"]:
        path = entry["path"]
        if not re.fullmatch(r"packages/[^/]+(?:/[^/]+)?/pubspec\.yaml", path):
            continue
        folder = path.removesuffix("/pubspec.yaml")
        title = folder.rsplit("/", 1)[-1]
        if title in {"example", "test", "example_ios"}:
            continue
        url = "https://github.com/flutter/packages/tree/main/" + folder
        rows[url] = record("flutter", "package/" + title, title, "Официальные пакеты", url)
    for key, title, url in (
        ("cli", "Flutter CLI", "https://docs.flutter.dev/reference/flutter-cli"),
        ("devtools", "Flutter DevTools", "https://docs.flutter.dev/tools/devtools"),
        ("inspector", "Flutter Inspector", "https://docs.flutter.dev/tools/devtools/inspector"),
        ("widgets", "Flutter Widget Catalog", "https://docs.flutter.dev/ui/widgets"),
        ("hot-reload", "Hot Reload", "https://docs.flutter.dev/tools/hot-reload"),
        ("web", "Flutter web", "https://docs.flutter.dev/platform-integration/web"),
        ("desktop", "Flutter desktop", "https://docs.flutter.dev/platform-integration/desktop"),
        ("dartpad", "DartPad", "https://dartpad.dev/"),
    ):
        rows[url] = record("flutter", "tool/" + key, title, "Инструменты", url)
    return tree["sha"], list(rows.values())


def swm_entries(raw):
    html = (raw / "swm-products.html").read_text()
    headings = list(re.finditer(r"<(h[23])\b[^>]*>(.*?)</\1>", html, re.S))
    rows, product_repos = [], set()
    for headline, following in zip(headings, headings[1:]):
        title = clean(headline[2])
        if headline[1] == "h2":
            if title.startswith("Contact"):
                break
            group = title
            continue
        links = re.findall(r'<a\b[^>]+href="([^"]+)"[^>]*>(.*?)</a>', html[headline.end():following.start()], re.S)
        urls = [urljoin(SWM, unescape(href)) for href, _ in links if href.startswith("https://")]
        product_repos.update(url.casefold().rstrip("/") for url in urls if "github.com/" in url)
        link = next((url for url in urls if "github.com/" not in url), urls[0] if urls else SWM)
        rows.append(record("swm", "product/" + slug(title), title, group, link))
    if len(rows) < 28:
        raise ValueError("Software Mansion product extraction appears incomplete")
    by_url = set()
    for file in ("swm-repos-1.json", "swm-repos-2.json", "swm-labs.json", "swm-labs-2.json"):
        repos = read_json(raw, file)
        for repo in repos:
            link = repo["html_url"]
            if repo["fork"] or repo["archived"] or link.casefold() in product_repos or link in by_url:
                continue
            if repo["name"] in {".github", "software-mansion.github.io"}:
                continue
            by_url.add(link)
            family = "Software Mansion Labs" if "labs" in repo["owner"]["login"] else "Открытые репозитории"
            rows.append(record("swm", "repo/" + repo["full_name"].casefold(), repo["name"], family, link))
    return rows


def read_json(raw, file):
    return json.loads((raw / file).read_text())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("indexes", type=Path)
    parser.add_argument("date", help="Snapshot date in YYYY-MM-DD format")
    args = parser.parse_args()
    version, expo = expo_entries(args.indexes)
    sha, flutter = flutter_entries(args.indexes)
    swm = swm_entries(args.indexes)
    rows = expo + flutter + swm
    keys = {(item["source"], item["key"]) for item in rows}
    if len(keys) != len(rows):
        duplicates = [key for key in keys if sum((row["source"], row["key"]) == key for row in rows) > 1]
        raise ValueError(f"Duplicate reference keys: {duplicates}")
    snapshot = Path(__file__).with_name("data") / "references.json"
    with snapshot.open("w", encoding="utf-8") as out:
        out.write(json.dumps({"date": args.date, "expo": version, "flutter_commit": sha}, ensure_ascii=False)[:-1])
        out.write(',\n "entries": [\n')
        out.write(",\n".join("  " + json.dumps(item, ensure_ascii=False) for item in rows))
        out.write("\n ]\n}\n")
    print(f"Expo {len(expo)}, Flutter {len(flutter)}, Software Mansion {len(swm)}, total {len(rows)}")


if __name__ == "__main__":
    main()
