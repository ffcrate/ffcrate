import base64
import json
import os
from pathlib import Path
import secrets
import shlex
import shutil
import socket
import subprocess
import tempfile
import time

from .common import APP_ID, MAX_JSON, ROOT, STATE, AgentError, name, read_json, run, write_json


def adb():
    sdk = os.environ.get("ANDROID_SDK_ROOT") or os.environ.get("ANDROID_HOME")
    binary = "adb.exe" if os.name == "nt" else "adb"
    fallback = Path(sdk or Path.home() / "Library/Android/sdk") / "platform-tools" / binary
    return shutil.which("adb") or str(fallback)


def free_port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


class Session:
    def __init__(self, record, artifacts=None):
        self.record = record
        self._artifacts = artifacts

    @classmethod
    def read(cls, identifier):
        return cls(read_json(STATE / "sessions" / (name(identifier) + ".json")))

    @property
    def id(self):
        return self.record["id"]

    @property
    def artifacts(self):
        path = self._artifacts or STATE / "artifacts" / self.id
        path.mkdir(parents=True, exist_ok=True)
        return path

    def for_replay(self):
        return Session(self.record, self.artifacts / "runs" / secrets.token_hex(6))

    def public(self):
        return {key: value for key, value in self.record.items() if key != "token"}

    def rpc(self, command, *args):
        if self.record["platform"] == "web":
            result = run(["node", ROOT / "tools/agent/web.mjs", self.record["port"],
                          self.record["page"], command, *args], timeout=10)
            reply = json.loads(result.stdout)
        else:
            fields = "\t".join(str(arg).encode().hex() for arg in args)
            packet = f'{self.record["token"]}\t{command}' + ("\t" + fields if args else "") + "\n"
            if len(packet.encode()) > 65_536:
                raise AgentError("The debug request exceeds 64 KiB")
            with socket.create_connection(("127.0.0.1", self.record["port"]), timeout=8) as sock:
                sock.sendall(packet.encode())
                with sock.makefile("rb") as stream:
                    payload = stream.readline(MAX_JSON + 1)
                if len(payload) > MAX_JSON:
                    raise AgentError("The debug response exceeds 16 MiB")
                reply = json.loads(payload)
        if not reply.get("ok"):
            raise AgentError(reply.get("error", "The debug host failed"))
        return reply["value"]

    def snapshot(self, window="0"):
        return self.rpc("inspect", window)

    def select(self, selector, window="0", snapshot=None):
        snapshot = snapshot if snapshot is not None else self.snapshot(window)
        items = snapshot["elements"]
        keys = {"id", "role", "name"}
        if not selector or not keys.issuperset(selector):
            raise AgentError("Use a selector with id, role or name")
        matches = [item for item in items if all(item.get(key) == value for key, value in selector.items())]
        if len(matches) != 1:
            raise AgentError(f"Expected one element for {selector}, found {len(matches)}")
        return matches[0]

    def screenshot(self, filename, window="0"):
        path = self.artifacts / (name(filename.removesuffix(".png")) + ".png")
        platform = self.record["platform"]
        if platform == "ios":
            run(["xcrun", "simctl", "io", self.record["device"], "screenshot", path])
        elif platform == "android":
            data = run([adb(), "-s", self.record["device"], "exec-out", "screencap", "-p"]).stdout
            path.write_bytes(data)
        elif platform == "web":
            path.write_bytes(base64.b64decode(self.rpc("screenshot", window), validate=True))
        else:
            capture = self.rpc("screenshot", window)
            source = Path(capture["path"])
            if source.is_symlink() or source.resolve().parent != Path(tempfile.gettempdir()).resolve() or \
                    not source.name.startswith("ffcrate-") or source.suffix.lower() != ".png":
                raise AgentError("The host returned an unexpected snapshot path")
            try:
                shutil.copyfile(source, path)
            finally:
                source.unlink(missing_ok=True)
        with path.open("rb") as stream:
            header = stream.read(24)
        if len(header) < 24 or header[:8] != b"\x89PNG\r\n\x1a\n" or header[12:16] != b"IHDR":
            path.unlink(missing_ok=True)
            raise AgentError("The target did not return a valid PNG header")
        return {"artifact": str(path), "width": int.from_bytes(header[16:20], "big"),
                "height": int.from_bytes(header[20:24], "big")}


