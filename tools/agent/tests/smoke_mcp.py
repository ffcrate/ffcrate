"""Drive the published MCP tools against an already launched debug session."""
from pathlib import Path
import argparse
import json
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[3]
CLI = ROOT / "tools/agent/ffcrate-agent"
PROTOCOL = "io.modelcontextprotocol/protocolVersion"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("session")
    parser.add_argument("--legacy", action="store_true")
    parser.add_argument("--scenario", default="chat-composer")
    parser.add_argument("--verify-hooks", action="store_true", help="Check the CounterView state codec after counter replay")
    parser.add_argument("--docs", type=Path, help="Also exercise story preview against generated docs")
    args = parser.parse_args()
    options = ["--docs", args.docs] if args.docs else []
    target = subprocess.Popen([sys.executable, "-B", CLI, "--session", args.session, *options, "mcp"],
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    mode = {} if args.legacy else {"_meta": {PROTOCOL: "2026-07-28",
                                          "io.modelcontextprotocol/clientCapabilities": {}}}
    request_id = 0

    def request(method, params=None):
        nonlocal request_id
        request_id += 1
        packet = {"jsonrpc": "2.0", "id": request_id, "method": method, "params": {**(params or {}), **mode}}
        target.stdin.write(json.dumps(packet) + "\n")
        target.stdin.flush()
        reply = json.loads(target.stdout.readline())
        assert reply["id"] == request_id, reply
        assert "error" not in reply, reply
        if not args.legacy:
            assert reply["result"]["resultType"] == "complete", reply
        return reply["result"]

    try:
        if args.legacy:
            response = request("initialize", {"protocolVersion": "2025-11-25",
                                              "clientInfo": {"name": "ffcrate-qa", "version": "1"}, "capabilities": {}})
            assert response["protocolVersion"] == "2025-11-25"
            target.stdin.write('{"jsonrpc":"2.0","method":"notifications/initialized"}\n')
            target.stdin.flush()
        else:
            assert "2026-07-28" in request("server/discover")["supportedVersions"]
        tools = request("tools/list")["tools"]
        assert "ffcrate_test" in {tool["name"] for tool in tools}
        windows = request("tools/call", {"name": "ffcrate_windows"})["structuredContent"]
        assert any(window["presented"] for window in windows["windows"]), windows
        result = request("tools/call", {"name": "ffcrate_test", "arguments": {"scenario": args.scenario}})
        report = result["structuredContent"]
        if not result["isError"] and args.verify_hooks:
            state = request("tools/call", {"name": "ffcrate_inspect", "arguments": {"details": True}})["structuredContent"]
            component, = [item for item in state["devtools"]["components"] if item["name"] == "CounterView"]
            assert component["source"]["file"].endswith("portable.rs"), component
            assert any(row["name"] == "count" and row["editable"] and row["value"] == "1" for row in component["values"]), component
            hook = {"component": component["identity"], "hook": "count"}
            for value, error in (("not an integer", True), ("42", False)):
                edit = request("tools/call", {"name": "ffcrate_edit_hook", "arguments": {**hook, "value": value}})
                assert edit["isError"] == error, edit
            checked = request("tools/call", {"name": "ffcrate_wait", "arguments": {"expect": {
                "selector": {"role": "Text", "name": "Next count · 43"}}}})
            assert not checked["isError"], checked
            report["hookVerification"] = {"passed": True, "source": component["source"], "typedValue": 42}
        if not result["isError"] and args.docs:
            preview = request("tools/call", {"name": "ffcrate_preview", "arguments": {"id": args.scenario}})
            assert not preview["isError"] and any(item["type"] == "image" for item in preview["content"]), preview.get("structuredContent")
            report["preview"] = preview["structuredContent"]["artifact"]
        print(json.dumps(report, ensure_ascii=False))
        return int(result["isError"])
    finally:
        target.stdin.close()
        target.wait(timeout=10)


if __name__ == "__main__":
    raise SystemExit(main())
