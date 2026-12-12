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

Limits: 8 MB and 60 megapixels per image (`422` beyond, `413` for bytes), one photo at a
time with 7 waiting (`503` beyond; a 2-core box has no headroom for parallel bursts). The
models are unloaded after 5 minutes without a photo. No language parameter: PP-OCR's Latin model covers Indonesian.

## How the API uses it

The API defaults to `UANGKU_OCR_PROVIDER=auto`: it calls this sidecar, and when the text
yields no total and `UANGKU_LLM_BASE_URL` is configured, it tries the vision model instead.
See `docs/adr/0006-local-ocr-with-llm-fallback.md`.

For the browser click-through, CI runs the API with `UANGKU_OCR_PROVIDER=fixture`, which
replays `tests/fixtures/receipts/text/lawson_qris.txt` and needs no sidecar.

## Tuning

Finding text is what costs memory, in proportion to the pixels looked at; reading it is
cheap. So text is found on a 1.6-megapixel copy and read from a 2,000 px one. Measured on
two cores with 12-megapixel photos, 2026-12-12:

| | Before | Now |
| --- | --- | --- |
| Peak memory | 900 MB | 600 MB |
| Memory when idle | 370 MB | 120 MB |
| CPU per photo | 2.4 s | 2.0 s |

Accuracy was judged by the final parsed receipt, not by the text, on 8 receipts each also
tilted, darkened, blurred, curled, shrunk, and photographed from further away (72 photos):

| Text found on | Every item right |
| --- | --- |
| Full size, old row matching | 66 |
| Full size | 72 |
| 1.6 MP (chosen) | 72 |
| 1.2 MP | 69 |
| 1.0 MP | 70 |
| 0.8 MP | 64 |

Repeat that comparison before changing a size, a model, or the pinned `rapidocr` version.
The `tiny` models use less CPU but misread names and lost items.
