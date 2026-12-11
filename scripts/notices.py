"""Regenerate redistribution notices from the exact Cargo resolution."""
import json
from pathlib import Path
import subprocess

graph = json.loads(subprocess.check_output(["cargo", "metadata", "--locked", "--format-version", "1"]))
chunks = ["SysTrace | Third-party software notices"]
for p in graph["packages"]:
    if p["name"] == "systrace":
        continue
    assert "MIT" in p["license"]
    base = Path(p["manifest_path"]).parent
    files = [base / ("LICENSE-MIT" if (base / "LICENSE-MIT").exists() else "LICENSE")]
    if "Unicode-3.0" in p["license"]:
        files.append(base / "LICENSE-UNICODE")
    chunks.append(f'{p["name"]} {p["version"]} | {p["license"]}')
    chunks.extend(f.read_text().strip() for f in files)
Path("THIRD_PARTY.txt").write_text("\n\n".join(chunks) + "\n")
