"""Run with python3 -m unittest discover -s .github/scripts -p test_musl.py."""
import hashlib
from pathlib import Path
import tempfile
import unittest

import musl


class Recipe(unittest.TestCase):
    def test_rejects_selectors_and_paths(self):
        for worker, source in [("../escape", "a" * 40), ("name", "main"), ("name", "a" * 39),
                               ("--option", "a" * 40), ("a\nb", "b" * 40)]:
            with self.subTest(worker=worker), self.assertRaises(ValueError):
                musl.validate(worker, source)

    def test_manifest_binds_both_commits_and_digests(self):
        with tempfile.TemporaryDirectory() as folder:
            binary = Path(folder, "worker.bin")
            binary.write_bytes(b"test input")
            row = musl.manifest("demo", "a" * 40, "b" * 40, binary)
            self.assertEqual(row, {
                "worker": "demo", "source": "a" * 40, "workflow": "b" * 40,
                "target": "x86_64-unknown-linux-musl",
                "recipe": hashlib.sha256(Path(musl.__file__).read_bytes()).hexdigest(),
                "sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
            })
