"""Release metadata and distribution checks must fail before publication."""

import hashlib
import importlib.util
import json
from pathlib import Path
import plistlib
import shutil
import tempfile
import unittest
import zipfile

ROOT = Path(__file__).resolve().parent.parent
SPEC = importlib.util.spec_from_file_location("release_metadata", ROOT / "scripts/check-release.py")
MODULE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MODULE)


class ReleaseMetadataTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        for name in ("Cargo.toml", "Cargo.lock", "CHANGELOG.md", "app/Info.plist", ".github/release.json"):
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / name, path)
        shutil.copytree(ROOT / "docs/releases", self.root / "docs/releases")
        self.version = plistlib.loads((ROOT / "app/Info.plist").read_bytes())["CFBundleShortVersionString"]

    def test_current_release_metadata_is_consistent(self):
        self.assertEqual(MODULE.validate(self.root), self.version)

    def test_mismatched_bundle_version_is_rejected(self):
        path = self.root / "app/Info.plist"
        info = plistlib.loads(path.read_bytes())
        info["CFBundleShortVersionString"] = "999.999.999"
        path.write_bytes(plistlib.dumps(info))
        with self.assertRaisesRegex(ValueError, "versions differ"):
            MODULE.validate(self.root)

    def test_stale_lockfile_is_rejected(self):
        path = self.root / "Cargo.lock"
        path.write_text(path.read_text().replace(f'version = "{self.version}"', 'version = "999.999.999"'))
        with self.assertRaisesRegex(ValueError, "Cargo.lock"):
            MODULE.validate(self.root)

    def test_missing_release_notes_is_rejected(self):
        (self.root / "docs/releases" / f"v{self.version}.md").unlink()
        with self.assertRaisesRegex(ValueError, "Release notes"):
            MODULE.validate(self.root)

    def test_different_publication_version_is_rejected(self):
        path = self.root / ".github/release.json"
        plan = json.loads(path.read_text())
        plan["version"] = "999.999.999"
        path.write_text(json.dumps(plan))
        with self.assertRaisesRegex(ValueError, "publication plan version"):
            MODULE.validate(self.root)

    def test_string_publish_flag_cannot_enable_publication(self):
        path = self.root / ".github/release.json"
        plan = json.loads(path.read_text())
        plan["publish"] = "true"
        path.write_text(json.dumps(plan))
        with self.assertRaisesRegex(ValueError, "boolean publish flag"):
            MODULE.validate(self.root)


class ReleaseAssetTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.archive = Path(temporary.name) / "cmd-kana-1.0.0-macos.zip"
        self.checksum = self.archive.with_suffix(".zip.sha256")
        self.make_zip("cmd-kana.app/Contents/MacOS/cmd-kana")

    def make_zip(self, entry):
        with zipfile.ZipFile(self.archive, "w") as bundle:
            bundle.writestr(entry, b"app")
        digest = hashlib.sha256(self.archive.read_bytes()).hexdigest()
        self.checksum.write_text(f"{digest}  {self.archive.name}\n")

    def assets(self):
        return [{"name": path.name, "state": "uploaded", "size": path.stat().st_size,
                 "digest": "sha256:" + hashlib.sha256(path.read_bytes()).hexdigest()}
                for path in (self.archive, self.checksum)]

    def test_accepts_matching_files_in_either_order(self):
        MODULE.validate_archive(self.archive)
        MODULE.validate_uploaded_assets(self.archive, {"assets": self.assets()[::-1]})

    def test_checksum_must_name_the_archive_being_verified(self):
        other = self.archive.with_name("other.zip")
        shutil.copyfile(self.archive, other)
        self.checksum.write_text(self.checksum.read_text().replace(self.archive.name, other.name))
        with self.assertRaisesRegex(ValueError, "filename mismatch"):
            MODULE.validate_archive(self.archive)

    def test_refuses_unexpected_entries_before_extraction(self):
        link = zipfile.ZipInfo("cmd-kana.app/link")
        link.external_attr = 0o120777 << 16
        for entry in ("outside", "cmd-kana.app/../outside", "cmd-kana.app/._metadata", link):
            with self.subTest(entry=entry):
                self.make_zip(entry)
                with self.assertRaisesRegex(ValueError, "Unexpected ZIP entry"):
                    MODULE.validate_archive(self.archive)

    def test_rejects_oversized_archive_before_hashing(self):
        with self.archive.open("wb") as archive:
            archive.truncate(MODULE.MAX_ARCHIVE_SIZE + 1)
        with self.assertRaisesRegex(ValueError, "100 MiB"):
            MODULE.validate_archive(self.archive)

    def test_rejects_missing_or_unexpected_uploads(self):
        assets = self.assets()
        for uploaded in (assets[:1], assets + [{"name": "other.zip"}], assets[:1] * 2):
            with self.assertRaises(ValueError):
                MODULE.validate_uploaded_assets(self.archive, {"assets": uploaded})

    def test_rejects_unfinished_or_mismatched_uploads(self):
        for index in (0, 1):
            for field, value in (("state", "starter"), ("size", 1), ("digest", "sha256:" + "0" * 64),
                                 ("digest", None)):
                with self.subTest(index=index, field=field, value=value):
                    assets = self.assets()
                    assets[index][field] = value
                    with self.assertRaisesRegex(ValueError, "GitHub asset"):
                        MODULE.validate_uploaded_assets(self.archive, {"assets": assets})


if __name__ == "__main__":
    unittest.main()
