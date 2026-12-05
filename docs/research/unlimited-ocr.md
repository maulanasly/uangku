# Research: Baidu Unlimited-OCR

**Date:** 2026-12-05
**Question:** should the web app use Baidu's Unlimited-OCR instead of the local
RapidOCR sidecar (ADR-0006)?

**Answer: no, not for the current deployment.** It is built for long documents, needs a
GPU, and does not remove the receipt parser. Details below.

## What it is

A document parsing model from Baidu's ERNIE team, not a receipt extractor. It turns page
images into structured text (Markdown-like, with `<PAGE>` markers) and parses multi-page
documents in one request.

- v1 released June 2026, **v2 on 27 October 2026**.
- v2 replaces decoder attention with **Sparse Reference Sliding Window Attention**
  (SR-SWA): a fixed set of reference tokens (about 512) stays active, so per-step cost and
  memory stay roughly constant as a document grows.
- Reported at hundred-page scale: 7.0x and 5.6x per-step speedups over full attention and
  an earlier sliding-window variant; state of the art on MPDocBench and the authors'
  MarathonDocBench.
- 3B parameters, BF16 safetensors, **MIT license**.
- GitHub: 33.1k stars, 3.6k forks, 68 open issues, 37 commits, very active but young.
- Also served through Baidu AI Cloud (TextMind) and a public Hugging Face Space.

## Requirements

- Transformers path tested with Python 3.10, torch 2.13, bf16, on an **NVIDIA A800-80GB**.
- Serving uses **SGLang** with a custom wheel, a custom chat template, a custom n-gram
  logit processor, and CUDA-graph and memory tuning. There is no documented CPU path.
- No consumer-GPU guidance, and no inference provider hosts it on Hugging Face.

## Fit for this project

Target: 2 vCPU, 2 GB RAM, no GPU.

| Question | Finding |
| --- | --- |
| Runs on the VPS? | No. A 3B vision model needs GPU-class memory; BF16 weights alone are about 6 GB. |
| Better for a single receipt? | No. The advantage is document length; a receipt is one small photo. |
| Replaces the Rust parser? | No. Output is document text, not merchant, date, and line items JSON. |
| License | MIT, fine. |
| Integration | Medium to high risk: SGLang needs custom flags and a logit processor, so a plain OpenAI-style vision call is unlikely to work. |
| Privacy | Self-hosted is fine; the Baidu cloud API sends receipts off-host. |

## Where it could fit later

1. **Long or bulk documents** (multi-page invoices, statements), if that becomes a product
   need.
2. **A GPU host**, served through SGLang's OpenAI-compatible endpoint. It would need a
   dedicated adapter because of the `<PAGE><image>` prompt and custom parameters.
3. **Baidu Cloud API**, as a hosted option with new auth, unknown pricing, and receipts
   leaving the server.

## Recommendation

Keep the local RapidOCR sidecar and the ported parser. Spend effort on preprocessing
(deskew, crop, threshold) and, if hard photos matter, the existing vision fallback.

Revisit if the product adds long-document parsing, a GPU becomes available, or an
Indonesian receipt benchmark shows it clearly beating both the local engine and the LLM
fallback. A cheap first check is to run the fixture photos through the public Space and
feed its text into `crates/api/src/receipt_parser.rs`; no integration is needed for that.

## Sources

- Repository: https://github.com/baidu/Unlimited-OCR
- v2 paper: https://arxiv.org/abs/2610.39308
- v1 paper: https://arxiv.org/abs/2606.23050
- Model card: https://huggingface.co/baidu/Unlimited-OCR-2
- Demo: https://huggingface.co/spaces/baidu/Unlimited-OCR-2
