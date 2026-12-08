# uangku-ocr

Local receipt OCR sidecar. It reads pixels into text with RapidOCR (PaddleOCR's
PP-OCR models as ONNX) and serves the result to the API over localhost. Receipt
images never leave the server.

The Rust API uses it in `auto` mode first, then falls back to an LLM when
`UANGKU_LLM_BASE_URL` is set (ADR-0006).

## Install (2 GB VPS, no GPU)

```sh
python3 -m venv /opt/uangku/venv-ocr
/opt/uangku/venv-ocr/bin/pip install -r requirements.txt
```

The first start downloads and warms the detection/recognition models (tens of
MB). Run it once by hand before enabling the service.

## Run

```sh
/opt/uangku/venv-ocr/bin/python server.py --host 127.0.0.1 --port 8090
```

`ocr/uangku-ocr.service` is the systemd unit. Keep it bound to `127.0.0.1`: the
sidecar has no authentication.

## API

| Request | Response |
| --- | --- |
| `GET /health` | `{"status":"ok","engine":"rapidocr"}` |
| `POST /ocr` with the image as the raw body | `{"text":"line\nline","lines":[{"text","box","score"}],"width","height"}` |

`text` is what the parser reads. `lines` keeps each detected line's four corner points
(pixels, clockwise from top-left) and recognition confidence; the API stores them with
captured scans as training data (ADR-0007).

Limits: 8 MB per image, one inference at a time (a 2-core box has no headroom for
parallel bursts). No language parameter: PP-OCR's Latin model covers Indonesian.

## How the API uses it

The API defaults to `UANGKU_OCR_PROVIDER=auto`: it calls this sidecar, and when the text
yields no total and `UANGKU_LLM_BASE_URL` is configured, it tries the vision model instead.
See `docs/adr/0006-local-ocr-with-llm-fallback.md`.

For the browser click-through, CI runs the API with `UANGKU_OCR_PROVIDER=fixture`, which
replays `tests/fixtures/receipts/text/lawson_qris.txt` and needs no sidecar.

## Measured here

On the fixture photos in `crates/api/tests/fixtures/receipts/`: about 0.8 s per
image on one core, and the Lawson receipt's line items and totals come out in
readable order. Accuracy on crumpled, angled phone photos is lower than a vision
model; that is what the LLM fallback is for.
