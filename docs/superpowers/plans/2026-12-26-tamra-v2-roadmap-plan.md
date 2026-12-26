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
- [ ] Re-token `ui/src/styles.css` to **Precision Studio Light (default)**, **Precision Studio Dark**, and **Warm Paper** reading mode (contrast tests in `theme.test.ts`).
- [ ] Restore thin subtle visible scrollbars; add responsive breakpoints for `900px`, `960–1239px`, and `>= 1240px`.
- [ ] Add React `ErrorBoundary` (top-level + per-pane) and switch frontend API layer to Tauri IPC + `tamra://event` push listener (remove all 1–2s polling).
- [ ] Build 3-Pane Research Workbench:
  - Left: Workspace Switcher (Managed vs. Linked) + **Document Library** with file-kind badges, status dots, and per-file checkboxes (`chat_files`) + Trust Pill.
  - Center: `Synthesis | Compare | Check Draft` mode switcher, Rich Markdown renderer (GFM tables, headings, lists, KaTeX) with exact offset mapping, Stale Answer Banner, non-blocking streaming.
  - Right: Docked Live Source Inspector (PDF page render + OCR boxes + DOCX/XLSX/PPTX/Image previews, match confidence, number mismatch warning, page jump, in-doc find, Open in Default App).
- [ ] Build **Zero-Jargon Smart Auto-Setup**: global drag-drop or sample Thai-English pack, silent background embedding+OCR download with cancel/speed/ETA, 2-card AI choice (Private Offline auto-pick + Ollama/LM Studio reuse vs. Cloud AI presets).
- [ ] Full localization audit (`auto | en | th`): unify `แชต`, translate all `TamraError` codes and source location labels (`หน้า`/`ย่อหน้า`/`ชีต`).

---

## Phase 3: Pro Verification Suite & Cross-OS Export
- [ ] End-to-end **Check My Draft** UI + Stage-2 LLM verifier (green/amber/red/slate inline highlights synced to Source Inspector).
- [ ] End-to-end **Compare / Contradiction Detection** across multiple checked files.
- [ ] **Stale Answer Re-verify** workflow comparing `file_hash_at_answer` vs. current file hash.
- [ ] Build `crates/tamra-export` using **Typst** (cross-OS Thai HarfBuzz shaping + ICU line-breaking + clean `/ActualText` copyability), native `.docx`, and `.md` export with cropped highlighted source images.
- [ ] In-app diagnostics panel (view/export logs, selfcheck status, model delete/repair disk manager).

---

## Phase 4: Public Launch, Distribution & Cutover
- [ ] Configure GitHub Actions matrix for **Windows x64 (NSIS + WebView2 bootstrapper)**, **macOS Apple Silicon (`.dmg`)**, and **Ubuntu/Linux (`.deb` + AppImage)**.
- [ ] Add optional signing/notarization slots (`AZURE_SIGNING_*` for Windows SmartScreen, `APPLE_CERTIFICATE_*` / `APPLE_ID_*` for macOS Gatekeeper).
- [ ] Enable signed **Tauri Auto-Updater** manifest generated on `v*` releases.
- [ ] Ship public **Landing Page** (OS auto-detect download button, 30s Thai/English demo, privacy explainer, unsigned-preview guide until certs are activated) + `winget` & Homebrew Cask formulas.
- [ ] Stand up mirrored model CDN + signed remote `catalog.json` endpoint.
- [ ] Final parity audit -> retire legacy Python `src/tamra/` into tag `v0.1-python-final` and promote `v2-rust-tauri` to `main` as `v2.0.0`.

---

## Module-by-Module Parity Matrix (Python v1 -> Rust v2)

| Python Module (`src/tamra/`) | Rust Target | Status |
|---|---|---|
| `store/schema.py`, `db.py`, `repo.py`, `models.py` | `crates/tamra-store` | Phase 1a (this milestone) |
| `ingest/parsers.py` (DOCX/TXT/MD + Thai echo) | `crates/tamra-ingest` | Phase 1a (+ XLSX/CSV/PPTX added) |
| `ingest/parsers.py` (PDFium) | `crates/tamra-ingest` (`PdfBackend`) | Phase 1b |
| `ingest/chunker.py` | `crates/tamra-ingest` | Phase 1a (single-pass) |
| `ingest/indexer.py`, `watcher.py` | `crates/tamra-ingest` (`scanner`) + `tamra-core` | Phase 1a/1b (`rayon` parallel) |
| `retriever.py` | `crates/tamra-search` | Phase 1a |
| `attribution.py` | `crates/tamra-search` | Phase 1a (+ number mismatch & Stage 2) |
| `llm/base.py`, `anthropic_api.py`, `openai_compat.py` | `crates/tamra-llm` | Phase 1a (+ Gemini & presets) |
| `llm/runtime.py`, `llama_server.py` | `crates/tamra-llm` | Phase 1b |
| `models/catalog.py`, `hardware.py`, `manager.py` | `crates/tamra-llm` | Phase 1a (catalog/hw/memory) + 1b (download) |
| `settings.py`, `core.py`, `server.py` | `crates/tamra-core` | Phase 1a (core + Axum bridge) |
| `app.py`, `desktop.py` | `src-tauri` | Phase 1a (shell + single-instance + events) |
| `embedder.py`, `reranker.py`, `ocr/` | `crates/tamra-ai` (future) | Phase 1b (`ort` CoreML/DirectML/CUDA) |
| `viewer.py` | `crates/tamra-viewer` (future) | Phase 1b |
| `export/` | `crates/tamra-export` (future) | Phase 3 (Typst cross-OS) |
| `mcp_server.py`, `discovery.py`, `secrets.py` | `crates/tamra-core` + `src-tauri` | Phase 1a (routes) + 1b (stdio + keyring) |

## Cutover Rule
Python `src/tamra/`, `tests/`, and `pyproject.toml` remain untouched on `v2-rust-tauri` until every Phase 1–3 exit gate passes on real Windows x64 and macOS Apple Silicon hardware, and all `eval/questions.jsonl` + `eval/attribution.jsonl` benchmarks meet or exceed v0.1.2 baselines.
