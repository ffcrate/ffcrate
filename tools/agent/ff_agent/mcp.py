"""MCP tools over newline-delimited JSON-RPC on standard I/O."""
import base64
import json
from pathlib import Path

from . import project
from .common import AgentError, MAX_JSON, STATE
from .operations import TOOLS, call


MODERN = "2026-07-28"
HANDSHAKES = ("2025-11-25", "2025-06-18", "2025-03-26")
VERSIONS = (MODERN, *HANDSHAKES)
PROTOCOL = "io.modelcontextprotocol/protocolVersion"
CAPABILITIES = {"tools": {"listChanged": False}}
INSTRUCTIONS = (
    "Use ffcrate_catalog and ffcrate_docs for the installed SDK. "
    "Select a debug session, inspect the presented tree, act by semantic selector, and verify with wait or test. "
    "ffcrate_test accepts chat-composer or a workspace-relative scenario file."
)


class Server:
    def __init__(self, context):
        self.context = context
        self.version = None
        self.ready = False

    def message(self, request):
        if not isinstance(request, dict) or request.get("jsonrpc") != "2.0" or not isinstance(request.get("method"), str):
            return self.reply(None, error=(-32600, "Invalid Request"))
        method = request["method"]
        identifier = request.get("id")
        # MCP only uses string or integer IDs. JSON booleans are distinct.
        if "id" in request and type(identifier) not in (int, str):
            return self.reply(None, error=(-32600, "Invalid Request ID"))
        params = request.get("params", {})
        if not isinstance(params, dict):
            return self.reply(identifier, error=(-32602, "Invalid params")) if identifier is not None else None
        meta = params.get("_meta", {})
        if not isinstance(meta, dict):
            return self.reply(identifier, error=(-32602, "Invalid metadata")) if identifier is not None else None
        requested = meta.get(PROTOCOL)
        if PROTOCOL in meta and not isinstance(requested, str):
            return self.reply(identifier, error=(-32602, "Invalid protocol version")) if identifier is not None else None
        modern = requested == MODERN
        if identifier is None:
            if method == "notifications/initialized" and self.version in HANDSHAKES:
                self.ready = True
            return None
        if PROTOCOL in meta and requested not in VERSIONS:
            return {"jsonrpc": "2.0", "id": identifier, "error": {
                "code": -32022, "message": "Unsupported protocol version",
                "data": {"supported": list(VERSIONS), "requested": requested},
            }}
        if method == "server/discover":
            result = {"supportedVersions": list(VERSIONS), "capabilities": CAPABILITIES,
                      "instructions": INSTRUCTIONS, "_meta": {"io.modelcontextprotocol/serverInfo": self.identity}}
            return self.reply(identifier, result, modern=True)
        if method == "initialize":
            if self.version or modern:
                return self.reply(identifier, error=(-32600, "Already initialized or using stateless MCP"), modern=modern)
            version = params.get("protocolVersion")
            if not isinstance(version, str):
                return self.reply(identifier, error=(-32602, "Missing protocolVersion"))
            self.version = version if version in HANDSHAKES else HANDSHAKES[0]
            return self.reply(identifier, {"protocolVersion": self.version, "capabilities": CAPABILITIES,
                                           "serverInfo": self.identity, "instructions": INSTRUCTIONS})
        if not modern:
            if not self.ready and method != "ping":
                return self.reply(identifier, error=(-32600, "Initialize this MCP session first"))
        if method == "ping" and not modern:
            return self.reply(identifier, {})
        if method == "tools/list":
            return self.reply(identifier, {"tools": [tool.describe(name) for name, tool in TOOLS.items()]}, modern=modern)
        if method == "tools/call":
            name, args = params.get("name"), params.get("arguments", {})
            if not isinstance(name, str) or name not in TOOLS:
                return self.reply(identifier, error=(-32602, "Unknown tool name"), modern=modern)
            try:
                result = call(name, args, self.context)
                response = self.tool_result(result, result.get("passed") is False,
                                            include_image=name in ("ffcrate_screenshot", "ffcrate_preview"), modern=modern)
            except (AgentError, OSError, ValueError, KeyError) as error:
                response = self.tool_result({"error": str(error)}, True, modern=modern)
            return self.reply(identifier, response, modern=modern)
        return self.reply(identifier, error=(-32601, "Method not found"), modern=modern)

    @property
    def identity(self):
        return {"name": "ffcrate", "version": project.sdk_version()}

    def reply(self, identifier, result=None, error=None, modern=False):
        response = {"jsonrpc": "2.0", "id": identifier}
        if error is not None:
            response["error"] = {"code": error[0], "message": error[1]}
        else:
            if modern:
                result["resultType"] = "complete"
            response["result"] = result
        return response

    def tool_result(self, value, error, include_image=False, modern=False):
        content = [{"type": "text", "text": json.dumps(value, ensure_ascii=False, allow_nan=False)}]
        if include_image:
            image = Path(value["artifact"]).resolve()
            if image.is_relative_to((STATE / "artifacts").resolve()) and image.stat().st_size <= 6_000_000:
                content.append({"type": "image", "mimeType": "image/png",
                                "data": base64.b64encode(image.read_bytes()).decode("ascii")})
        result = {"content": content, "isError": error}
        if modern or self.version != "2025-03-26":
            result["structuredContent"] = value
        return result


def serve(source, destination, context):
    server = Server(context)
    while True:
        line = source.readline(MAX_JSON + 1)
        if not line:
            return
        if len(line) > MAX_JSON:
            while line and not line.endswith(b"\n"):
                line = source.readline(MAX_JSON + 1)
            response = server.reply(None, error=(-32700, "Request exceeds the MCP input limit"))
        else:
            try:
                request = json.loads(line.decode("utf-8"))
                response = server.message(request)
            except (UnicodeError, json.JSONDecodeError):
                response = server.reply(None, error=(-32700, "Parse error"))
        if response is not None:
            destination.write(json.dumps(response, ensure_ascii=False, allow_nan=False) + "\n")
            destination.flush()
