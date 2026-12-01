"""Verify candidate package presence and write SHA-256 checksums."""

import argparse
import hashlib
from pathlib import Path

EXPECTED = {
    "x86_64-pc-windows-msvc": (".exe", ".msi"),
    "x86_64-unknown-linux-gnu": (".deb", ".AppImage"),
    "x86_64-apple-darwin": (".dmg",),
    "aarch64-apple-darwin": (".dmg",),
}


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("target", choices=EXPECTED)
    parser.add_argument("bundle_dir", type=Path)
    args = parser.parse_args()
    root = args.bundle_dir.resolve(strict=True)
    files = sorted(path for path in root.rglob("*") if path.is_file() and path.name != "SHA256SUMS")
    if any(path.is_symlink() for path in files):
        raise SystemExit("Artifact directory contains a symbolic link")
    missing = [suffix for suffix in EXPECTED[args.target] if not any(path.name.endswith(suffix) for path in files)]
    if missing:
        raise SystemExit("Missing installer formats: " + ", ".join(missing))
    if any(path.stat().st_size == 0 for path in files):
        raise SystemExit("An artifact is empty")
    lines = [f"{sha256(path)}  {path.relative_to(root).as_posix()}" for path in files]
    (root / "SHA256SUMS").write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"Verified {len(files)} files and wrote SHA256SUMS")


if __name__ == "__main__":
    main()
