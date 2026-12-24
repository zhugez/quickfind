import importlib.util
import tempfile
import unittest
from pathlib import Path

SPEC = importlib.util.spec_from_file_location("benchmark_manifest", Path(__file__).with_name("benchmark-manifest.py"))
MODULE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MODULE)


class CorpusSnapshotTest(unittest.TestCase):
    def test_content_and_directory_changes_change_the_fingerprint(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "nested").mkdir()
            item = root / "nested" / "fixture.txt"
            item.write_text("before", encoding="utf-8")
            first, first_hash = MODULE.corpus_snapshot(root)
            self.assertEqual([entry["path"] for entry in first], ["nested", "nested/fixture.txt"])
            self.assertEqual(first[1]["sha256"], MODULE.digest_file(item)["sha256"])
            self.assertIn("modified_ns", first[1])
            item.write_text("after", encoding="utf-8")
            _, second_hash = MODULE.corpus_snapshot(root)
            self.assertNotEqual(first_hash, second_hash)

    def test_symlinks_are_rejected(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            target = root / "target"
            target.write_text("data", encoding="utf-8")
            link = root / "link"
            try:
                link.symlink_to(target)
            except (OSError, NotImplementedError):
                self.skipTest("symlink creation is not available")
            with self.assertRaisesRegex(ValueError, "symlink or reparse point"):
                MODULE.corpus_snapshot(root)


if __name__ == "__main__":
    unittest.main()
