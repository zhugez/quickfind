#!/usr/bin/env python3
import argparse
import hashlib
import json
import os
import platform
import stat
import sys
from datetime import datetime, timezone
from pathlib import Path


def digest_file(path):
    before = path.stat()
    if not stat.S_ISREG(before.st_mode):
        raise ValueError(f"not a regular file: {path}")
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for block in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(block)
    after = path.stat()
    identity = lambda item: (item.st_size, item.st_mtime_ns, item.st_dev, item.st_ino)
    if identity(before) != identity(after):
        raise RuntimeError(f"file changed while hashing: {path}")
    return {"size": after.st_size, "modified_ns": after.st_mtime_ns, "sha256": digest.hexdigest()}


def corpus_snapshot(root):
    entries = []
    pending = [root]
    while pending:
        directory = pending.pop()
        children = sorted(directory.iterdir(), key=lambda path: (path.name.casefold(), path.name))
        for path in children:
            relative = path.relative_to(root).as_posix()
            metadata = path.lstat()
            if stat.S_ISLNK(metadata.st_mode) or getattr(metadata, "st_file_attributes", 0) & 0x400:
                raise ValueError(f"corpus contains a symlink or reparse point: {path}")
            if stat.S_ISDIR(metadata.st_mode):
                entries.append({"path": relative, "kind": "directory"})
                pending.append(path)
            elif stat.S_ISREG(metadata.st_mode):
                entries.append({"path": relative, "kind": "file", **digest_file(path)})
            else:
                raise ValueError(f"unsupported filesystem entry: {path}")
    entries.sort(key=lambda item: (item["path"].casefold(), item["path"]))
    encoded = json.dumps(entries, ensure_ascii=True, separators=(",", ":")).encode("utf-8")
    return entries, hashlib.sha256(encoded).hexdigest()


def executable(path):
    resolved = path.resolve(strict=True)
    return {"path": str(resolved), **digest_file(resolved)}


def main():
    parser = argparse.ArgumentParser(description="Fingerprint a corpus and two benchmark executables.")
    parser.add_argument("--corpus", type=Path, required=True)
    parser.add_argument("--baseline-exe", type=Path, required=True)
    parser.add_argument("--candidate-exe", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()

    root = args.corpus.absolute()
    try:
        metadata = root.lstat()
    except OSError as error:
        parser.error(f"cannot read --corpus: {error}")
    if stat.S_ISLNK(metadata.st_mode) or getattr(metadata, "st_file_attributes", 0) & 0x400:
        parser.error("--corpus cannot be a symlink or reparse point")
    if not stat.S_ISDIR(metadata.st_mode):
        parser.error("--corpus must be a directory")
    if args.output.exists():
        parser.error("--output already exists; choose a new path to avoid overwriting evidence")
    entries, fingerprint = corpus_snapshot(root)
    total_bytes = sum(item.get("size", 0) for item in entries)
    manifest = {
        "schema_version": 1,
        "created_utc": datetime.now(timezone.utc).isoformat(),
        "host": {
            "os": platform.platform(),
            "architecture": platform.machine(),
            "logical_cpu_count": os.cpu_count(),
            "python": sys.version.split()[0],
        },
        "corpus": {
            "root": str(root),
            "entry_count": len(entries),
            "file_count": sum(item["kind"] == "file" for item in entries),
            "total_file_bytes": total_bytes,
            "fingerprint_sha256": fingerprint,
            "entries": entries,
        },
        "executables": {
            "baseline": executable(args.baseline_exe),
            "candidate": executable(args.candidate_exe),
        },
        "scope": "Preflight fingerprint only. Does not launch Fynix or measure performance.",
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with args.output.open("x", encoding="utf-8", newline="\n") as output:
        json.dump(manifest, output, ensure_ascii=False, indent=2)
        output.write("\n")
    print(f"Wrote {args.output}: {len(entries)} entries, {total_bytes} file bytes, corpus SHA-256 {fingerprint}")


if __name__ == "__main__":
    main()
