# Tamra 2.0 — Architecture & UI/UX Design Specification

Date: 2026-12-26
Status: Approved for Phase 1 implementation on branch `v2-rust-tauri`
Supersedes (for v2): `docs/superpowers/specs/2026-12-07-rust-redesign-ui-design.md` (part 2 plan)

## 1. Product Vision & Target Persona

**Tamra 2.0** is an offline-first desktop research workbench for professionals who cannot compromise on **confidentiality** or **source-verifiable accuracy** — lawyers, clinicians, financial analysts, auditors, and academic researchers — while remaining effortless enough for non-technical users to install and use within 60 seconds.

### Core Product Goals
1. **Zero-Jargon Everyday Usability:** No exposed concepts like GGUF, ONNX, `bge-m3`, `sqlite-vec`, OCR engines, or manual OS folder creation before asking a first question.
2. **Trustworthy Source Verification:** Fix the hard-negative blind spot measured in `docs/spikes/2026-10-m3-results.md` (0/4 contradictory statements rejected by cosine + trigram similarity alone) via a two-stage verification pipeline combining instant passage location with number-mismatch guards and LLM-backed claim verification.
3. **Speed, Efficiency & Cross-Platform Reach:** Replace Python/PyInstaller/Qt WebEngine (`Tamra-Setup.exe` 63.7 MB, Ubuntu `.deb` 197 MB / 605 MB installed) with a **Rust Core + Tauri 2** native shell targeting **Windows x64 + macOS Apple Silicon (P0)** and **Ubuntu/Linux (P1)**.
4. **Side-by-Side Safe Migration:** Built on branch `v2-rust-tauri` alongside the existing Python `src/tamra/` implementation until Rust passes full `eval/` and integration parity.

### Non-Goals for v2.0
- Cloud-hosted multi-tenant SaaS or Tamra-operated user accounts.
- Mobile (iOS/Android) clients.
- Destructive modification of user-owned linked folders (linked folders remain strictly read-only).
- Bundling multi-GB LLM weights inside the installer binary.
- GPL/AGPL dependencies (strictly Apache-2.0-compatible: Apache-2.0, MIT, BSD, MPL-2.0).

---

## 2. Visual System: Precision Studio (3-Pane Research Workbench)

Approved visual direction: **Concept B — Precision Studio** (cool neutral mist chrome, crisp white analytical canvas, deep indigo-slate accent, soft ice-blue citations, warm amber source highlights).

### 2.1 Themes & Design Tokens

All text/background pairs must achieve **WCAG AA >= 4.5:1** contrast.

| Token | Precision Studio Light (default) | Precision Studio Dark | Warm Paper (reading mode) |
|---|---|---|---|
| `--bg` | `#FFFFFF` | `#111318` | `#FAF7F2` |
| `--sidebar` | `#F4F5F7` | `#181B22` | `#F2ECE4` |
| `--stage` | `#F8F9FB` | `#0D0F14` | `#EFE8DE` |
| `--surface` | `#FFFFFF` | `#1F242D` | `#FFFFFF` |
| `--border` | `#E4E7EC` | `#2B313C` | `#E3DAD0` |
| `--border-strong` | `#CFD5DF` | `#3D4554` | `#CFC3B5` |
| `--text` | `#111827` | `#F1F5F9` | `#221C18` |
| `--muted` | `#4B5563` | `#9CA3AF` | `#5F564D` |
| `--primary` | `#1E3A5F` | `#3B6EA5` | `#1E3A5F` |
| `--primary-hover` | `#162C49` | `#4E82BC` | `#162C49` |
| `--primary-soft` | `#EBF2FA` | `#1E2C3F` | `#E6EEF7` |
| `--primary-ink` | `#1E3A5F` | `#93C5FD` | `#1E3A5F` |
| `--cite-bg` | `#EBF2FA` | `#1E2C3F` | `#E6EEF7` |
| `--highlight` | `#FEF3C7` | `#57410F` | `#FDE6B8` |
| `--highlight-edge` | `#D97706` | `#F59E0B` | `#B45309` |
| `--status-verified` | `#047857` | `#34D399` | `#047857` |
| `--status-partial` | `#B45309` | `#FBBF24` | `#B45309` |
| `--status-conflict` | `#B91C1C` | `#F87171` | `#B91C1C` |

