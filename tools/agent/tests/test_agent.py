from contextlib import redirect_stdout
from io import BytesIO, StringIO
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from ff_agent import authoring, cli, mcp, operations, project, reports
from ff_agent.common import AgentError


class AgentContracts(unittest.TestCase):
    def setUp(self):
        self.context = SimpleNamespace(docs=None, version=None, session=None)

    def test_mcp_legacy_then_modern_returns_the_right_result_shape(self):
        server = mcp.Server(self.context)

        def send(method, params=None, request_id=1):
            envelope = {"jsonrpc": "2.0", "method": method, "params": params or {}}
            if request_id is not None:
                envelope["id"] = request_id
            return server.message(envelope)

        self.assertIn("error", send("tools/list"))
        negotiation = send("initialize", {"protocolVersion": "2025-03-26"})
        self.assertEqual(negotiation["result"]["protocolVersion"], "2025-03-26")
        send("notifications/initialized", request_id=None)
        args = {"name": "ffcrate_scaffold", "arguments": {"name": "Handoff", "kind": "form"}}
        self.assertNotIn("structuredContent", send("tools/call", args)["result"])
        modern = send("tools/call", {**args, "_meta": {mcp.PROTOCOL: mcp.MODERN}})["result"]
        self.assertIn("ActionKind::Change", modern["structuredContent"]["rust"])
        self.assertEqual(modern["resultType"], "complete")
        unsupported = send("server/discover", {"_meta": {mcp.PROTOCOL: "1900-01-01"}})["error"]
        self.assertEqual(unsupported["code"], -32022)
        self.assertIn(mcp.MODERN, unsupported["data"]["supported"])
        self.assertEqual(unsupported["data"]["requested"], "1900-01-01")

    def test_invalid_selector_and_request_do_not_stop_the_server(self):
        with self.assertRaises(AgentError):
            operations.TOOLS["ffcrate_find"].validate({"selector": {"id": 12}})
        with self.assertRaises(AgentError):
            operations.TOOLS["ffcrate_wait"].validate({"expect": {"keyboard": "open"}})
        stream = BytesIO(b'not JSON\n{"jsonrpc":"2.0","id":1,"method":"server/discover"}\n')
        output = StringIO()
        mcp.serve(stream, output, self.context)
        failure, discover = map(json.loads, output.getvalue().splitlines())
        self.assertEqual(failure["error"]["code"], -32700)
        self.assertEqual(discover["result"]["resultType"], "complete")
        self.assertIn(mcp.MODERN, discover["result"]["supportedVersions"])

    def test_apple_sentry_and_android_resolve_native_address_and_build_id(self):
        apple = {"usedImages": [{"name": "App", "uuid": "A-B", "base": 4096}],
                 "threads": [{"frames": [{"imageIndex": 0, "imageOffset": 32}]}]}
        sentry = {"debug_meta": {"images": [{"image_addr": "0x1000", "image_size": 256, "debug_id": "A-B"}]},
                  "exception": {"values": [{"stacktrace": {"frames": [{"instruction_addr": "0x1020"}]}}]}}
        android = {"reportText": "  #02 pc 0000000000000020 libffcrate.so (BuildId: aabb)"}
        for raw, pc, image_base, identifier in (("{}\n" + json.dumps(apple), 4128, 4096, "a-b"),
                                               (json.dumps(sentry), 4128, 4096, "a-b"),
                                               (json.dumps(android), 32, 0, "aabb")):
            _, frames = reports.parse_report(raw)
            self.assertEqual((frames[0]["address"], frames[0]["imageBase"], frames[0]["buildId"]), (pc, image_base, identifier))

    def test_evaluation_uses_successful_times_and_preserves_failures(self):
        with TemporaryDirectory() as temporary, patch.object(reports, "ROOT", Path(temporary)):
            for name, duration, passed in (("ios.json", 80, True), ("again.json", 100, True), ("fail.json", 10, False)):
                (Path(temporary) / name).write_text(json.dumps({"scenario": "Chat", "durationMs": duration,
                    "target": {"platform": "ios"}, "passed": passed,
                    "steps": [{"operation": "tap", "passed": passed, "error": "covered" if not passed else None}]}))
            result = reports.evaluation(["ios.json", "again.json", "fail.json"])
            comparison = reports.compare_replays(["again.json"], ["ios.json", "fail.json"])
            self.assertFalse(result["passed"])
            self.assertEqual(result["groups"][0]["medianPassedDurationMs"], 90)
            self.assertEqual(result["groups"][0]["failures"][0]["error"], "covered")
        self.assertEqual(comparison["groups"][0]["baseline"]["medianDeltaMs"], 20)
        self.assertEqual(comparison["groups"][0]["baseline"]["passRateDeltaPoints"], 50)

    def test_figma_component_metadata_is_mapped_to_typed_rust(self):
        document = {"components": {"3:2": {"key": "builtin-button"}}, "document": {
            "type": "FRAME", "layoutMode": "HORIZONTAL", "boundVariables": {"fills": [{"id": "VariableID:1:0"}]},
            "children": [{"type": "INSTANCE", "componentId": "3:2", "name": "Submit"}]}}
        mapping = {"tokens": {"VariableID:1:0": "canvas"}, "components": {"builtin-button": {"type": "Button", "action": 10}}}
        with TemporaryDirectory() as temporary, patch.object(authoring, "ROOT", Path(temporary)):
            (Path(temporary) / "design.json").write_text(json.dumps(document))
            (Path(temporary) / "mapping.json").write_text(json.dumps(mapping))
            result = authoring.map_design("design.json", "mapping.json", [{"id": "canvas", "rust": "ColorRole::Background"}])
        self.assertIn("<Row", result["rust"])
        self.assertIn("background_role={ColorRole::Background}", result["rust"])
        self.assertIn('<Button key={10} action={10} label="Submit" />', result["rust"])
        self.assertEqual(result["unmapped"], [])

    def test_catalogue_rejects_an_sdk_version_mismatch(self):
        with TemporaryDirectory() as temporary:
            version = Path(temporary) / "agents/1.2.3"
            version.mkdir(parents=True)
            (version / "catalog.json").write_text('{"version":"2.0.0","schema":1}')
            with self.assertRaisesRegex(AgentError, "does not match"):
                project.catalog(temporary, "1.2.3")

    def test_cli_returns_a_failing_status_for_failed_evidence(self):
        with patch.object(cli, "call", return_value={"passed": False}), redirect_stdout(StringIO()) as output:
            self.assertEqual(cli.main(["test", "counter"]), 1)
            self.assertFalse(json.loads(output.getvalue())["passed"])


if __name__ == "__main__":
    unittest.main()