def launch(platform, device=None, artifact=None, application=APP_ID, activity="dev.ffcrate.MobileActivity"):
    if platform in ("ios", "android") and not device:
        raise AgentError("Select an iOS simulator or Android device with --device")
    identifier = platform + "-" + secrets.token_hex(5)
    token = secrets.token_hex(32)
    port = free_port()
    record = {"id": identifier, "platform": platform, "device": device, "port": port, "token": token}
    if platform in ("ios", "android"):
        record["application"] = name(application)
    endpoint = f"{port}:{token}"
    session = Session(record)
    if platform == "ios":
        if artifact:
            run(["xcrun", "simctl", "install", device, artifact], timeout=120)
        env = {**os.environ, "SIMCTL_CHILD_FFCRATE_AGENT_ENDPOINT": endpoint}
        run(["xcrun", "simctl", "launch", "--terminate-running-process", device, application], env=env)
    elif platform == "android":
        device_adb = [adb(), "-s", device]
        if artifact:
            run([*device_adb, "install", "--no-incremental", "-r", artifact], timeout=120)
        name(activity)
        run([*device_adb, "shell", "am", "force-stop", application])
        shell = shlex.join(["run-as", application, "sh", "-c", "umask 077; cat > cache/ffcrate-agent"])
        run([*device_adb, "shell", shell], data=endpoint.encode())
        run([*device_adb, "forward", "--no-rebind", f"tcp:{port}", f"tcp:{port}"])
        try:
            run([*device_adb, "shell", "am", "start", "-W", "-n", application + "/" + activity])
            wait_ready(session)
        except (AgentError, OSError, ValueError):
            run([*device_adb, "forward", "--remove", f"tcp:{port}"], check=False)
            raise
    elif platform == "web":
        if not artifact:
            raise AgentError("Provide the URL of the locally served Storybook with --artifact")
        # Connect to an explicitly opened Chromium debugging target.
        if not device:
            raise AgentError("Provide the loopback Chromium DevTools port with --device")
        record["port"] = int(device)
        if not 0 < record["port"] <= 65535:
            raise AgentError("Invalid Chromium DevTools port")
        record["page"] = artifact
    else:
        if platform not in ("macos", "windows"):
            raise AgentError("Unsupported target")
        default = ROOT / "target/debug" / ("ffcrate-gallery.exe" if platform == "windows" else "ffcrate-gallery")
        exe = Path(artifact or default).resolve()
        log = session.artifacts / "launch.log"
        with log.open("wb") as stream:
            process = subprocess.Popen([exe], cwd=ROOT, env={**os.environ, "FFCRATE_AGENT_ENDPOINT": endpoint},
                                       stdin=subprocess.DEVNULL, stdout=stream, stderr=stream)
        record["pid"] = process.pid
    if platform != "android":
        try:
            wait_ready(session)
        except AgentError:
            if platform in ("macos", "windows") and process.poll() is None:
                process.terminate()
            raise
    write_json(STATE / "sessions" / (identifier + ".json"), record, private=True)
    return session.public()


def wait_ready(session):
    deadline = time.monotonic() + 20
    detail = ""
    while time.monotonic() < deadline:
        try:
            reply = session.rpc("windows")
            if any(window["presented"] for window in reply["windows"]):
                session.record["sdkVersion"] = reply.get("sdkVersion")
                return
        except (OSError, AgentError, ValueError) as error:
            detail = str(error)
        time.sleep(0.15)
    raise AgentError(f"Storybook did not attach and present a frame. Check the debug build. {detail}")
