"""Exercise the local Cargo release as delivered in both candidate archives."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import xml.etree.ElementTree as ET
import zipfile


ROOT = Path(__file__).resolve().parents[1]
PLATFORMS = {
    "x86_64-pc-windows-msvc": "win32-x64",
    "x86_64-unknown-linux-gnu": "linux-x64",
    "aarch64-apple-darwin": "darwin-arm64",
}
SOURCE = "// Grüße 🦀\r\npub fn answer() -> u32 { 42 }\r\nfn main() { answer(); }\r\n".encode()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def member(archive, name, limit, executable=False):
    entries = [item for item in archive.infolist() if item.filename.casefold() == name.casefold()]
    require(len(entries) == 1 and entries[0].filename == name, f"Missing or ambiguous {name}")
    entry = entries[0]
    require(entry.file_size <= limit, f"Oversized {name}")
    if executable:
        require(entry.external_attr >> 16 & 0o100, f"Missing execute permission on {name}")
    return archive.read(entry)


def unpack_pair(directory, target, built, scratch):
    # Only materialize fixed filenames after comparing both payloads with the local build.
    require(built.is_file() and not built.is_symlink(), "Local release binary required")
    expected = built.read_bytes()
    digest = hashlib.sha256(expected).hexdigest()
    platform = PLATFORMS[target]
    filename = "yoke.exe" if platform == "win32-x64" else "yoke"
    with (zipfile.ZipFile(directory / f"yoke-{target}.zip") as portable,
          zipfile.ZipFile(directory / f"yoke-{target}.vsix") as extension):
        manifest = member(portable, "manifest.json", 1_000_000)
        info = json.loads(manifest)
        require(info["target"] == target and info["binarySha256"] == digest, "Wrong native build")
        prefix = "extension/runtime/native/"
        require(member(extension, prefix + "manifest.json", 1_000_000) == manifest,
                "Bundled manifest mismatch")
        xml = ET.fromstring(member(extension, "extension.vsixmanifest", 1_000_000))
        identity = xml.find("{*}Metadata/{*}Identity")
        require(identity is not None and identity.get("TargetPlatform") == platform
                and identity.get("Version") == info["version"], "Wrong VSIX platform or version")
        paths = []
        for archive, name, folder in [(portable, filename, "portable"),
                                      (extension, prefix + filename, "bundled")]:
            payload = member(archive, name, len(expected), executable=filename == "yoke")
            require(payload == expected, f"Release binary mismatch in {folder}")
            path = scratch / folder / filename
            path.parent.mkdir()
            path.write_bytes(payload)
            path.chmod(0o755)
            paths.append(path)
    return paths[0], paths[1], digest


def mcp_find(binary, project, snapshot):
    requests = [
        {"id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}},
        {"method": "notifications/initialized"},
        {"id": 2, "method": "tools/call", "params": {
            "name": "ci_find", "arguments": {"query": "answer", "snapshotId": snapshot}}},
    ]
    wire = "".join(json.dumps({"jsonrpc": "2.0", **r}) + "\n" for r in requests)
    reply = subprocess.check_output([binary, "serve"], input=wire.encode(), cwd=project, timeout=60)
    hello, result = map(json.loads, reply.splitlines())
    require(hello["jsonrpc"] == "2.0" and hello["id"] == 1
            and hello["result"]["protocolVersion"] == "2025-06-18",
            "MCP initialization failed")
    require(result["jsonrpc"] == "2.0" and result["id"] == 2 and "error" not in result
            and not result["result"].get("isError"), "MCP search failed")
    return json.loads(result["result"]["content"][0]["text"])


def exercise(portable, bundled, project):
    def cli(*args):
        result = json.loads(subprocess.check_output([portable, *args], cwd=project, timeout=60))
        require(result["status"] == "ok", f"CLI {args[0]} failed")
        return result

    source = project / "main.rs"
    source.write_bytes(SOURCE)
    snapshot = cli("index")["snapshotId"]
    found = cli("find", "answer", "--snapshot", snapshot)
    item = found["data"]["items"][0]
    start, end = item["nameStartByte"], item["nameEndByte"]
    require(found["snapshotId"] == snapshot and item["name"] == "answer"
            and item["contentHash"] == hashlib.sha256(SOURCE).hexdigest()
            and SOURCE[start:end] == b"answer" and start == SOURCE.index(b"answer"),
            "Search lost original source evidence")

    source.write_bytes(SOURCE.replace(b"answer", b"changed"))
    changed = cli("index")["snapshotId"]
    require(changed != snapshot, "Expected a new snapshot after editing")
    read = cli("read", "main.rs", "--snapshot", snapshot)
    require(read["snapshotId"] == snapshot and read["data"]["text"].encode() == SOURCE,
            "Saved snapshot changed after indexing")
    reply = mcp_find(bundled, project, snapshot)
    require(reply["status"] == "ok" and reply["snapshotId"] == snapshot
            and reply["data"]["items"][0] == item, "Bundled MCP and portable CLI disagree")
    return {"snapshotId": snapshot, "changedSnapshotId": changed, "entityId": item["id"],
            "nameByteRange": [start, end]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("target", choices=PLATFORMS)
    args = parser.parse_args()
    binary = "yoke.exe" if os.name == "nt" else "yoke"
    built = ROOT / (os.environ.get("CARGO_TARGET_DIR") or "target") / "release" / binary
    with tempfile.TemporaryDirectory(prefix="yoke-candidate-") as temp:
        scratch = Path(temp).resolve(strict=True)
        portable, bundled, digest = unpack_pair(args.directory, args.target, built, scratch)
        project = scratch / "project"
        project.mkdir()
        report = exercise(portable, bundled, project)
    print(json.dumps({"target": args.target, "binarySha256": digest, **report}))


if __name__ == "__main__":
    main()
