"""Run with python3 -m unittest discover -s .github/scripts -p test_musl.py."""
import hashlib
import platform
import struct
import subprocess
from unittest.mock import patch
from pathlib import Path
import tempfile
import unittest

import musl


def elf(extra=0):
    data = bytearray(192)
    data[:7] = b"\x7fELF\x02\x01\x01"
    struct.pack_into("<HH", data, 16, 3, 62)
    struct.pack_into("<Q", data, 32, 64)
    struct.pack_into("<HH", data, 54, 56, 2)
    struct.pack_into("<IIQQQQQQ", data, 64, 1, 5, 0, 0, 0, 192, 192, 4096)
    struct.pack_into("<IIQQQQQQ", data, 120, extra, 0, 176, 0, 0, 16, 16, 8)
    return data


class Recipe(unittest.TestCase):
    def test_only_branch_ancestry(self):
        with tempfile.TemporaryDirectory() as folder:
            git = ["git", "-C", folder, "-c", "user.name=Example", "-c", "user.email=test@example.org",
                   "-c", "commit.gpgsign=false"]
            def run(*args):
                return subprocess.check_output([*git, *args], text=True).strip()
            run("init", "-q")
            run("commit", "-q", "--allow-empty", "-m", "base")
            base = run("rev-parse", "HEAD")
            run("commit", "-q", "--allow-empty", "-m", "new")
            head = run("rev-parse", "HEAD")
            for ref in ("refs/tags/release", "refs/pull/1/head", "refs/remotes/other/main"):
                run("update-ref", ref, head)
            with self.assertRaises(ValueError):
                musl.check_source(git, base)
            run("update-ref", "refs/remotes/origin/topic", head)
            musl.check_source(git, base)

    def test_static_x86_64(self):
        with tempfile.TemporaryDirectory() as folder:
            binary = Path(folder, "worker.bin")
            dynamic, arm = elf(2), elf()
            dynamic[176], arm[18] = 1, 183
            for contents in [b"short", elf(3), dynamic, arm]:
                binary.write_bytes(contents)
                with self.assertRaises(ValueError):
                    musl.check_binary(binary)
            binary.write_bytes(elf(2))
            musl.check_binary(binary)

    def test_rejects_selectors_and_paths(self):
        for worker, source in [("../escape", "a" * 40), ("name", "main"), ("name", "a" * 39),
                               ("--option", "a" * 40), ("a\nb", "b" * 40)]:
            with self.subTest(worker=worker), self.assertRaises(ValueError):
                musl.validate(worker, source)

    def test_manifest_binds_both_commits_and_digests(self):
        with tempfile.TemporaryDirectory() as folder:
            binary = Path(folder, "worker.bin")
            binary.write_bytes(elf())
            with patch("subprocess.check_output", return_value="gh version 2.107.0 (test)"):
                row = musl.manifest("demo", "a" * 40, "b" * 40, binary, "3.13.1")
            self.assertEqual(row, {
                "tools": {"build_python": "3.13.1", "attest_python": platform.python_version(), "publish_gh": "2.107.0"},
                "worker": "demo", "source": "a" * 40, "workflow": "b" * 40,
                "target": "x86_64-unknown-linux-musl",
                "recipe": hashlib.sha256(Path(musl.__file__).read_bytes()).hexdigest(),
                "sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
            })
