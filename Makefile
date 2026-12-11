# Uangku web stack: Rust API, SvelteKit SPA, local OCR sidecar.
#
# The Flutter app is untouched by this file; its commands are in AGENTS.md.
# Run `make` (or `make help`) for the list.

SHELL := /usr/bin/env bash
.DEFAULT_GOAL := help

API_DIR   := crates/api
WEB_DIR   := apps/web
OCR_DIR   := ocr
OCR_VENV  := $(OCR_DIR)/.venv
API_BIN   := $(API_DIR)/target/release/uangku-api
# Throwaway database for the click-through, never the real one.
E2E_DB    := /tmp/uangku-e2e.sqlite
E2E_MAIL  := /tmp/uangku-e2e-mail

.PHONY: help install install-api install-web install-ocr \
        dev dev-api dev-web dev-ocr \
        check check-api check-web check-ocr \
        test test-api test-web e2e \
        build build-web build-embed run preview \
        backup pull-backups export-scans reset-db fmt clean

help: ## List the targets
	@awk 'BEGIN {FS = ":.*## "} /^[a-zA-Z0-9_-]+:.*## / {printf "  \033[1m%-14s\033[0m %s\n", $$1, $$2}' $(MAKEFILE_LIST)

install: install-api install-web ## Install API and web dependencies

install-api: ## Fetch Rust crates
	cd $(API_DIR) && cargo fetch

install-web: ## Install web dependencies
	cd $(WEB_DIR) && npm ci

install-ocr: ## Create the sidecar venv and install RapidOCR
	python3 -m venv $(OCR_VENV)
	$(OCR_VENV)/bin/pip install --upgrade pip
	$(OCR_VENV)/bin/pip install -r $(OCR_DIR)/requirements.txt

dev: ## Run the API and the SPA together (Ctrl-C stops both)
	@trap 'kill 0' EXIT INT TERM; \
	( cd $(API_DIR) && cargo run ) & \
	( cd $(WEB_DIR) && npm run dev ) & \
	wait

dev-api: ## Run only the API on :8080
	cd $(API_DIR) && cargo run

dev-web: ## Run only the SPA on :5173 (proxies /api to :8080)
	cd $(WEB_DIR) && npm run dev

dev-ocr: ## Run the local OCR sidecar on :8090
	cd $(OCR_DIR) && .venv/bin/python server.py --host 127.0.0.1 --port 8090

check: check-api check-web check-ocr ## Lint and type-check everything

check-api: ## cargo fmt --check and clippy
	cd $(API_DIR) && cargo fmt --check
	cd $(API_DIR) && cargo clippy --all-targets -- -D warnings

check-web: ## svelte-check
	cd $(WEB_DIR) && npm run check

check-ocr: ## Byte-compile the sidecar
	python3 -m py_compile $(OCR_DIR)/server.py

test: test-api test-web ## Run API and web unit tests

test-api: ## Rust tests (parser, API, auth, backups, providers)
	cd $(API_DIR) && cargo test

test-web: ## Vitest
	cd $(WEB_DIR) && npm test

# Starts the embedded binary with the fixture OCR provider, so the scan step
# needs no sidecar or network provider.
e2e: build-web ## Browser click-through against the embedded binary
	cd $(API_DIR) && cargo build --features embed-web
	@set -e; \
	cd $(API_DIR); \
	rm -f $(E2E_DB) $(E2E_DB)-wal $(E2E_DB)-shm; rm -rf $(E2E_MAIL); \
	UANGKU_DATABASE_URL=sqlite://$(E2E_DB) \
	UANGKU_SECURE_COOKIES=0 \
	UANGKU_MAIL_DIR=$(E2E_MAIL) UANGKU_PUBLIC_URL=http://127.0.0.1:8080 \
	UANGKU_OCR_PROVIDER=fixture \
	UANGKU_OCR_FIXTURE_FILE=tests/fixtures/receipts/text/lawson_qris.txt \
	./target/debug/uangku-api >/tmp/uangku-e2e-api.log 2>&1 & \
	api_pid=$$!; \
	trap 'kill $$api_pid 2>/dev/null || true; wait $$api_pid 2>/dev/null || true' EXIT INT TERM; \
	for _ in $$(seq 1 30); do curl -fsS http://127.0.0.1:8080/health >/dev/null && break; sleep 1; done; \
	cd ../../$(WEB_DIR) && BASE=http://127.0.0.1:8080 MAIL_DIR=$(E2E_MAIL) npm run e2e

build: build-embed ## Build the single deployable binary

build-web: ## Build the SPA into apps/web/build
	cd $(WEB_DIR) && npm run build

build-embed: build-web ## Build the release binary with the SPA embedded
	cd $(API_DIR) && cargo build --release --features embed-web
	@echo "binary: $(API_BIN)"

run: build-embed ## Run the single binary on :8080
	UANGKU_DATABASE_URL=$${UANGKU_DATABASE_URL:-sqlite://./$(API_DIR)/data/uangku.sqlite} $(API_BIN)

preview: ## Serve the last SPA build on :4173
	cd $(WEB_DIR) && npm run preview

# Brings the server's snapshots and receipt photos here, then proves the newest one
# can be restored. Run it from cron on this machine for an off-server copy:
#   make pull-backups VPS=root@your-server
pull-backups: ## Copy the VPS backups here and check the newest (VPS=user@host)
	@test -n "$(VPS)" || { echo "set VPS, e.g. make pull-backups VPS=root@203.0.113.5"; exit 1; }
	mkdir -p backups/vps
	rsync -a --partial $(VPS):/var/lib/uangku/backups/ backups/vps/
	cd $(API_DIR) && cargo run -q -- --verify-backup $$(ls -1 $(abspath backups/vps)/uangku-*.sqlite | tail -1)

backup: ## Snapshot the local database and receipt photos into ./backups
	cd $(API_DIR) && UANGKU_SCAN_CAPTURE_DIR=$(SCAN_DIR) cargo run -q -- --backup $(abspath backups) 7

# Point UANGKU_SCAN_CAPTURE_DIR and UANGKU_DATABASE_URL at the VPS paths when running
# the binary there; locally this exports the development database's scans.
SCAN_DIR   ?= $(abspath $(API_DIR)/data/scans)
EXPORT_DIR ?= $(abspath training-data/$(shell date -u +%Y%m%dT%H%M%SZ))

export-scans: ## Export captured receipt scans to ./training-data/<stamp> for training
	cd $(API_DIR) && UANGKU_SCAN_CAPTURE_DIR=$(SCAN_DIR) cargo run -q -- --export-scans $(EXPORT_DIR)

reset-db: ## Delete the local development database (nothing deployed)
	rm -rf $(API_DIR)/data
	@echo "local database removed; the next start re-runs migrations"

fmt: ## Format Rust, then the project's TypeScript/Svelte files if prettier exists
	cd $(API_DIR) && cargo fmt
	@if [ -x $(WEB_DIR)/node_modules/.bin/prettier ]; then cd $(WEB_DIR) && npm run format --if-present; fi

clean: ## Remove build output (keeps node_modules and the venv)
	cd $(API_DIR) && cargo clean
	rm -rf $(WEB_DIR)/build $(WEB_DIR)/.svelte-kit