### 2.2 Typography, Scrollbars, Resilience & Responsive Layout
- **Fonts:** IBM Plex Sans + IBM Plex Sans Thai (body/UI), IBM Plex Mono (file references, citation keys, keyboard hints, numeric tables).
- **Scrollbars:** Replace v1's global `* { scrollbar-width: none; }` with thin, visible subtle scrollbars (`6px` thumb on hover/scroll) for mouse-only desktop users.
- **Responsive Breakpoints (min window `900 x 600`):**
  - `>= 1240px`: Full 3-pane workbench (`Library 240–320px` | `Canvas >= 460px` | `Inspector 360–560px`).
  - `960–1239px`: Collapsible left library drawer (`⌘B` / `Ctrl+B`), side-by-side canvas + inspector.
  - `< 960px`: Single primary pane with slide-over drawer for library and tabbed/overlay inspector (prevents v1's 112px crushed `SourcePanel`).
- **Error Resilience:** Top-level React `ErrorBoundary` + pane-level boundaries with localized recovery action and diagnostics export.
- **Rich Markdown Rendering:** Render headings, bold/italic, ordered/unordered lists, GFM tables, code blocks, and KaTeX math while maintaining an exact plain-text offset map so selection attribution, highlights, and `[n]` citation chips stay anchored.

### 2.3 Localization & Structured Error Codes
- Language setting: `auto` (detect OS locale: Thai if `th*`, else English), `en`, or `th`.
- **Standardized Thai spelling:** Use `แชต` uniformly (fixing the v1 `แชท`/`แชต` split across `ui/src/strings/th.ts`).
- **Zero raw backend error leaks:** Every backend error returns a structured `{ code, params, detail? }` (`TamraError`). Frontend renders localized copy for 100% of error codes, location labels (`หน้า 3`, `ย่อหน้า 5`, `ชีต Sheet1 แถว 12`), and indexing states.
- **Zero developer jargon in primary UI:** Technical parameters (context window, GGUF path, base URL, MCP config) live solely under optional `Advanced` / `Integrations` panels.

---

## 3. 3-Pane Research Workbench UX

### 3.1 Left Pane — Workspace & Document Library
- **Workspace Switcher:** Switch between **Managed Workspaces** (files dropped directly into app vault) and **Linked Folders** (read-only watched directories).
- **Document Library:** Lists every file with kind badge (`PDF`, `DOCX`, `XLSX`, `PPTX`, `IMG`, `TXT/MD`), page/slide/row count, indexing/OCR status dot, and **per-file checkboxes** controlling the active chat's search scope (`chat_files`).
- **Global Drop Target:** Dragging one or more files anywhere into the window:
  - In a Managed Workspace (or fresh launch with no workspace yet): immediately creates/adds files into the app vault (`data_dir/vault/<collection_id>/`).
  - In a Linked Folder: never writes into the user's folder; offers either creating a Managed Workspace copy or revealing the linked folder path (`LINKED_FOLDER_READ_ONLY`).
- **Research Threads & Saved Highlights:** Searchable via FTS5-backed `messages_fts` (`⌘K` / `Ctrl+K`). Highlights persist after chat deletion.
- **Bottom Trust Pill:** Permanent privacy state indicator (`Private Offline · Ready` or `Cloud AI · Excerpts only`).

### 3.2 Center Pane — Analysis & Verification Canvas
Clean segmented mode bar at top:
1. **Synthesis (Ask Documents):** Streaming cited Q&A with `[n]` chips, hover previews, `Verified against N sources` summary pill, and **Stale Answer Banner** when any source file's `content_hash` changes after answer creation.
2. **Compare / Conflicts:** Side-by-side matrix highlighting agreements and factual contradictions across selected documents (e.g., master lease vs. addendum).
3. **Check My Draft:** Paste or drop a drafted memo/clause/summary; splits into atomic claims and tags each sentence inline as:
   - **Supported** (green) — verified by source wording & numbers.
   - **Partial** (amber) — missing qualifier or minor discrepancy.
   - **Contradicted** (red) — conflicts with source text or numbers.
   - **Not in Sources** (slate) — no supporting passage found.

Floating Composer features: attach file (`📎`), `Think deeper` toggle (only shown when active model supports reasoning), scope summary (`3/4 files`), and privacy lock cue. Streaming no longer locks switching between chats or inspecting files.

### 3.3 Right Pane — Docked Live Source Inspector
- No modal hop required: clicking or activating `[n]` scrolls the right pane straight to the exact page/sheet/slide/paragraph with an amber highlight and rust/amber left edge bar.
- Supports rendered PDF pages (text layer and OCR character boxes), DOCX paragraphs/tables, XLSX sheet/row tables, PPTX slide text, and image scans.
- Displays **Match Confidence** badge (`Located · Strong` / `Located · Partial`), any **Number Mismatch Warning**, **Open in Default App**, page-jump input, in-document find, and **Export with Citations (PDF / Word / Markdown)**.

### 3.4 Zero-Jargon Smart Auto-Setup (First Run)
1. **Immediate Value (<1s):** Drop a file or click **"Try with sample Thai-English pack"**. Instant keyword search works immediately while embedding (`bge-m3`) and OCR (`PP-OCRv5`, 29 MB) download silently in the background with auto-retry, speed, ETA, and cancel controls.
2. **Two-Card AI Choice:**
   - **Private Offline (100% on device):** Automatically detects RAM/GPU (Apple Silicon Metal, discrete Vulkan/CUDA, or CPU with iGPU prompt-speed guard), detects existing local models in Ollama / LM Studio to avoid re-downloading, and downloads the single recommended model.
   - **Cloud AI (Fastest on any laptop):** One-click presets for **Anthropic Claude**, **OpenAI**, **Google Gemini**, **OpenRouter**, **Ollama**, and **LM Studio** — with guided API key entry stored strictly in the OS keychain and clear excerpt-only privacy disclosure.

---

## 4. Rust Core + Tauri 2 System Architecture

### 4.1 Workspace Crate Layout
```text
Cargo.toml                     # Workspace root (edition 2021, resolver = 2)
crates/
  tamra-store/                 # SQLite v1..v8 migrations, sqlite-vec, FTS5 trigram, WAL R/W split
  tamra-ingest/                # Document parsers (PDF/DOCX/XLSX/CSV/PPTX/IMG/TXT/MD), Thai echo guard,
                               #   single-pass chunker, rayon parallel folder scanner
  tamra-search/                # TH/ZH/EN trigram FTS query builder, hybrid RRF fusion,
                               #   Stage-1 attribution + Thai/Arabic number guard, Stage-2 JSON verifier
  tamra-llm/                   # Async LlmProvider trait, Anthropic/OpenAI/Gemini SSE streams,
                               #   cloud presets, signed remote catalog + mirrors, Smart MemoryManager
  tamra-core/                  # TamraCore orchestrator, v2 settings migration, typed TamraError codes,
                               #   broadcast CoreEvent bus, Managed Vault rules, Axum HTTP + MCP API
  tamra-export/   (Phase 3)    # Typst Thai PDF (HarfBuzz + ICU line-break), DOCX, Markdown export
src-tauri/                     # Tauri 2 shell: single-instance focus, dialogs, opener, updater,
                               #   event bridge ("tamra://event"), IPC commands
ui/                            # React 19 + TypeScript + Vite (upgraded in Phase 2 to Precision Studio)
```

### 4.2 Push Events Instead of Polling
Replaces v1's 1–2s `GET /api/projects` and `GET /api/models` polling loops with a single `tokio::sync::broadcast<CoreEvent>` bus forwarded by Tauri to `tamra://event`:
- `WorkspaceUpdated`
- `IndexingProgress { collection_id, file, done, total, ocr_page }`
- `FileIndexed { collection_id, file_id, status, error_code }`
- `DownloadProgress { model_id, bytes_done, bytes_total, speed_bps, eta_secs }`
- `ModelStateChanged { slot, state, detail }`
- `StaleSourcesDetected { message_id, file_ids }`

### 4.3 Smart Memory Manager & iGPU Trap Guard
- **Idle Eviction:** Tracks loaded slots (`Embedder`, `Reranker`, `Ocr`, `LocalLlm`), estimated resident bytes, and `last_used` timestamps. Automatically recommends/triggers eviction after configurable idle timeout (`memory_evict_secs`, default 300 s for OCR/Reranker) or when total resident memory crosses the host budget.
- **iGPU Prompt-Speed Guard:** Prevents the v1 Radeon 780M trap (14 tok/s prompt processing vs. 354 tok/s CPU measured in `docs/spikes/2026-10-m0-results.md`). Integrated GPUs on Windows/Linux default to CPU offload unless explicitly enabled or benchmarked fast; **Apple Silicon unified-memory GPUs (Metal)** always offload.

### 4.4 Concurrent SQLite WAL Pooling & Schema v8
- **Write path:** Single serialized `Mutex<Connection>` inside `Store`.
- **Read path:** Dedicated read-only pooled/on-demand connections (`PRAGMA journal_mode=WAL; PRAGMA query_only=ON; PRAGMA busy_timeout=5000;`) so search, chat loading, and file listing never stall behind indexing transactions.
- **Schema v7 -> v8 Migration (backward-compatible with Python v0.1.x DBs):**
  - `collections.workspace_mode` (`'managed' | 'linked'`, default `'linked'` for migrated v7 rows)
  - `files.file_kind` (`'pdf' | 'docx' | 'xlsx' | 'pptx' | 'image' | 'text' | 'unknown'`)
  - `files.page_count` (`INTEGER NULL`)
  - `messages.thinking` (`TEXT NULL` — persists reasoning across restarts)
  - `messages.usage_json` (`TEXT NULL` — persists prompt/completion tokens & tok/s)
  - `chat_files (chat_id, file_id)` — per-file checkbox scope filtering
  - `messages_fts` (FTS5 `trigram` virtual table + triggers + initial backfill) — replaces slow `LIKE '%q%'` full scans.

---

## 5. Two-Stage Factual Verification Engine

To resolve `docs/spikes/2026-10-m3-results.md`'s 0/4 hard-negative failure mode without forcing an extra NLI model download:

### Stage 1 — Fast Locator + Number Guard (`< 100 ms`, deterministic)
1. Splits claim and saved source snapshots into overlapping windows (`60` tokens, `30`-token stride).
2. Scores via `cosine + 0.2 * trigram_overlap - number_penalty`.
3. Normalizes numbers across **Thai digits (`๐-๙`)**, ASCII digits, thousands separators (`18,500` == `18500`), times (`07:00` == `7`), and decimals (`1.50` == `1.5`).
4. Runs `detect_number_mismatches(claim, source)`: any claim number absent from the matched passage surfaces immediately as a `NumberWarning` (e.g., claim `"15 วัน"` vs. source `"30 วัน"`).
5. Labels output strictly as `LocatedStrong` or `LocatedPartial` — **never** asserts factual truth from similarity alone.

### Stage 2 — LLM-Backed Claim Verification (`Check My Draft` & `Compare`)
1. Sends each claim (or paired document excerpts) with numbered verbatim source passages to the user's currently configured local or cloud LLM.
2. Enforces strict JSON output matching `DraftClaimVerdict` (`supported | partial | contradicted | not_in_sources`, `cited_sources`, `explanation`, `quote`) or `ContradictionReport` (`topic`, `source_a`, `source_b`, `summary`, `severity`).
3. Resilient parser accepts raw JSON or markdown-fenced JSON blocks emitted by smaller local models.

---

## 6. Cross-OS Proof Export (Phase 3)
- Replaces Windows-only `fpdf2` + `icu.dll` (`docs/superpowers/specs/2026-10-27-export-answer-design.md`) with **Typst** (Apache-2.0) embedded in `tamra-export`:
  - Native HarfBuzz shaping + ICU Thai line breaking + clean copyable PDF text layer across Windows, macOS, and Linux.
  - Native OOXML `.docx` writer + `.md` exporter with inline citation footnotes and cropped highlighted source images.

---

## 7. Distribution, Security & Licensing

### 7.1 Thin Installer & Resilient Assets
- **Target installer size:** ~15–25 MB (Tauri 2 uses OS WebView2 / WKWebView / WebKitGTK; removes Qt WebEngine 195 MB and 52 unused llama.cpp CLI binaries).
- **Per-GPU Runtime Fetch:** Downloads only the matching `llama-server` binary (Metal arm64 / Vulkan / CUDA / CPU) on demand.
- **Mirrored Assets & Signed Remote Catalog:** Replaces single-source `www.modelscope.cn` OCR URLs with multi-mirror `mirrors: Vec<String>` entries in a signed remote `catalog.json` (plus bundled fallback), resumable downloads with exponential backoff auto-retry, and mandatory SHA-256 verification.
- **Auto-Updater:** Tauri Updater plugin pointed at signed GitHub Releases manifest; gracefully inactive until signing keys are configured.
- **Signing Slots (Ready for Later Activation):** Release CI prepared with optional secrets for **Azure Trusted Signing** (Windows) and **Apple Developer ID + Notarization** (macOS); initial public previews ship unsigned with a clear visual bypass guide on the download Landing Page.
- **Public Download Site:** Static landing page (GitHub Pages / Cloudflare Pages) with OS auto-detect CTA (`Download for macOS (Apple Silicon)` / `Download for Windows`), 30-second Thai/English demo clip, privacy guarantee, plus `winget` and Homebrew Cask manifests.

### 7.2 Security Invariants
- Local Axum bridge (used for dev and `tamra mcp`) binds strictly to `127.0.0.1` with separate constant-time-checked tokens (`X-Tamra-Token` for UI vs. read-only `mcp_token` for `/api/mcp/*`), CSP, `X-Content-Type-Options: nosniff`, and `Referrer-Policy: no-referrer`.
- API keys live exclusively in the OS credential store (`keyring`: Windows Credential Manager, macOS Keychain, Linux Secret Service).
- Single-instance plugin focuses and unminimizes the existing window rather than showing an error dialog.
- File upload/drop handlers enforce the `200 MiB` cap while streaming to disk (never buffering unbounded bodies in RAM).

### 7.3 Apache-2.0-Compatible Crate License Matrix
| Crate | License | Role |
|---|---|---|
| `tauri`, `tauri-plugin-*` | Apache-2.0 / MIT | Native desktop shell, single-instance, dialog, opener, updater |
| `rusqlite` (`bundled`) | MIT | SQLite 3.x + FTS5 trigram |
| `sqlite-vec` | Apache-2.0 / MIT | Partitioned cosine vector KNN |
| `zip`, `quick-xml`, `calamine` | MIT | Pure-Rust DOCX, PPTX, XLSX/XLS parsers |
| `pdfium-render` (Phase 1b/2) | Apache-2.0 / BSD-3 | PDF parsing, text extraction, page rendering, highlight rects |
| `ort` (Phase 1b/2) | Apache-2.0 / MIT | ONNX Runtime (CoreML / DirectML / CUDA / CPU) |
| `tokenizers` (Phase 1b/2) | Apache-2.0 | `bge-m3` exact tokenizer & offset spans |
| `rayon`, `tokio`, `futures-util` | Apache-2.0 / MIT | Parallel ingest & async LLM streaming |
| `reqwest` (`rustls-tls`) | Apache-2.0 / MIT | Streaming API calls & resumable downloads |
| `axum`, `tower-http` | MIT | Local token-gated HTTP/MCP bridge |
| `typst` (Phase 3) | Apache-2.0 | Cross-OS Thai-shaped PDF export |
