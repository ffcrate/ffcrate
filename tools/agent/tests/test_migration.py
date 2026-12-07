import json
import os
from pathlib import Path
import tempfile
import unittest

from ff_agent.common import AgentError
from ff_agent.migrate import migrate


class MigrationTest(unittest.TestCase):
    def test_inventory_and_output_boundary(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "apps/web").mkdir(parents=True)
            (root / "apps/web/package.json").write_text(json.dumps({
                "name": "@orders/web",
                "dependencies": {"react": "^19", "axios": "^1"},
            }), encoding="utf-8")
            package, = migrate(root)["workspace"]
            self.assertEqual(package["path"], "apps/web")
            self.assertEqual(package["ecosystems"], ["react"])
            self.assertEqual(package["libraries"][0]["guide"], "/migrate/react/axios/")
            with self.assertRaisesRegex(AgentError, "outside the source"):
                migrate(root, output=root / "overwrites-source")

    @unittest.skipUnless(os.environ.get("FFCRATE_TEST_TYPESCRIPT"), "Set FFCRATE_TEST_TYPESCRIPT for the JSX test")
    def test_selected_member_emits_complete_components(self):
        compiler = Path(os.environ["FFCRATE_TEST_TYPESCRIPT"])
        with tempfile.TemporaryDirectory() as temporary:
            workspace = Path(temporary)
            root = workspace / "source"
            member = root / "apps/mobile"
            member.mkdir(parents=True)
            (member / "package.json").write_text('{"name":"mobile","dependencies":{"react-native":"*"}}', encoding="utf-8")
            file = member / "Badge.tsx"
            text = """import { useState } from "react";
import { Text, View, TextInput } from "react-native";
type Props = { title: string; urgency?: number };
export function Badge({ title, urgency = 1 }: Props) {
    const [draft, setDraft] = useState("");
    return <View style={{gap: 8}}>
        <Text>{title} {urgency}</Text>
        <TextInput value={draft} onChangeText={value => setDraft(value)} accessibilityLabel="Draft" />
    </View>;
}
export function Unhandled({ items }: { items: string[] }) {
    return <Text>{items.join(" ")}</Text>;
}
"""
            file.write_text(text, encoding="utf-8")
            out = workspace / "pilot"
            report = migrate(root, Path("apps/mobile"), out, compiler)
            badge, = report["converted"]
            skipped, = report["manual"]
            self.assertEqual(badge["name"], "Badge")
            self.assertEqual(skipped["name"], "Unhandled")
            code = (out / badge["generated"]).read_text(encoding="utf-8")
            self.assertIn("view_with_props", code)
            self.assertIn("pub prop_1: f64", code)
            self.assertIn("ActionKind::Change", code)
            self.assertIn('<View class="gap-2">', code)
            self.assertIn("<Field ", code)
            self.assertNotIn(".child(", code)
            self.assertEqual(file.read_text(encoding="utf-8"), text)
            with self.assertRaisesRegex(AgentError, "new directory"):
                migrate(root, output=out, typescript=compiler)
