"""Local receipt OCR for Uangku: RapidOCR (PP-OCR ONNX) behind a small HTTP API.

The Rust API calls `POST /ocr` with the image bytes and expects `{"text": "..."}`.
Images never leave the host. See `README.md`.

Standard library only (plus rapidocr), so the sidecar has no web framework to keep
patched on a small VPS.
"""

import argparse
import ctypes
import gc
import io
import json
import math
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import cv2
import numpy as np
from PIL import Image
from rapidocr import RapidOCR
from rapidocr.inference_engine.onnxruntime.main import OrtInferSession
from rapidocr.utils.process_img import get_rotate_crop_image

MAX_BYTES = 8 * 1024 * 1024
# Far beyond a phone's photo: a small file can claim a size that would fill the memory.
MAX_PIXELS = 60_000_000
HALVE_PIXELS = 30_000_000

# Text is read from a copy this long at most, and found on a smaller one still. Finding
# is what needs memory, in proportion to its pixels: 790 MB at full size, 430 MB here.
# Fewer pixels than this start to lose items; see "Tuning" in README.md.
READ_SIDE = 2000
FIND_PIXELS = 1_600_000

ENGINE = {
    "Rec.rec_batch_num": 2,
    "EngineConfig.onnxruntime.intra_op_num_threads": 2,
}
MIN_SCORE = 0.5
# Photos being read or waiting; more are refused rather than kept past the API's timeout.
MAX_QUEUE = 8
# The models are dropped after this long without a photo, and load again in half a second.
IDLE_SECONDS = 300


class Busy(Exception):
    pass


class Unreadable(Exception):
    pass


_queue = threading.BoundedSemaphore(MAX_QUEUE)
# One photo at a time: a 2-core VPS has no room for parallel OCR bursts.
_engine_lock = threading.Lock()
_engine: RapidOCR | None = None
_last_used = time.monotonic()


def _session_options(defaults):
    def options(cfg):
        chosen = defaults(cfg)
        # Photos differ in size, so remembering each one's memory layout only grows.
        chosen.enable_mem_pattern = False
        # Waiting threads sleep instead of burning the CPU the rest of the app needs.
        chosen.add_session_config_entry("session.intra_op.allow_spinning", "0")
        return chosen

    return staticmethod(options)


# RapidOCR has no setting for these, nor for finding and reading at two sizes, so this
# file leans on its internals and requirements.txt pins it exactly.
OrtInferSession._init_sess_opts = _session_options(OrtInferSession._init_sess_opts)


def engine() -> RapidOCR:
    """The loaded models. Callers hold `_engine_lock`."""
    global _engine
    if _engine is None:
        _engine = RapidOCR(params=ENGINE)
        _engine._load_det_model()
        _engine._load_cls_model()
        _engine._load_rec_model()
    return _engine


def give_back_memory() -> None:
    gc.collect()
    try:
        ctypes.CDLL("libc.so.6").malloc_trim(0)
    except (OSError, AttributeError):
        pass  # Not glibc: the memory is reused rather than returned.


def release_when_idle() -> None:
    global _engine
    while True:
        time.sleep(30)
        with _engine_lock:
            if _engine is not None and time.monotonic() - _last_used > IDLE_SECONDS:
                _engine = None
                give_back_memory()


def shrink(image: np.ndarray, scale: float, how: int) -> np.ndarray:
    """Scaled down, to sides the models take: multiples of 32."""
    if scale >= 1:
        return image
    height, width = image.shape[:2]
    side = lambda n: max(32, round(n * scale / 32) * 32)  # noqa: E731
    return cv2.resize(image, (side(width), side(height)), interpolation=how)


def decode(data: bytes) -> tuple[np.ndarray, int, int]:
    """The upright photo, no larger than needed, with its full width and height."""
    try:
        with Image.open(io.BytesIO(data)) as header:
            pixels, longest = header.width * header.height, max(header.size)
            jpeg = header.format == "JPEG"
    except Exception as error:
        raise Unreadable("not an image") from error
    if pixels > MAX_PIXELS:
        raise Unreadable("image has too many pixels")
    # Huge JPEGs are decoded at half size directly, for a quarter of the memory. Not
    # ordinary ones: it blurs small print a little.
    half = jpeg and pixels >= HALVE_PIXELS and longest >= 2 * READ_SIDE
    flag = cv2.IMREAD_REDUCED_COLOR_2 if half else cv2.IMREAD_COLOR
    image = cv2.imdecode(np.frombuffer(data, np.uint8), flag)
    if image is None:
        raise Unreadable("image could not be decoded")
    height, width = image.shape[:2]
    if half:
        width, height = width * 2, height * 2
    return shrink(image, READ_SIDE / max(image.shape[:2]), cv2.INTER_LINEAR), width, height


def read_lines(ocr: RapidOCR, image: np.ndarray) -> list[tuple[str, np.ndarray, float]]:
    """Every line as its text, box in `image`'s pixels, and confidence."""
    height, width = image.shape[:2]
    small = shrink(image, math.sqrt(FIND_PIXELS / (height * width)), cv2.INTER_AREA)
    found = ocr._load_det_model()(small)
    if found.boxes is None or len(found.boxes) == 0:
        return []
    scale = [width / small.shape[1], height / small.shape[0]]
    boxes = [(np.array(box) * scale).astype(np.float32) for box in found.boxes]
    upright, _ = ocr.cls_and_rotate([get_rotate_crop_image(image, box) for box in boxes])
    read = ocr.recognize_txt(upright)
    return [
        (text.strip(), box, float(score))
        for text, box, score in zip(read.txts, boxes, read.scores)
        if text.strip() and score >= MIN_SCORE
    ]


def extract(data: bytes) -> dict:
    """Returns the joined text plus each detected line with its box and confidence.

    `text` is what the receipt parser reads. `lines` keeps the geometry the text
    alone loses (which price sits on which row), for training data and row grouping.
    Boxes are four [x, y] corners in image pixels, clockwise from top-left; `width` and
    `height` are the decoded image size.
    """
    global _last_used
    if not _queue.acquire(blocking=False):
        raise Busy
    try:
        with _engine_lock:
            try:
                image, width, height = decode(data)
                found = read_lines(engine(), image)
                scale = np.array([width / image.shape[1], height / image.shape[0]])
            finally:
                _last_used = time.monotonic()
        lines = [
            {"text": text, "box": (box * scale).round(1).tolist(), "score": round(score, 4)}
            for text, box, score in found
        ]
        return {
            "text": "\n".join(line["text"] for line in lines),
            "lines": lines,
            "width": width,
            "height": height,
        }
    finally:
        _queue.release()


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
        except Busy:
            self._send(503, {"error": "busy"})
        except Unreadable as error:
            self._send(422, {"error": str(error)})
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

    # Fails now rather than on someone's photo, and downloads the models the first time.
    with _engine_lock:
        engine()
    threading.Thread(target=release_when_idle, daemon=True).start()

    server = ThreadingHTTPServer((args.host, args.port), Handler)
    print(f"uangku-ocr listening on http://{args.host}:{args.port}", flush=True)
    server.serve_forever()


if __name__ == "__main__":
    main()
