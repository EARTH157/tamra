# Tamra 2.0 — 4-Phase Engineering Roadmap & Cutover Plan

Date: 2026-12-26
Companion Spec: `docs/superpowers/specs/2026-12-26-tamra-v2-architecture-and-ui-design.md`
Branch: `v2-rust-tauri` (side-by-side with Python `src/tamra/` until parity cutover)

## Overview

Tamra 2.0 ships in 4 incremental, verifiable phases so existing Python tests and eval benchmarks continue to guard quality throughout the Rust + Tauri 2 rewrite.

---

## Phase 1: Rust Core + Tauri 2 Foundation (Current Phase)

### Phase 1a — Pure-Rust Core Workspace & Tauri Shell (Completed)
- [x] Create `v2-rust-tauri` branch and document approved architecture/UI specs.
- [x] Root `Cargo.toml` workspace with Apache-2.0/MIT crates (`rustls-tls`, zero GPL/AGPL).
- [x] `crates/tamra-store`: exact v1–v7 DDL + v8 migration (`workspace_mode`, `file_kind`, `page_count`, `messages.thinking`, `messages.usage_json`, `chat_files`, `messages_fts`), `sqlite-vec` auto-extension, WAL reader/writer split, stale-source detection.
- [x] `crates/tamra-ingest`: `FileKind` + extended formats (`.pdf`, `.docx`, `.xlsx`, `.xls`, `.csv`, `.pptx`, `.png`, `.jpg`, `.jpeg`, `.tiff`, `.tif`, `.txt`, `.md`), pure-Rust `thai_echoes()` guard, DOCX/XLSX/CSV/PPTX/Text parsers, single-pass chunker, `rayon` parallel folder scanner, `PdfBackend`/`OcrBackend` traits.
- [x] `crates/tamra-search`: TH/ZH/EN trigram FTS query builder, hybrid RRF fusion (`RRF_K = 60`), Stage-1 attribution + Thai/Arabic number normalization & `detect_number_mismatches`, Stage-2 strict JSON claim verification & contradiction prompts/parsers.
- [x] `crates/tamra-llm`: async `LlmProvider`, valid presets (Anthropic, OpenAI, Google Gemini, OpenRouter, Ollama, LM Studio), fixed conditional thinking SSE parsers, mirrored remote `catalog.json`, Apple Silicon Metal + iGPU prompt-speed guard, `MemoryManager` idle eviction.
- [x] `crates/tamra-core`: structured `TamraError` codes, v1 -> v2 settings migration, `CoreEvent` broadcast bus, Managed Workspace Vault vs. Read-Only Linked Folder enforcement, token-gated Axum HTTP + MCP bridge.
- [x] `src-tauri`: Tauri 2 shell (`single-instance` focus, `dialog`, `opener`, updater stub, `tamra://event` bridge, IPC commands).

### Phase 1b — Native Inference & PDF/OCR Binding (Core Complete; Real Weights Validation Next)
- [x] Wire `pdfium-render` into `PdfBackend` (dynamic runtime binding, per-document handles eliminating global `PDFIUM_LOCK`, `_not_drawn` invisible-text detection, PNG renderer).
- [x] Wire dynamic `ort` (`load-dynamic`, bounded threads, `OnnxEmbedder`, `OnnxReranker`, `OnnxOcrEngine` session loader) + deterministic `HashEmbedder` in `crates/tamra-ai` (full PP-OCRv5 contour/CTC geometry decoding follows with real model testing).
- [x] Wire HuggingFace `tokenizers` exact UTF-8 byte offset spans (`BgeTokenizer`) into `tamra-ingest`.
- [x] Implement `LlamaServerSupervisor` (ephemeral loopback port, per-launch API key, `kill_on_drop`, cached GGUF header metadata, `parse_llama_devices`, iGPU offload guard).
- [x] Implement resumable multi-mirror downloader (`Range` resume, exponential backoff retry, mirror failover, cancellation, SHA-256 verification).
- [x] Implement `notify` debounced `FolderWatcher` feeding the parallel `rayon` `IndexerService`.
- [x] Implement `keyring` OS credential store (`OsKeyringStore` + `MemorySecretStore`), full `AnswerService` + Stage-1/2 verification, `tamra-server` CLI (`serve`, `mcp`, `selfcheck`), and full Tauri 2 IPC commands.

