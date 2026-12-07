import json
import os
from pathlib import Path
import re
import subprocess


ROOT = Path(__file__).resolve().parents[3]
STATE = ROOT / "target/ffcrate-agent"
APP_ID = "local.factory.ffcrate.storybook"
MAX_JSON = 16 * 1024 * 1024


class AgentError(Exception):
    pass


def name(value):
    if not isinstance(value, str) or not re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9_.-]{0,80}", value):
        raise AgentError("Expected a short path-safe name")
    return value


def local_file(root, relative):
    path = (root / relative).resolve()
    if not path.is_relative_to(root.resolve()):
        raise AgentError("The path is outside the selected directory")
    return path


def read_json(path):
    with path.open("rb") as stream:
        packet = stream.read(MAX_JSON + 1)
    if len(packet) > MAX_JSON:
        raise AgentError(f"JSON is too large: {path.name}")
    return json.loads(packet)


def write_json(path, data, private=False):
    path.parent.mkdir(parents=True, exist_ok=True)
    if private:
        import tempfile
        fd, scratch = tempfile.mkstemp(prefix=".session-", dir=path.parent)
        try:
            with os.fdopen(fd, "w", encoding="utf-8") as stream:
                json.dump(data, stream, indent=2, ensure_ascii=False, allow_nan=False)
                stream.write("\n")
            os.replace(scratch, path)
        finally:
            Path(scratch).unlink(missing_ok=True)
    else:
        path.write_text(json.dumps(data, indent=2, ensure_ascii=False, allow_nan=False) + "\n", encoding="utf-8")
    return str(path)


def run(args, *, timeout=60, env=None, data=None, check=True, cwd=ROOT):
    try:
        result = subprocess.run(
            list(map(str, args)), cwd=cwd, timeout=timeout, env=env, input=data,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        )
    except subprocess.TimeoutExpired as error:
        raise AgentError(f"{Path(args[0]).name} timed out after {timeout} seconds") from error
    if check and result.returncode:
        detail = (result.stderr or result.stdout).decode("utf-8", "replace").strip()
        raise AgentError(f"{Path(args[0]).name} failed ({result.returncode}): {detail[-3000:]}")
    return result
