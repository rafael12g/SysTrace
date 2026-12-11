"""Heuristic review of all committed blobs, staged files and unpacked release files."""
import re
import subprocess
from pathlib import Path

patterns = [
    rb"/home/[a-zA-Z0-9._-]+/", rb"-----BEGIN [A-Z ]*PRIVATE KEY-----",
    rb"(?:gh[pousr]_|github_pat_)[a-zA-Z0-9_]{28,}", rb"AKIA[A-Z0-9]{16}",
    rb"sk-(?:proj-)?[a-zA-Z0-9_-]{32,}", rb"(?i)(?:api[_-]?key|password|token)\s*=\s*['\"][^'\"]{8,}",
    rb"(?i)https?://[^/\s:]+:[^/\s@]+@", rb"(?i)(?:machine-id|serial_number)[:=]\s*\w{5,}"
]
bad = []
seen = set()


def git(*args):
    return subprocess.check_output(["git", *args])


def inspect(data, name):
    for i, pattern in enumerate(patterns):
        if re.search(pattern, data):
            bad.append((name, i))


for line in git("rev-list", "--objects", "--all").decode().splitlines():
    obj, _, name = line.partition(" ")
    if not name or git("cat-file", "-t", obj) != b"blob\n":
        continue
    seen.add(obj)
    inspect(git("cat-file", "blob", obj), name)
for entry in git("ls-files", "-s", "-z").decode().split("\0"):
    if not entry:
        continue
    meta, name = entry.split("\t", 1)
    obj = meta.split()[1]
    if obj not in seen:
        inspect(git("cat-file", "blob", obj), name)
        seen.add(obj)
inspect(git("log", "--all", "--format=%an %ae %B"), "commit metadata")
for p in Path("dist").glob("*"):
    if p.is_file():
        inspect(p.read_bytes(), str(p))
print(f"Reviewed {len(seen)} Git blobs, commit messages and local dist files")
if bad:
    raise SystemExit(f"Review flagged files and rule indices: {bad}")
