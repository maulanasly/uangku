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
# Sized for a 2 GB server, with a 1 GB ceiling in uangku-ocr.service. A 12-megapixel
# phone photo peaks near 830 MB with these settings, against 920 MB at RapidOCR's
# default batch of 6. The side length stays at its default: shrinking it to 1,500 px
# moved text boxes enough to pair a price with the wrong row on a real receipt.
ENGINE = {
    "Rec.rec_batch_num": 2,
    "EngineConfig.onnxruntime.intra_op_num_threads": 2,
}
# One inference at a time: a 2-core VPS has no room for parallel OCR bursts.
# Re-entrant: `extract` holds it while `engine()` may take it again on a cold start.
_engine_lock = threading.RLock()
_engine: RapidOCR | None = None


def engine() -> RapidOCR:
    global _engine
    if _engine is None:
        with _engine_lock:
            if _engine is None:
                _engine = RapidOCR(params=ENGINE)
    return _engine


def extract(data: bytes) -> dict:
    """Returns the joined text plus each detected line with its box and confidence.

    `text` is what the receipt parser reads. `lines` keeps the geometry the text
    alone loses (which price sits on which row), for training data and future
    row grouping. Boxes are four [x, y] corners in image pixels, clockwise from
    top-left; `width` and `height` are the decoded image size.
    """
    suffix = ".png" if data.startswith(b"\x89PNG") else ".jpg"
    path = None
    try:
        with tempfile.NamedTemporaryFile(suffix=suffix, delete=False) as handle:
            handle.write(data)
            path = handle.name
        with _engine_lock:
            result = engine()(path)
        txts = result.txts or ()
        boxes = result.boxes if result.boxes is not None else [None] * len(txts)
        scores = result.scores or [None] * len(txts)
        lines = []
        for text, box, score in zip(txts, boxes, scores):
            if not text or not text.strip():
                continue
            lines.append(
                {
                    "text": text.strip(),
                    "box": [[round(float(x), 1), round(float(y), 1)] for x, y in box]
                    if box is not None
                    else None,
                    "score": round(float(score), 4) if score is not None else None,
                }
            )
        height, width = (result.img.shape[:2]) if result.img is not None else (None, None)
        return {
            "text": "\n".join(line["text"] for line in lines),
            "lines": lines,
            "width": width,
            "height": height,
        }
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
            self._send(200, extract(data))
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