### Phase 1 Exit Gates
- `cargo test --workspace` green across all crates.
- `cargo clippy --workspace --all-targets` clean.
- Opening a real Python v0.1.x SQLite database migrates cleanly to v8 with zero data loss.
- Retrieval parity on `eval/questions.jsonl`: hit@4 >= 0.92 (no reranker) / hit@1 >= 0.95 (with reranker).
- Attribution parity on `eval/attribution.jsonl`: main >= 94.6%, **number-mismatch hard negatives caught >= 4/4**.

---

## Phase 2: Precision Studio 3-Pane UI & Zero-Jargon Auto-Setup
- [x] Re-token `ui-v2/src/styles.css` to **Precision Studio Light (default)**, **Precision Studio Dark**, and **Warm Paper** reading mode (programmatic WCAG AA >= 4.5:1 contrast tests in `ui-v2/src/precision_studio.test.tsx`).
- [x] Restore thin subtle visible `6px` scrollbars (zero `scrollbar-width: none`); add responsive breakpoints for `< 960px`, `960–1239px`, and `>= 1240px`.
- [x] Add React `ErrorBoundary` and dual Tauri IPC + `tamra://event` / Axum SSE push transport (`ui-v2/src/transport.ts`, zero polling).
- [x] Build 3-Pane Research Workbench in `ui-v2/`:
  - Left: Workspace Switcher (Managed vs. Linked) + **Document Library** with file-kind badges, status dots, and per-file checkboxes (`chat_files`) + Threads + Highlights + Trust Pill.
  - Center: `Synthesis | Compare | Check Draft | Source Map` mode switcher, safe Rich Markdown renderer (GFM tables, headings, lists, KaTeX, clickable `[n]` pills), Stale Answer Banner, collapsible reasoning trace.
  - Right: Docked Live Source Inspector (amber highlight + left edge bar, zoom, match badge, number mismatch warning, in-doc find, file preview, `Export with Citations`).
- [x] Build **Zero-Jargon Smart Auto-Setup** onboarding (`ui-v2/src/components/Onboarding.tsx`): global drag-drop, 1-click Thai/English sample legal pack (`POST /api/workspaces/sample`), and 2 AI cards (Private Offline vs. Cloud AI presets).
- [x] Full localization audit (`auto | en | th`): unify `แชต` (zero `แชท`), translate all 17 `ErrorCode` values and source location labels (`หน้า`/`ย่อหน้า`/`ชีต`/`แถว`/`สไลด์`/`บรรทัด`).
- [ ] On-device background model download progress UI wired to real ONNX/GGUF weights & PDFium PNG + OCR box overlay viewer.

---

## Phase 3: Pro Verification Suite & Cross-OS Export
- [x] End-to-end **Check My Draft** UI + Stage-2 LLM verifier route (`/api/verify/draft`) with number-mismatch alerts.
- [x] End-to-end **Compare / Contradiction Detection** UI + route (`/api/verify/compare`) across checked files.
- [x] **Stale Answer Re-verify** banner comparing `file_hash_at_answer` vs. current file hash (`/api/messages/{id}/stale`).
- [x] Build `crates/tamra-export`: native `.docx` (verified round-trip via `tamra-ingest`), Markdown `.md`, Typst `.typ` generator (`typst` CLI HarfBuzz shaping when installed), and built-in pure-Rust PDF 1.4 fallback, wired to `POST /api/export`, Tauri `export_document`, and `ExportModal`.
- [x] In-app privacy-safe diagnostics panel (`GET /api/diagnostics`, zero document contents, zero API keys).
- [ ] Cropped highlighted source image embedding & model disk repair/delete manager.

---

