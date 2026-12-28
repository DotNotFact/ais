"""Exercise the API protocol and real FLAC conversion without loading a model."""
import json
import subprocess
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
from types import SimpleNamespace

import ace_worker as worker


def flac(source):
    return subprocess.check_output(["ffmpeg", "-v", "error", "-f", "lavfi", "-i", source,
                                    "-c:a", "flac", "-f", "flac", "pipe:1"], timeout=20)


class SongTests(unittest.TestCase):
    def test_delivery(self):
        calls = []
        sample = flac("sine=frequency=440:duration=32.28:sample_rate=48000")

        class Handler(BaseHTTPRequestHandler):
            def do_GET(self):
                body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
                calls.append((self.path, json.loads(body) if body else None))
                item = dict(filename="take 1.flac", subfolder="", type="temp")
                responses = {
                    "/prompt": {"prompt_id": "test"},
                    "/history/test": {"test": {
                        "status": dict(completed=True, status_str="success"),
                        "outputs": {"8": {"audio": [item]}}}},
                    "/queue": {"queue_running": [], "queue_pending": []},
                    "/view?filename=take+1.flac&subfolder=&type=temp": sample,
                    "/free": b"",
                }
                result = responses[self.path]
                self.send_response(200)
                self.end_headers()
                self.wfile.write(result if isinstance(result, bytes) else json.dumps(result).encode())

            do_POST = do_GET

        with HTTPServer(("127.0.0.1", 0), Handler) as server, tempfile.TemporaryDirectory() as d:
            thread = threading.Thread(target=server.serve_forever, daemon=True)
            thread.start()
            self.addCleanup(thread.join, 2)
            args = SimpleNamespace(seed=42, out=Path(d), timeout=10, io_timeout=15)

            def api(path, body=None):
                return worker.request(f"http://127.0.0.1:{server.server_port}", 10, path, body)

            try:
                result = worker.run(api, args, lambda *a, **kw: None)
            finally:
                server.shutdown()
            self.assertEqual(result["samples_per_channel"], 1548800)
            self.assertEqual(result, worker.check_song(Path(d) / "song.wav"))
            self.assertGreater(len(result["mix_windows"]), 0)
            prompt = calls[0][1]["prompt"]
            self.assertEqual(prompt["2"]["inputs"]["lyrics"].count("Лови, лови"), 2)
            self.assertEqual(prompt["6"]["inputs"]["seed"], 42)
            self.assertEqual(calls[-1], ("/free", dict(unload_models=True, free_memory=True)))

    def test_failure_leaves_other_jobs_alone(self):
        for key in ("queue_running", "queue_pending"):
            calls = []

            def api(path, body=None):
                calls.append(path)
                return {"/prompt": {"prompt_id": "test"},
                        "/history/test": {"test": {"status": {"status_str": "error"}}},
                        "/queue": {"queue_running": [], "queue_pending": [], key: ["other"]}}[path]

            with self.assertRaisesRegex(RuntimeError, "job failed"):
                worker.run(api, SimpleNamespace(seed=1, timeout=1), lambda *a, **kw: None)
            self.assertEqual(calls, ["/prompt", "/history/test", "/queue"])

    def test_no_padding_or_silent_replacement(self):
        with tempfile.TemporaryDirectory() as d:
            existing = Path(d) / "song.wav"
            existing.write_bytes(b"keep")
            for duration, error in [(1, "length"), (33, "Silent")]:
                with self.assertRaisesRegex(ValueError, error):
                    worker.export_song(flac(f"anullsrc=r=48000:d={duration}"), Path(d), 15)
                self.assertEqual(existing.read_bytes(), b"keep")


if __name__ == "__main__":
    unittest.main()
