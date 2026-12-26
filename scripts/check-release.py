#!/usr/bin/env python3
"""Check release metadata, distribution ZIPs and GitHub uploads without a macOS SDK."""

import argparse
import hashlib
import json
from pathlib import Path
import plistlib
import re
import stat
import sys
import zipfile


MAX_ARCHIVE_SIZE = 100 * 1024 * 1024


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(65536), b""):
            digest.update(chunk)
    return digest.hexdigest()


def validate_archive(archive):
    if not 0 < archive.stat().st_size <= MAX_ARCHIVE_SIZE:
        raise ValueError("ZIP must be non-empty and at most 100 MiB")
    checksum = archive.with_suffix(".zip.sha256")
    # Verify the requested ZIP, never a path supplied by the checksum file.
    expected = f"{sha256(archive)}  {archive.name}\n".encode("ascii")
    if checksum.stat().st_size != len(expected) or checksum.read_bytes() != expected:
        raise ValueError("ZIP checksum or filename mismatch")
    with zipfile.ZipFile(archive) as bundle:
        entries = bundle.infolist()
        if not 0 < len(entries) <= 10000 or sum(e.file_size for e in entries) > 4 * MAX_ARCHIVE_SIZE:
            raise ValueError("ZIP exceeds the updater's extraction limits or is empty")
        for entry in entries:
            parts = entry.filename.rstrip("/").split("/")
            if (
                parts[0] != "cmd-kana.app" or "\\" in entry.filename
                or any(p in ("", ".", "..") or p.startswith("._") for p in parts)
                or stat.S_ISLNK(entry.external_attr >> 16)
            ):
                raise ValueError(f"Unexpected ZIP entry: {entry.filename!r}")


def validate_uploaded_assets(archive, release):
    files = (archive, archive.with_suffix(".zip.sha256"))
    assets = release.get("assets") if isinstance(release, dict) else None
    if not isinstance(assets, list) or len(assets) != len(files):
        raise ValueError("Expected exactly the distribution ZIP and its checksum")
    for path in files:
        asset = next((a for a in assets if isinstance(a, dict) and a.get("name") == path.name), None)
        if (
            not asset or asset.get("state") != "uploaded"
            or asset.get("size") != path.stat().st_size
            or asset.get("digest") != "sha256:" + sha256(path)
        ):
            raise ValueError(f"GitHub asset missing or does not match the verified file: {path.name}")


def validate(root):
    cargo = (root / "Cargo.toml").read_text()
    match = re.search(r'^version = "(\d+\.\d+\.\d+)"$', cargo, re.MULTILINE)
    if not match:
        raise ValueError("Cargo.toml must contain a stable MAJOR.MINOR.PATCH version")
    version = match.group(1)
    info = plistlib.loads((root / "app/Info.plist").read_bytes())
    if info.get("CFBundleShortVersionString") != version:
        raise ValueError("Cargo.toml and Info.plist versions differ")
    if not str(info.get("CFBundleVersion", "")).isdigit():
        raise ValueError("CFBundleVersion must be numeric")
    lock = (root / "Cargo.lock").read_text()
    if not re.search(r'name = "cmd-kana"\nversion = "' + re.escape(version) + '"', lock):
        raise ValueError("Cargo.lock has not been updated")
    changelog = (root / "CHANGELOG.md").read_text()
    if not re.search(r'^## \[' + re.escape(version) + r'\] - \d{4}-\d{2}-\d{2}$', changelog, re.MULTILINE):
        raise ValueError("CHANGELOG.md has no dated entry for this version")
    for suffix in (".md", "-checklist.md"):
        if not (root / "docs/releases" / ("v" + version + suffix)).is_file():
            raise ValueError("Release notes or validation checklist are missing")
    plan = json.loads((root / ".github/release.json").read_text())
    if plan.get("version") != version:
        raise ValueError("Release publication plan version differs from the app")
    if plan.get("distribution") != "unnotarized" or type(plan.get("publish")) is not bool:
        raise ValueError("Release plan must explicitly select unnotarized distribution and a boolean publish flag")
    return version


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version-only", action="store_true")
    parser.add_argument("--archive", type=Path, help="Verify a distribution ZIP and its .sha256 file")
    parser.add_argument("--uploaded-assets", type=Path, help="Compare with gh release view --json assets")
    args = parser.parse_args()
    if args.uploaded_assets and not args.archive:
        parser.error("--uploaded-assets requires --archive")
    try:
        version = validate(Path(__file__).resolve().parent.parent)
        if args.archive:
            base = f"cmd-kana-{version}-macos"
            if args.archive.name not in (base + ".zip", base + "-notarized.zip"):
                raise ValueError("Unexpected archive name")
            validate_archive(args.archive)
        if args.uploaded_assets:
            validate_uploaded_assets(args.archive, json.loads(args.uploaded_assets.read_text()))
    except (OSError, ValueError, plistlib.InvalidFileException, zipfile.BadZipFile) as error:
        print(f"Release validation error: {error}", file=sys.stderr)
        return 1
    print(version if args.version_only else f"Release validation passed: v{version}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