## Phase 4: Public Launch, Distribution & Cutover
- [x] Configure GitHub Actions matrix `.github/workflows/release-v2.yml` for **Windows x64 (NSIS)**, **macOS Apple Silicon (`.dmg`/`.app`)**, and **Ubuntu 24.04 (`.deb`/`.AppImage`)** with SHA-256 checksums.
- [x] Add optional signing/notarization env slots (`AZURE_SIGNING_*`, `APPLE_*`, `TAURI_SIGNING_PRIVATE_KEY`).
- [x] Ship static bilingual TH/EN **Landing Page** (`site/index.html`, `site/styles.css`, `site/app.js`) with OS auto-detect, Precision Studio preview, unsigned-preview SmartScreen/Gatekeeper guide, and `winget` / Homebrew command tabs.
- [x] Ship `packaging/v2/homebrew/tamra.rb`, `packaging/v2/winget/Tamra.Tamra.yaml`, and `packaging/v2/catalog.json` (migrated off `modelscope.cn`).
- [ ] Activate code-signing certificates, live CDN hosting for `catalog.json`, and signed Tauri Auto-Updater feed endpoint.
- [ ] Final hardware parity audit (`eval/questions.jsonl` + `eval/attribution.jsonl`) -> retire legacy Python `src/tamra/` into tag `v0.1-python-final` and promote `v2-rust-tauri` to `main` as `v2.0.0`.

---

## Module-by-Module Parity Matrix (Python v1 -> Rust v2)

| Python Module (`src/tamra/`) | Rust Target | Status |
|---|---|---|
| `store/schema.py`, `db.py`, `repo.py`, `models.py` | `crates/tamra-store` | Phase 1a complete |
| `ingest/parsers.py` (DOCX/TXT/MD + Thai echo) | `crates/tamra-ingest` | Phase 1a (+ XLSX/CSV/PPTX added) |
| `ingest/parsers.py` (PDFium) | `crates/tamra-ingest` (`PdfBackend`) | Phase 1b (runtime dylib pending) |
| `ingest/chunker.py` | `crates/tamra-ingest` | Phase 1a (single-pass) |
| `ingest/indexer.py`, `watcher.py` | `crates/tamra-ingest` (`scanner`) + `tamra-core` | Phase 1b (`rayon` parallel + `notify`) |
| `retriever.py` | `crates/tamra-search` | Phase 1a |
| `attribution.py` | `crates/tamra-search` | Phase 1a (+ number mismatch & Stage 2) |
| `llm/base.py`, `anthropic_api.py`, `openai_compat.py` | `crates/tamra-llm` | Phase 1a (+ Gemini & presets) |
| `llm/runtime.py`, `llama_server.py` | `crates/tamra-llm` | Phase 1b |
| `models/catalog.py`, `hardware.py`, `manager.py` | `crates/tamra-llm` | Phase 1a/1b + `packaging/v2/catalog.json` |
| `settings.py`, `core.py`, `server.py` | `crates/tamra-core` | Phase 1–3 complete (+ static UI serve) |
| `app.py`, `desktop.py` | `src-tauri` | Phase 1–3 complete (`frontendDist: ../ui-v2/dist`) |
| `embedder.py`, `reranker.py`, `ocr/` | `crates/tamra-ai` | Phase 1b (`HashEmbedder` + `ort` loader) |
| `viewer.py` | `crates/tamra-core` + `ui-v2` | Text preview complete; PDFium PNG overlay next |
| `export/` | `crates/tamra-export` | Phase 3 complete (DOCX/MD/Typst/PDF 1.4 fallback) |
| `mcp_server.py`, `discovery.py`, `secrets.py` | `crates/tamra-core` + `src-tauri` | Phase 1b complete (stdio + HTTP + keyring) |
| `ui/` (legacy v1) | `ui-v2/` | Phase 2–3 complete (legacy `ui/` untouched) |

## Cutover Rule
Python `src/tamra/`, `tests/`, and `pyproject.toml` remain untouched on `v2-rust-tauri` until every Phase 1–3 exit gate passes on real Windows x64 and macOS Apple Silicon hardware, and all `eval/questions.jsonl` + `eval/attribution.jsonl` benchmarks meet or exceed v0.1.2 baselines.
