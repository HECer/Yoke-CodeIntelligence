"""Exercise candidate admission without executing any synthetic executable."""
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import zipfile

from scripts import check_candidate as check


class CandidateTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.build = self.root / "build"
        self.build.write_bytes(b"fixture")

    def pair(self, target="aarch64-apple-darwin", platform="darwin-arm64",
             bundled=b"fixture", mode=0o755, alias=False):
        filename = "yoke.exe" if platform == "win32-x64" else "yoke"
        manifest = json.dumps({"target": target, "version": "1.2.3",
                               "binarySha256": hashlib.sha256(b"fixture").hexdigest()})
        prefix = "extension/runtime/native/"
        with zipfile.ZipFile(self.root / f"yoke-{target}.zip", "w") as archive:
            archive.writestr("manifest.json", manifest)
            entry = zipfile.ZipInfo(filename)
            entry.external_attr = 0o755 << 16
            archive.writestr(entry, b"fixture")
        with zipfile.ZipFile(self.root / f"yoke-{target}.vsix", "w") as archive:
            archive.writestr("extension.vsixmanifest", (
                f'<PackageManifest><Metadata><Identity TargetPlatform="{platform}" '
                'Version="1.2.3"/></Metadata></PackageManifest>'))
            archive.writestr(prefix + "manifest.json", manifest)
            entry = zipfile.ZipInfo(prefix + filename)
            entry.external_attr = mode << 16
            archive.writestr(entry, bundled)
            if alias:
                archive.writestr(prefix + filename.upper(), b"alias")
        return check.unpack_pair(self.root, target, self.build, self.root)

    def test_arm64_pair(self):
        portable, bundled, digest = self.pair()
        self.assertEqual(portable.read_bytes(), bundled.read_bytes())
        self.assertEqual(digest, hashlib.sha256(self.build.read_bytes()).hexdigest())

    def test_other_architecture(self):
        with self.assertRaisesRegex(ValueError, "platform"):
            self.pair(platform="darwin-x64")

    def test_changed_binary_with_unchanged_manifest(self):
        with self.assertRaisesRegex(ValueError, "binary mismatch"):
            self.pair(bundled=b"changed")

    def test_local_build_is_authoritative(self):
        self.build.write_bytes(b"another")
        with self.assertRaisesRegex(ValueError, "native build"):
            self.pair()

    def test_unix_execute_bit_required(self):
        with self.assertRaisesRegex(ValueError, "execute permission"):
            self.pair(mode=0o644)

    def test_windows_case_alias_refused(self):
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            self.pair("x86_64-pc-windows-msvc", "win32-x64", mode=0o644, alias=True)

    def test_mcp_rejects_mismatched_response_and_tool_errors(self):
        hello = {"jsonrpc": "2.0", "id": 1, "result": {"protocolVersion": "2025-06-18"}}
        reply = {"jsonrpc": "2.0", "id": 2, "result": {"content": [{"text": "{}"}]}}
        for invalid in [{"id": 3}, {"error": {}}, {"result": {"isError": True}}]:
            wire = json.dumps(hello) + "\n" + json.dumps({**reply, **invalid})
            with self.subTest(invalid=invalid), patch.object(
                check.subprocess, "check_output", return_value=wire.encode()
            ), self.assertRaisesRegex(ValueError, "MCP search failed"):
                check.mcp_find(self.build, self.root, "old")

    def test_bundled_response_cannot_substitute_latest_snapshot(self):
        item = {"id": "symbol", "name": "answer", "nameStartByte": 24, "nameEndByte": 30,
                "contentHash": hashlib.sha256(check.SOURCE).hexdigest()}
        found = {"status": "ok", "snapshotId": "old", "data": {"items": [item]}}
        changed = {"status": "ok", "snapshotId": "new"}
        responses = [found, found, changed, {**found, "data": {"text": check.SOURCE.decode()}}]
        with (
            patch.object(check.subprocess, "check_output", side_effect=list(map(json.dumps, responses))),
            patch.object(check, "mcp_find", return_value={**found, **changed}),
            self.assertRaisesRegex(ValueError, "disagree"),
        ):
            check.exercise(self.build, self.build, self.root)
