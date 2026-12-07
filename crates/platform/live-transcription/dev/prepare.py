#!/usr/bin/env python3
"""Prepare the optional TinyASR demo under target. The SDK build never invokes this script."""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
from urllib.request import urlopen
import wave

HERE = Path(__file__).resolve().parent
ASR = ("dkaraush/tinyasr", (HERE / "asr-revision.txt").read_text().strip())
LID = ("dkaraush/tinylid", "5fea3f090665ecec763589a5b1c5af43595e3e6d")
REPO = HERE.parents[3]
DEMO = REPO / "target" / "tinyasr-demo"


def digest(path, algorithm="sha256", prefix=b""):
    result = hashlib.new(algorithm, prefix)
    with path.open("rb") as file:
        for chunk in iter(lambda: file.read(65536), b""):
            result.update(chunk)
    return result.hexdigest()


def obtain(repository, name, destination, valid):
    if destination.is_file() and valid(destination):
        return
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=destination.parent, delete=False) as file:
        temporary = Path(file.name)
        try:
            repo, revision = repository
            with urlopen(f"https://raw.githubusercontent.com/{repo}/{revision}/{name}", timeout=60) as response:
                # All assets in this developer snapshot are smaller than this limit.
                total = 0
                for chunk in iter(lambda: response.read(65536), b""):
                    total += len(chunk)
                    if total > 64 * 1024 * 1024:
                        raise RuntimeError(f"Oversized TinyASR asset {name}")
                    file.write(chunk)
            file.flush()
            if not valid(temporary):
                raise RuntimeError(f"TinyASR integrity check failed for {name}")
            temporary.replace(destination)
        finally:
            temporary.unlink(missing_ok=True)


def source(repository, destination):
    repo, revision = repository
    tree = DEMO / f"tree-{revision}.json"
    if not tree.is_file():
        url = f"https://api.github.com/repos/{repo}/git/trees/{revision}?recursive=1"
        with urlopen(url, timeout=20) as response:
            data = json.load(response)
        tree.write_text(json.dumps(data))
    data = json.loads(tree.read_text())
    if data["sha"] != revision or data.get("truncated"):
        raise RuntimeError(f"Wrong source revision for {repo}")
    manifest = [item for item in data["tree"] if item["type"] == "blob" and (
        item["path"].startswith("src/") or item["path"] in ("Cargo.toml", "LICENSE", "README.md"))]

    def fetch(item):
        name, size, expected = item["path"], item["size"], item["sha"]
        obtain(repository, name, destination / name, lambda path: path.stat().st_size == size and
               digest(path, "sha1", f"blob {size}\0".encode()) == expected)

    with ThreadPoolExecutor(max_workers=6) as pool:
        list(pool.map(fetch, manifest))


def browser_assets():
    entries = [line.split("\t") for line in (HERE / "catalog.tsv").read_text().splitlines()]

    def fetch(entry):
        name, size, expected = entry
        if not name.endswith(".wasm"):
            return  # The host fetches weights only when a language requests them.
        valid = lambda path: path.stat().st_size == int(size) and digest(path) == expected
        destination = DEMO / "web" / name
        obtain(ASR, "web/" + name, destination, valid)

    with ThreadPoolExecutor(max_workers=4) as pool:
        list(pool.map(fetch, entries))
    shutil.copyfile(HERE / "catalog.tsv", DEMO / "web" / "catalog.tsv")
    shutil.copyfile(HERE.parent / "src" / "languages.tsv", DEMO / "web" / "languages.tsv")
    shutil.copyfile(DEMO / "upstream" / "LICENSE", DEMO / "web" / "LICENSE")


def demo_audio(code, voice, phrase):
    basename = f"sample-{code}"
    pcm = DEMO / f"{basename}.pcm"
    if not pcm.is_file():
        aiff = DEMO / f"{basename}.aiff"
        wav = DEMO / f"{basename}.wav"
        subprocess.run(["/usr/bin/say", "-v", voice, "-r", "144", "-o", str(aiff), phrase], check=True)
        subprocess.run(["/usr/bin/afconvert", "-f", "WAVE", "-d", "LEI16@16000", "-c", "1",
                        str(aiff), str(wav)], check=True)
        with wave.open(str(wav), "rb") as audio:
            if (audio.getnchannels(), audio.getsampwidth(), audio.getframerate()) != (1, 2, 16000):
                raise RuntimeError("Invalid TinyASR test clip format")
            pcm.write_bytes(audio.readframes(audio.getnframes()))
    shutil.copyfile(pcm, DEMO / "web" / pcm.name)


def multilingual_sample():
    frames = [(DEMO / f"sample-{code}.pcm").read_bytes() for code in ("en", "fr", "en")]
    pause = bytes(int(0.65 * 16000) * 2)
    clip = DEMO / "sample-mixed.pcm"
    clip.write_bytes(pause.join(frames))
    shutil.copyfile(clip, DEMO / "web" / clip.name)


def runner():
    package = DEMO / "runner"
    (package / "src").mkdir(parents=True, exist_ok=True)
    (package / "Cargo.toml").write_text(f'''[workspace]
[package]
name = "ffcrate-tinyasr-demo"
version = "0.1.0"
edition = "2024"
[dependencies]
tinyasr = {{ path = "../upstream" }}
tinylid = {{ path = "../upstream-lid" }}
ffcrate-crypto = {{ path = {json.dumps(str(REPO / 'crates/foundation/crypto'))}, features = ["std"] }}
ffcrate-live-transcription = {{ path = {json.dumps(str(REPO / 'crates/platform/live-transcription'))} }}
ffcrate-system = {{ path = {json.dumps(str(REPO / 'crates/platform/system'))} }}
ffcrate-transfer = {{ path = {json.dumps(str(REPO / 'crates/data/transfer'))} }}
''')
    shutil.copyfile(HERE / "runner.rs", package / "src" / "main.rs")
    shutil.copyfile(HERE / "catalog.tsv", package / "src" / "catalog.tsv")
    shutil.copyfile(HERE / "asr-revision.txt", package / "src" / "asr-revision.txt")
    subprocess.run(["cargo", "build", "--offline", "--release", "--manifest-path", str(package / "Cargo.toml")], check=True)


if __name__ == "__main__":
    (DEMO / "web").mkdir(parents=True, exist_ok=True)
    source(ASR, DEMO / "upstream")
    source(LID, DEMO / "upstream-lid")
    browser_assets()
    demo_audio("en", "Samantha", "The production report is ready. The voice message is recorded on this device.")
    demo_audio("fr", "Thomas", "Bonjour, le rapport de production est prêt. Ce message vocal est enregistré sur cet appareil.")
    multilingual_sample()
    runner()
    print(DEMO)
