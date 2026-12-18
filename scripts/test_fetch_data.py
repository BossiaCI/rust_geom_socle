#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Tests of scripts/fetch-data against a local HTTP server: python3 scripts/test_fetch_data.py"""
import hashlib
import http.server
import importlib.machinery
import importlib.util
import tempfile
import threading
import unittest
from pathlib import Path

script = str(Path(__file__).resolve().with_name("fetch-data"))
loader = importlib.machinery.SourceFileLoader("fetch_data", script)
fd = importlib.util.module_from_spec(importlib.util.spec_from_loader("fetch_data", loader))
loader.exec_module(fd)

CONTENT = bytes(range(256)) * 40


class Handler(http.server.BaseHTTPRequestHandler):
    """/file supports ranges, /norange ignores them, /cut closes the connection halfway."""

    ranges = []

    def do_GET(self):
        start = 0
        header = self.headers.get("Range")
        Handler.ranges.append(header)
        if self.path == "/redirect":
            self.send_response(302)
            self.send_header("Location", "ftp://127.0.0.1/file")
            self.end_headers()
            return
        if self.path not in ("/file", "/norange", "/cut", "/empty"):
            self.send_error(404)
            return
        if header and self.path != "/norange":
            start = int(header[len("bytes=") : -1])
            self.send_response(206)
            self.send_header("Content-Range", f"bytes {start}-{len(CONTENT) - 1}/{len(CONTENT)}")
        else:
            self.send_response(200)
        body = b"" if self.path == "/empty" else CONTENT[start:]
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body[: len(CONTENT) // 2] if self.path == "/cut" else body)

    def log_message(self, *args):
        pass


class Download(unittest.TestCase):
    def setUp(self):
        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        threading.Thread(target=self.server.serve_forever, args=(0.01,), daemon=True).start()
        self.addCleanup(self.server.server_close)
        self.addCleanup(self.server.shutdown)
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.target = Path(folder.name) / "sub" / "data.bin"
        self.part = self.target.with_name("data.bin.part")
        schemes = fd.SCHEMES
        self.addCleanup(setattr, fd, "SCHEMES", schemes)
        fd.SCHEMES = ("http",)
        fd.RETRY_DELAY = 0
        self.addCleanup(fd.STOP.clear)
        Handler.ranges = []

    def entry(self, path="/file", **changes):
        url = f"http://127.0.0.1:{self.server.server_port}{path}"
        digest = hashlib.sha256(CONTENT).hexdigest()
        return {"path": "x", "url": url, "size": len(CONTENT), "sha256": digest, **changes}

    def write_part(self, data):
        self.part.parent.mkdir(parents=True)
        self.part.write_bytes(data)

    def assert_complete(self):
        self.assertEqual(self.target.read_bytes(), CONTENT)
        self.assertFalse(self.part.exists())

    def test_downloads_once(self):
        self.assertTrue(fd.fetch_file(self.target, self.entry()))
        self.assertFalse(fd.fetch_file(self.target, self.entry()))
        self.assertEqual(Handler.ranges, [None])
        self.assert_complete()

    def test_replaces_a_corrupted_file(self):
        self.target.parent.mkdir(parents=True)
        self.target.write_bytes(b"\0" * len(CONTENT))
        self.assertTrue(fd.fetch_file(self.target, self.entry()))
        self.assert_complete()

    def test_resumes_a_partial_file(self):
        self.write_part(CONTENT[:1000])
        fd.fetch_file(self.target, self.entry())
        self.assertEqual(Handler.ranges, ["bytes=1000-"])
        self.assert_complete()

    def test_restarts_when_the_server_ignores_ranges(self):
        self.write_part(CONTENT[:1000])
        fd.fetch_file(self.target, self.entry("/norange"))
        self.assert_complete()

    def test_recovers_from_a_cut_connection(self):
        fd.fetch_file(self.target, self.entry("/cut"))
        self.assertEqual(Handler.ranges, [None, f"bytes={len(CONTENT) // 2}-"])
        self.assert_complete()

    def assert_rejected(self, entry, message):
        with self.assertRaisesRegex(fd.DataError, message):
            fd.fetch_file(self.target, entry)
        self.assertFalse(self.target.exists())

    def test_rejects_unexpected_content(self):
        self.assert_rejected(self.entry(sha256="0" * 64), "unexpected content")
        self.assertFalse(self.part.exists())

    def test_rejects_a_file_that_is_too_large(self):
        self.assert_rejected(self.entry(size=10), "larger than the expected")

    def test_prints_the_hash_of_an_unpinned_file(self):
        entry = self.entry()
        digest = entry.pop("sha256")
        del entry["size"]
        self.assert_rejected(entry, digest)

    def test_accepts_an_empty_file(self):
        empty = self.entry("/empty", size=0, sha256=hashlib.sha256(b"").hexdigest())
        self.assertTrue(fd.fetch_file(self.target, empty))
        self.assertEqual(self.target.read_bytes(), b"")

    def test_stops_on_request_and_keeps_the_partial_file(self):
        self.write_part(CONTENT[:1000])
        fd.STOP.set()
        self.assert_rejected(self.entry(), "interrupted")
        self.assertEqual(self.part.read_bytes(), CONTENT[:1000])

    def test_refuses_a_second_process(self):
        folder = self.target.parent
        with fd.cache_lock(folder):
            with self.assertRaisesRegex(fd.DataError, "already downloading"):
                with fd.cache_lock(folder):
                    pass
        with fd.cache_lock(folder):  # Released.
            pass

    def test_does_not_retry_a_missing_file(self):
        self.assert_rejected(self.entry("/missing"), "HTTP 404")
        self.assertEqual(len(Handler.ranges), 1)

    def test_refuses_redirects_to_other_schemes(self):
        self.assert_rejected(self.entry("/redirect"), "not https")


class Manifests(unittest.TestCase):
    def test_parser_reads_the_subset(self):
        text = '# c\nname = "é \\"q\\""\n[[file]]\nsize = 12\n[[file]]\npath = "a"\n'
        self.assertEqual(fd.parse_subset(text), {"name": 'é "q"', "file": [{"size": 12}, {"path": "a"}]})

    def test_parser_refuses_the_rest(self):
        for text in ("a = [1]", "[table]", "a = 'x'", 'a = "x" # c', "a = 1\na = 2"):
            with self.subTest(text), self.assertRaises(fd.DataError):
                fd.parse_subset(text)

    def problems(self, **file):
        data = dict.fromkeys(fd.DATASET_KEYS, "x")
        entry = {"path": "a/b.txt", "url": "https://example.org/b", **file}
        return fd.check_manifest({**data, "group": "geodata", "file": [entry]}, "x")

    def test_accepts_a_correct_manifest(self):
        self.assertEqual(self.problems(), [])

    def test_refuses_paths_outside_the_cache(self):
        for path in ("../a", "/a", "a/../../b", "a//b", "C:/a", "a\\b", ""):
            with self.subTest(path):
                self.assertTrue(self.problems(path=path))

    def test_refuses_urls_that_are_not_https(self):
        self.assertTrue(self.problems(url="http://example.org/b"))
        self.assertTrue(self.problems(url="file:///etc/passwd"))

    def test_repository_manifests_are_valid(self):
        self.assertTrue(fd.validate(fd.MANIFESTS))


if __name__ == "__main__":
    unittest.main()
