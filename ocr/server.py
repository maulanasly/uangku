"""Local receipt OCR for Uangku: RapidOCR (PP-OCR ONNX) behind a small HTTP API.

The Rust API calls `POST /ocr` with the image bytes and expects `{"text": "..."}`.
Images never leave the host. See `README.md`.

Standard library only (plus rapidocr), so the sidecar has no web framework to keep
patched on a small VPS.
"""

import argparse
import json
import os
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from rapidocr import RapidOCR

MAX_BYTES = 8 * 1024 * 1024
# One inference at a time: a 2-core VPS has no room for parallel OCR bursts.
_engine_lock = threading.Lock()
_engine: RapidOCR | None = None


def engine() -> RapidOCR:
    global _engine
    if _engine is None:
        with _engine_lock:
            if _engine is None:
                _engine = RapidOCR()
    return _engine


def extract_text(data: bytes) -> str:
    suffix = ".png" if data.startswith(b"\x89PNG") else ".jpg"
    path = None
    try:
        with tempfile.NamedTemporaryFile(suffix=suffix, delete=False) as handle:
            handle.write(data)
            path = handle.name
        with _engine_lock:
            result = engine()(path)
        lines = [line.strip() for line in (result.txts or []) if line and line.strip()]
        return "\n".join(lines)
    finally:
        if path and os.path.exists(path):
            os.unlink(path)


class Handler(BaseHTTPRequestHandler):
    server_version = "uangku-ocr/0.1"

    def _send(self, status: int, payload: dict) -> None:
        body = json.dumps(payload).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self) -> None:  # noqa: N802 - stdlib naming
        if self.path == "/health":
            self._send(200, {"status": "ok", "engine": "rapidocr"})
        else:
            self._send(404, {"error": "not found"})

    def do_POST(self) -> None:  # noqa: N802 - stdlib naming
        if self.path != "/ocr":
            self._send(404, {"error": "not found"})
            return
        length = int(self.headers.get("Content-Length") or 0)
        if length <= 0:
            self._send(422, {"error": "empty body"})
            return
        if length > MAX_BYTES:
            self._send(413, {"error": "image too large"})
            return
        data = self.rfile.read(length)
        try:
            self._send(200, {"text": extract_text(data)})
        except Exception as error:  # noqa: BLE001 - reported to the API as a provider error
            self._send(500, {"error": f"OCR failed: {error}"})

    def log_message(self, fmt: str, *args) -> None:
        # Keep the journal quiet: the API logs the useful events.
        return


def main() -> None:
    parser = argparse.ArgumentParser(description="Uangku receipt OCR sidecar")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=8090)
    args = parser.parse_args()

    # Warm up so the first user request does not pay model loading.
    engine()

    server = ThreadingHTTPServer((args.host, args.port), Handler)
    print(f"uangku-ocr listening on http://{args.host}:{args.port}", flush=True)
    server.serve_forever()


if __name__ == "__main__":
    main()
