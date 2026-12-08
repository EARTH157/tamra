# Tamra — Design Spec

**Date:** 2026-10-02
**Status:** Approved in brainstorming, pending written-spec review
**License:** Apache-2.0 (open source, `github.com/EARTH157/tamra`)

Tamra (ตำรา, "textbook / authoritative reference") is a desktop app for Windows and Ubuntu for asking
questions about your own documents. Every answer cites its sources, and any part of an
answer can be checked against the exact passage it came from.

## 1. Goals and non-goals

**Goals**
- Q&A over user documents in Thai, English, and Chinese, including mixed-language
  documents and cross-language queries.
- Works fully offline after models are present. Also offers a cloud API mode.
- Runs on any Windows machine, from low-spec laptops to GPU desktops, by letting the user
  pick an LLM size suited to the hardware.
- Every answer is verifiable: inline `[n]` citations, and selecting any text in an answer
  shows the source passage that supports it. A Chat-mode reply, which searches nothing,
  says that it is not from the documents instead (§6).

**Non-goals for v1**
- Platforms other than Windows 10/11 x64 and Ubuntu 24.04+ x86_64
  (`docs/superpowers/specs/2026-10-26-ubuntu-support-design.md`).
- File types beyond PDF, DOCX, TXT, MD (no XLSX, PPTX, HTML, images-as-files).
- LLM-based query rewriting, auto-update, code signing, multi-user or server deployment,
  remote model catalog. (A reranking model was a non-goal too; it was added later as an
  optional download: see §6.)

## 2. Key decisions

| Decision | Choice | Reason |
|---|---|---|
| Stack | Python core + React/TypeScript UI in a pywebview window (WebView2 on Windows, Qt WebEngine on Linux) | Best local-AI ecosystem; web UI makes the popup and PDF highlighting easy; one installer |
| UI ↔ core | FastAPI on `127.0.0.1`, random port, per-launch token; SSE for streaming | Lets the UI be developed in a normal browser with hot reload |
| Local LLM | llama.cpp's official prebuilt `llama-server.exe` (Vulkan build), run as a managed child process on `127.0.0.1` and called through its OpenAI-compatible API; CPU fallback via `--device none` | One build covers NVIDIA, AMD, and Intel GPUs. Prebuilt binaries ship every release (the Python binding needs a local Vulkan SDK compile). Reuses the OpenAI-compatible client. A llama.cpp crash cannot take down the app. |
| API LLM | Anthropic, plus any OpenAI-compatible endpoint (Ollama, LM Studio, others) | User choice; the OpenAI-compatible option is nearly free once the interface exists |
| Embedding | `bge-m3` via ONNX Runtime, **always local**, single fixed model | Strong multilingual (TH/EN/ZH) and cross-lingual retrieval; offline search; index never depends on LLM mode |
| Storage | One SQLite database: metadata, chats, chunks, FTS5 (trigram) keyword index, and `sqlite-vec` for dense vectors | One file, one transaction across file/chunk updates; trigram FTS needs no Thai/Chinese word segmenter |
| PDF text | `pypdfium2` | Permissive license (PyMuPDF is AGPL, incompatible with Apache-2.0 distribution); gives per-character boxes for highlighting |
| Data location | `%LOCALAPPDATA%\Tamra\` (`tamra.db`, `models\`, `logs\`); `~/.local/share/tamra` on Linux | Standard per-user app data |

**Dependency rule:** every bundled dependency must be under a license compatible with
Apache-2.0 distribution. No AGPL/GPL libraries. LLM weights are downloaded by the user and
not bundled; their license is shown in the model picker.

**Scale assumption:** `sqlite-vec` does brute-force KNN. That is adequate for personal and
team corpora (up to roughly 100k chunks). Beyond that, revisit with an ANN index.

## 3. Architecture

```
pywebview window (WebView2)
  └─ React UI ──HTTP/SSE (127.0.0.1, token)──▶ FastAPI app (Python, same process)
                                                 ├─ ingest      watch folders, parse, chunk
                                                 ├─ embedder    bge-m3 ONNX
                                                 ├─ retriever   hybrid search
                                                 ├─ llm         OpenAICompatible (llama-server child | Ollama | LM Studio) | Anthropic
                                                 ├─ answer      prompt, stream, record sources
                                                 ├─ attribution selection → source passage
                                                 ├─ viewer      render PDF pages, find highlight boxes, show text
                                                 ├─ ocr         PP-OCRv5 on onnxruntime: scanned page → text + character boxes
                                                 ├─ models      hardware detect, download, import, verify
                                                 └─ store       SQLite (+ FTS5, sqlite-vec)
```

Each module has one job and a narrow interface. `llm` exposes one streaming
`generate(messages, max_tokens, *, think=False) -> Iterator[Chunk]` interface
(`tamra.llm.base`; a chunk is answer text or thinking), plus `close()`, `label`, and `kind`
(synchronous; FastAPI runs it in its threadpool for SSE). Nothing outside `llm` knows which provider is active.
`store` is the only module that touches SQL. The only child process is `llama-server`,
which is started on demand in local mode and stopped when the app exits.

## 4. Data model (SQLite)

- `collections(id, name, folder_path, embedding_model_id, created_at, notes)`. `notes` is the
  project's notes (§6), at most 1,000 characters; `''` means none.
- `files(id, collection_id, rel_path, size, mtime, content_hash, status, error, indexed_at, needs_ocr)`
  — `status ∈ {pending, indexing, indexed, failed, skipped}`; `needs_ocr` marks a file whose last
  parse left pages for OCR because the OCR models were not installed
- `chunks(id, file_id, ord, text, location_json)` — `location_json` holds page range and
  character offsets (PDF), heading path and paragraph index (DOCX), or line range (TXT/MD); an
  OCR page's location also has `"ocr": true`.
- `chunks_fts` — FTS5 table over `chunks.text`, `tokenize='trigram'`
- `chunk_vectors` — `sqlite-vec` virtual table, 1024-dim float32, keyed by chunk id
- `ocr_pages(file_id, page, text, boxes)` — one row per PDF page read by OCR (M5): the page text
  (lines joined with `\n`) and its character boxes, a BLOB of little-endian float32, four per code
  point of `text` (x0, y0, x1, y1 as fractions of the page, top-left origin; a newline has zeros).
  Primary key (`file_id`, `page`); deleted with the file.
- `chats(id, title, collection_id, created_at, updated_at, activity)` — `collection_id` is the
  chat's **home** project, which sets where the sidebar lists it. It is null for a **general
  chat** (§6): one started in Chat mode, or made before any project existed. A new project
  never takes over a general chat; moving it to a project gives it a home. `chat_collections(chat_id, collection_id)` is its **search
  scope**: the projects a question searches. Deleting a collection deletes its home chats and
  removes it from the scope of the others. Collection names are unique, ignoring case.
- `messages(id, chat_id, role, content, provider, model, created_at)`
- `message_sources(message_id, n, chunk_id, file_id, text_snapshot, location_json, file_hash_at_answer)`
- `highlights(id, text, chat_id, message_id, span_start, span_end, chat_title, created_at)` —
  parts of answers the user saved (highlights spec). `chat_id` and `message_id` become null when
  the chat is deleted; a trigger keeps the title the chat had then. Never used in a prompt.
- `settings(key, value)` — API keys are **not** stored here (see §9)

Deleting a file's chunks and inserting the new ones, with its `ocr_pages` rows, happens in one
transaction, so a crash never leaves a file half-indexed.

No character boxes are stored for text-layer pages: the viewer (§8) computes them on demand from
the current file. OCR is too slow to repeat when a page is viewed, so the boxes of OCR pages are
stored in `ocr_pages`.

## 5. Ingestion and indexing

- A collection (shown as a **project**) is a name plus a folder. Files stay where they are;
  Tamra never modifies them. Tamra refuses a folder that is a whole drive or share, that
  overlaps its own data or models folder, or that is the same as, inside, or around another
  project's folder. Upload or drag-and-drop copies the file into the collection folder, and the watcher
  picks it up. The folder is the source of truth, and the index can always be rebuilt
  ("Rebuild index").
- **While running:** `watchdog` observes the folder of every project. Events are debounced
  (about 2 s after the last write). Office temp files (`~$*`) and hidden or system files
  are ignored.
- **On startup:** reconcile each folder against `files`, one project after another. Compare
  size and mtime, hash the content only when they differ, and handle added, changed, and
  removed files. Any file left in `indexing` (crash) is re-queued. Symlinks and directory
  junctions are skipped. Folders or files that cannot be read are reported ("Could not read:
  …"), the indexed files under them are kept, and the rest of the project is reconciled
  normally; an unreadable folder never passes for empty (which would delete its files).
- **Pipeline per file:** parse → chunk → embed → write. It runs on a single background
  worker for all projects: reconcile runs project by project, then the pending files are
  indexed oldest first across projects. Status is reported per project, and the UI shows
  per-file status and progress.
  OCR pages are read one at a time on the same worker ("Reading page x of y" in the project
  status); shutting down or deleting the project stops between pages. An OCR failure on one page
  is noted on the file, and the rest of the file is still indexed.
- **Parsers:**
  - PDF: `pypdfium2`. Text per page; no character boxes are stored for text-layer pages (see
    §4). A page is read by OCR (§10) instead of its text layer when it has no text layer, when its
    Thai text layer is garbled (Chromium/Skia browser prints repeat cluster fragments such as
    `บอร์ดร์` or `สรุป\nรุ`), or when it has text that is not drawn (its render is almost blank).
    Without the OCR models such pages keep their text layer, if any; a page with none is noted
    ("needs OCR"). Either way the file is marked `needs_ocr`, and installing the models re-queues
    it, even though its content did not change.
  - DOCX: `python-docx`. Paragraphs with their heading path.
  - TXT/MD: encoding detected with `charset-normalizer` (Thai TIS-620/CP874 files are
    common), then line-tracked text.
- **Chunking:** sized by `bge-m3` tokenizer tokens, about 450 tokens per chunk with about
  15% overlap. Split points prefer paragraph boundaries, then sentence punctuation, then
  whitespace, then a hard cut. Every chunk records its location (§4).
- **Embedding model guard:** each collection stores the `embedding_model_id` it was built
  with. On mismatch, the collection is marked stale and the UI asks the user to rebuild. It
  never silently searches a mismatched index (see §6 for how a stale project is left out of
  a search).

## 6. Retrieval and answering

- **Modes:** the composer's mode chip picks how Tamra responds to a question:
  - **Answer** (default): retrieve, then write an answer that cites its sources.
  - **Search only:** retrieve and show the passages, with no model call.
  - **Chat:** ask the model without searching the documents. The prompt has no sources and
    tells the model it cannot see the user's documents and must not write `[n]` markers.
    The conversation history and answer language follow the rules below. No project needs
    to be indexed. The reply is saved with no sources and is never auto-cited. The UI says
    it is a general answer that is not from the documents, hides "Check source" and the
    "Search in" chip, and tells a saved Chat reply from the not-found reply because it has
    model text and no sources.
  - A new chat whose first question is asked in Chat mode is a **general chat**
    (`POST /api/chats {general: true}`): it has no home project and the sidebar lists it under
    "Chats", apart from the projects. The mode can still change in it. A general chat with
    no scope that asks in Answer or Search only mode first saves the projects the chip shows
    (the first project) as its scope, since it has no home to fall back on.
- Each chat has a search scope of one or more projects (collections), chosen with the
  "Search in" chip in the composer. It defaults to the chat's home project and can change
  mid-chat. If a scope ends up empty (a project in it was deleted), it falls back to the
  home project; a chat with neither searches nothing. A project whose index was built with
  another embedding model (stale) is left out of the search and named in a notice; if every
  project in scope is stale, the question gets an error asking for a rebuild instead.
  When there is more than one project, the menu starts with "All projects": it ticks every
  project there is now (a project added later is not ticked by itself), and unticking it
  leaves only the home project. The chip says "All projects" while every project is ticked.
  When an answer's sources come from more than one project, each source shows its project's
  name.
- **Project notes** (`docs/superpowers/specs/2026-10-24-project-notes-design.md`):
  - A project can have notes, up to 1,000 characters, written in its settings dialog. They
    tell the model about the user's situation and how they want answers.
  - A chat uses its home project's notes, in Answer and Chat mode. A general chat has none,
    and a chat that searches other projects too still uses only its home project's notes.
  - The notes help the model understand the question and shape the answer. In Answer mode
    they are also the last numbered source, "Your project notes", so a fact taken from them
    cites the notes and never a document. Every fact still carries an `[n]` that shows where
    it came from.
  - Notes never change retrieval or the not-found gate, and never the answer's language.
- **Highlights** (`docs/superpowers/specs/2026-10-25-highlights-design.md`): select part of an
  answer and press Save; the sidebar lists every highlight, newest first, and opens its chat at
  that sentence. Highlights outlive their chats and never reach the model.
- **Query text:** the latest user question plus the previous user question, so follow-ups
  like "what about item 2?" stay on topic without an extra LLM call.
- **Conversation (token budget):** earlier exchanges go to the model newest first, as many
  as fit a token budget, then in order (oldest first). Their citation markers are removed.
  Unanswered questions and not-found replies are left out. At most the last 50 are read.
  - **Room:** the model's context window less the reply's budget. The budget is
    `max_tokens` (1024), plus the 2048-token thinking headroom where the provider asks for
    it: a local model with "Think longer" on, and every Anthropic request. The window is
    the local model's context window (§9, 8k to 64k) and 32,000 tokens for API mode. 32,000
    tokens is a size every supported endpoint has, including small OpenAI-compatible
    servers.
  - **Budget:** the room less the system prompt (with its sources), the question and a
    256-token margin. In Answer mode history also gets at most a quarter of the room: the
    sources come first, and a short prompt keeps small models on them. Their prompt also
    changes with every question, so llama-server cannot reuse its cache. In Chat mode, which
    has no sources, history gets the whole budget.
  - **Fitting:** exchanges are kept whole and contiguous; the first one that does not fit
    ends the history. The newest exchange is cut to fit instead of being dropped, because a
    follow-up question needs it.
  - **Counting:** tokens are estimated, not measured. Three letters or spaces of a
    Latin-script text count one token. Any other character counts one: a Thai or CJK
    character, CJK punctuation, a digit (Qwen splits numbers into digits) or a symbol. The
    estimate errs high so that a prompt never overflows. Checked against Qwen3-8B's
    tokenizer, the estimate is at or above the real count: Thai 102 vs 61, English 38 vs 28,
    Chinese 30 vs 24, code 42 vs 31, an invoice line 46 vs 45. The cost is some unused room,
    most of it for Thai.
- **Hybrid search:** dense KNN (`sqlite-vec`) and keyword (FTS5 trigram, BM25), each top
  ~30, fused with Reciprocal Rank Fusion.
- **Reranking (optional):** when the bge-reranker-v2-m3 cross-encoder is installed, the top 10
  fused candidates (at least the context budget) are scored against the query and reordered
  before the budget is taken. Without it, or if it fails, the fused order is kept. It only
  reorders: the "not found" gate below stays on the dense similarity. On the eval set it
  raises hit@4 from 0.92 to 1.00 (Thai 0.75 to 1.00) and costs about 0.45 s per full chunk
  on a CPU (`docs/spikes/2026-10-reranker-results.md`).
- **Context budget:** take the top chunks that fit the active model's context, about 4 for
  small local models and 8–10 for large local or API models. If over budget, drop the
  lowest-ranked chunks first.
- **No relevant results:** if the best fused result is below threshold, reply "not found in
  the documents" without calling the LLM. The threshold is tuned on the eval set (§12).
  The last reply of a chat, when it is not found, offers "Ask the model anyway (no
  sources)". This asks the same question again in Chat mode as a new exchange. It never
  happens without that click, and a draft in the question box is kept.
- **Prompt:** numbered sources `[1]..[k]` with file name and location. Instructions: answer
  only from the sources, put `[n]` after each supported claim, answer in the language of
  the question, and say so plainly when the sources are insufficient. When the chat's home
  project has notes, Answer mode lists them as source `[k+1]` "Your project notes", with a
  rule that a fact from them cites that number. Chat mode adds them after its rules, as a
  `<notes>` block that is not a source. With no notes the prompt is unchanged.
- **Streaming:** tokens go to the UI over SSE, and generation can be cancelled. `[n]`
  markers render as clickable chips that open the source popup (§7).
- **Context and token counts:**
  - Before the model is called (Answer and Chat modes), a `context` event gives:
    - the context window and the room kept for the reply;
    - the estimated prompt, part by part: instructions, the project's notes, passages (and
      how many), earlier messages and the question;
    - how many of the chat's answered exchanges the prompt kept.
  - The local model is asked for llama-server's per-token timings (`timings_per_token`).
    Its provider yields them as `usage` chunks: the whole prompt (including the part reused
    from llama-server's cache), the tokens generated so far (thinking and answer) and the
    speed. The answer service sends them as `usage` events at most every 0.25 s, and always
    sends the final counts. API providers send none.
  - Above the question box, each chat shows a bar and "Context ≈2.1k / 8.2k tokens". It
    shows the estimate, then the local model's real count of prompt and generated tokens.
    The bar turns amber at 90%. The line also says how many earlier exchanges the model
    remembers, or how many older ones were left out. "Details" opens a stacked bar and a
    list of what fills the window:
    - instructions, project notes (when the project has some), passages, earlier messages and
      the question;
    - what the model has written so far;
    - the room kept for the reply, and what is free.

    Once the local model has counted its prompt, the estimated parts are scaled to that
    count. While the local
    model writes, a line under the answer counts its tokens and speed. The saved answer's
    meta line keeps them. These counts stay in memory only, for this session.
- **Persistence:** after the answer completes, save the message and one `message_sources`
  row per `[n]`, including the text snapshot and the file hash at answer time. Old chats
  keep showing what the model actually saw, even if the document changes later.

**Errors surfaced to the user:**

| Situation | Behavior |
|---|---|
| API mode: offline, invalid key, quota exceeded | Clear message, with an offer to switch to local |
| Local mode: model file missing | Route to model download/import |
| Model load failure (e.g. Vulkan unavailable) | Fall back to CPU, show a notice |

## 7. Source attribution panel

- **Trigger:** selecting text inside an assistant message shows a small "Check source"
  button near the selection. Clicking it opens the source panel. It does not open
  automatically, because selecting text to copy is common. Clicking an `[n]` chip opens the
  same panel for the sentence that ends at that chip, restricted to source `n`.
- **Matching (`POST /api/attribution {message_id, selection, n?}`):** `n` limits the
  candidates to one source. An optional `start` (the selection's offset in the message) tells
  apart a sentence the answer repeats.
  1. Candidates are only that message's `message_sources`. No corpus-wide search, so the
     match reflects what the model was given.
  2. If the selection, or the sentence containing it, has `[n]` markers, those sources
     rank first.
  3. Split candidate snapshots into windows of about 60 tokens with 50% overlap. Window
     embeddings are computed once per message and cached.
  4. Score = cosine similarity (selection vs window), boosted by character-trigram overlap
     so numbers, names, and terms that must match exactly are weighted.
  5. Return the top 1–3 windows above threshold, or "no clear source found".
- **The panel shows:** the right-side source panel compares the answer with the document:
  the selected answer text next to the best window of the source snapshot, highlighted, with
  the file name, the page or heading, and a match label ("strong match" / "partial match",
  never a raw score). It has previous/next controls for multiple matches and an "Open file"
  button, which opens the document viewer (§8). If `file_hash_at_answer` differs from the
  current file, the panel shows the snapshot with a "document changed since this answer"
  warning.
- **Layout:** a source opens as a card with a tail pointing at the chip, card, or span that
  opened it. Up to two cards are open at once. Opening a third replaces the one used least
  recently, and opening one already shown goes to that card. Docked cards sit in a column at the
  chat's right, one or two (split top and bottom), and the column's width can be dragged. A card
  is dragged out by its header (or popped out with its button) to float anywhere over the chat,
  resizable from its edges and corners. It docks again when pushed against the chat's right
  edge, into the top or bottom half, and the chat makes room before it is let go. Inside a card,
  Compare and the page scroll together.

## 8. Document viewer

A modal over the chat, opened by "Open file" in the source panel (§7).

| Type | Display |
|---|---|
| PDF | The core renders the real page to PNG with `pypdfium2`. The highlight rectangles come from the same pdfium text page that indexing used, mapped from the matched window's character offsets, and are drawn over the image. For a page read by OCR, the text and the character boxes come from `ocr_pages`; the characters of the match are merged into one rectangle per line. The location reads "p. 4 · OCR", so the user knows the text was machine-read. |
| DOCX / TXT / MD | Extracted text with line or paragraph numbers, scrolled to the location with the passage highlighted (not the original formatting). |

Every type also has "Open with default app" (`os.startfile`) in the viewer.

## 9. Models and settings

- **Catalog:** `catalog.json` shipped with the app. Each entry has `id`, `role`
  (embedding|reranker|llm|ocr), `tier` (small|medium|large), `file_size`, `url` (Hugging Face or
  ModelScope), `sha256`, `license`, `languages`, `context_length`. It updates with app releases.
  The OCR entry's files come from ModelScope (RapidAI's ONNX conversion of PaddleOCR's
  Apache-2.0 models), pinned like the others.
- **Hardware detection:** RAM, and GPU devices/VRAM via `llama-server --list-devices`.
  Tamra recommends a tier; the user can override.
  - Small: about 1–4B parameters, for low-spec or CPU-only machines.
  - Medium: about 7–9B.
  - Large: about 14B and up, for GPUs with enough VRAM.
- **Initial LLM candidates:** the Qwen family (strong Chinese, reasonable Thai) and
  Typhoon (Thai-tuned). Exact picks per tier are chosen in M2 against the eval set.
- **Download:** resumable (HTTP Range), with progress, verified against `sha256` before
  use, stored in `models\`.
- **Import:** pick a model file, which is hashed and matched against the catalog. An LLM file
  on a fixed or network drive is used where it is (linked, not copied) and selected. One on
  a removable drive is copied into `models\`, and so is every embedding, reranker and OCR file. The
  embedding model must match the catalog exactly. Uncatalogued GGUF files are allowed for
  the LLM role, with a warning.
- **Other tools' models:** GGUF chat models that Ollama, LM Studio or the Hugging Face
  cache already hold are found and run in place. Tamra never writes to those stores. See
  `2026-10-23-external-models-design.md`.
- **Local context window:** llama-server starts with `-c` set to the local model's context
  window. Its KV cache is always q8_0 (`-ctk q8_0 -ctv q8_0`), which llama.cpp runs with
  flash attention. At 32k tokens on Qwen2.5-0.5B (RTX 5060 Laptop), that cut the cache from
  384 to 204 MiB.
  - **Model shape:** read from the GGUF metadata (`tamra.models.gguf`):
    - the trained context length;
    - the KV bytes per token: Σ over full-attention layers of KV heads × (key + value length)
      × 34/32;
    - a fixed cache for sliding-window layers (`sliding_window_pattern`): their window in
      each of llama-server's 4 slots, plus one 512-token batch.

    Layers that reuse another's cache (`shared_kv_layers`, or zero KV heads) cost nothing.
    A model whose file has no pattern counts every layer in full, which errs high. The
    formula was checked against llama.cpp's own buffers:
    - Gemma 4 E4B: 8,704 bytes per token (204 MiB more from 8k to 32k), and a 53 MiB
      window cache;
    - Qwen2.5-0.5B: 6,528 bytes per token.
  - **Memory budget:**
    - With a discrete GPU: the largest one's VRAM less 1 GiB of margin (llama-server's own
      `--fit-target`), 512 MiB of compute buffers and the model file.
    - Without one (an integrated GPU shares RAM): half the RAM less the buffers and the model.
  - **Setting `local_context`:**
    - `auto` (default) takes the largest of 32k and 16k whose cache fits the budget, else
      8k. It is never above 32k, because long prompts get slow to read, and never below
      8k, the size every machine ran before.
    - A chosen size (8k, 16k, 32k or 64k) is used as it is.
    - Either is capped at the model's trained length.
  - **Settings page:** it shows "Auto (16k on this computer)". It warns when a chosen size
    is more than "auto" (it may run slower or fall back to the CPU) or more than the model
    reads.
  - **Restart:** the size is worked out again on every answer. When it changes (another
    model, the setting, or the hardware), llama-server restarts with it. The token budget
    (§6) uses the same size.
- **Settings:**
  - Mode: `local` or `api`.
  - API provider: Anthropic or OpenAI-compatible (base URL), plus model name. The default
    Anthropic model is `claude-sonnet-5-5`.
  - API keys are stored in Windows Credential Manager via `keyring`, never in SQLite or
    files.
  - The UI always shows which mode is active. In API mode it states that retrieved
    passages are sent to the provider.

## 10. OCR (M5)

- **Engine** (spike `docs/spikes/2026-10-m5-ocr-spike.md`): PaddleOCR PP-OCRv5 mobile as ONNX,
  run on onnxruntime with Tamra's own numpy pre- and post-processing (`tamra.ocr`). The detection
  post-processing and the rotated line crop are ported from RapidOCR (Apache-2.0); there is no
  OpenCV, PIL or Tesseract. Windows OCR is out: Thai and Chinese need admin rights to install.
- **Models:** catalog entry `pp-ocrv5-mobile` (role `ocr`, 29.4 MB): the detector
  `ch_PP-OCRv5_det_mobile`, the Thai + Latin recogniser `th_PP-OCRv5_rec_mobile` (every line) and
  the Chinese + Latin recogniser `ch_PP-OCRv5_rec_mobile` (only lines the Thai one scores below
  0.9). Downloaded from Settings > AI model ("Text recognition (OCR)") into `models\ppocr-v5\`.
- **Per page:** render at 300 dpi, scale to at most 2000 px, detect, crop each line, recognise,
  drop lines scoring below 0.5. Detection scores each region over its own pixels (DB "slow"
  mode, threshold 0.5), merges a box at least 0.4 inside a larger one, measured in the larger
  box's own frame, into it (Thai marks found apart from their line) and reads boxes in order of
  their mean y. Every character gets a box
  from the CTC time steps. The page text is the lines in reading order joined with `\n`.
- **Viewer:** the OCR boxes are fractions of the rendered page, the form `pdf_rects` uses, so the
  highlight works unchanged (§8).
- **Quality gate** (`tests/test_ocr_quality.py`, needs the models): Thai at 300 dpi CER ≤ 0.06;
  Thai 200 dpi image-only scan CER ≤ 0.02 with every line found; Chinese photocopy (noise and a
  1° tilt) CER ≤ 0.03; pages turned 3°: Thai CER ≤ 0.10, Chinese ≤ 0.01; English word hit ≥ 0.9.
- **Not in M5:** image files and images in DOCX, vertical or Traditional Chinese, rotated pages
  beyond a small tilt, a GPU path, an OCR language setting, re-OCR on demand.

## 11. Packaging and release

- PyInstaller (one-folder) bundles the Python core and the built UI. Inno Setup 6
  (`packaging/tamra.iss`, built by `scripts/build.ps1 -Installer`) produces
  `Tamra-Setup-<version>.exe`. The version is `tamra.__version__`, which a test keeps equal to
  `pyproject.toml`'s.
- **Per-user install (M6):** no administrator rights, into `%LOCALAPPDATA%\Programs\Tamra`,
  x64 only, Windows 10 1809 or later. A Start menu shortcut, an optional desktop icon, and
  "Launch Tamra" at the end. A fixed `AppId` makes a newer installer replace the same install;
  the Restart Manager closes a running Tamra (and its `llama-server.exe`) first.
- **Uninstall keeps the data:** it removes only the install folder. Documents, indexes, chats,
  settings and models stay in `%LOCALAPPDATA%\Tamra\`; the README says how to remove them by
  hand. There is no "delete my data" option in v1.
- **WebView2:** the installer looks for the Evergreen WebView2 Runtime (per machine and per
  user). If it is missing, it offers to open Microsoft's download page and installs anyway; a
  silent install only logs it. Nothing is downloaded or bundled.
- **Release workflow** (`.github/workflows/release.yml`): on a pull request that touches
  packaging, on a manual run, and on a `v*` tag, GitHub Actions builds the installer, installs
  it silently, runs the installed exe's `selfcheck`, uninstalls it silently and checks the
  program is gone, then writes the installer's sha256. PR and manual runs keep both as an
  artifact. A tag run first checks that the tag is `v<tamra.__version__>`, then creates the
  GitHub release with the installer and its sha256.
- v1 has no code signing (SmartScreen warns on first run) and no auto-update.
- **Linux:** a `.deb` for Ubuntu 24.04+, built and checked by the same workflows; see
  `docs/superpowers/specs/2026-10-26-ubuntu-support-design.md` §4–5.

## 12. Testing

- **pytest (core):**
  - Chunker with Thai, Chinese, English, and mixed fixtures.
  - Each parser, including a TIS-620 TXT and a PDF with known character boxes, and the page
    checks that send a broken text layer to OCR.
  - Reconcile and watcher logic.
  - Hybrid retrieval on a small fixture corpus.
  - Attribution matching.
  - `answer` with a fake `llm` provider.
  - OCR geometry against known shapes, and the OCR quality gate on the committed Thai and
    Chinese pages (`-m assets`).
- **Retrieval eval:** `eval/questions.jsonl` holds TH/EN/ZH questions, each with the
  expected file and page. A script reports hit@k. Run it whenever chunking, retrieval, or
  embedding changes. It also tunes the §6 and §7 thresholds.
- **Vitest (UI):** selection → "Check source" button, `[n]` chip rendering, and popup
  states.
- **Manual smoke test** of the packaged installer on a low-spec machine before each
  release.

## 13. Milestones

| # | Scope | Exit criterion |
|---|---|---|
| M0 | Scaffold (uv + Vite), CI (lint + tests), CLAUDE.md commands. **Spike:** llama-server (Vulkan) + bge-m3 ONNX + sqlite-vec packaged with PyInstaller, running on Windows | A packaged exe embeds text, stores and queries a vector, and generates tokens with a small GGUF |
| M1 | Core loop: one collection, 4 file types, hybrid search, local LLM answers with `[n]`, chats persisted | Ask a question about a folder of mixed TH/EN/ZH docs and get a cited answer |
| M2 | API providers, settings UI, model catalog/download/import, hardware tiers, LLM picks per tier | Switch local↔API and see both work; install a model offline via import |
| M3 | Attribution popup + document viewer with highlights | Select text in an answer, see its source highlighted in the PDF |
| M4 | Multiple collections per chat + chat history UI | Create two collections and query either or both |
| M5 | OCR (engine spike, then integration) | A scanned Thai PDF becomes searchable and highlightable |
| M6 | Installer + release workflow | Tagging a version publishes a working installer |

## 14. Risks

- **llama-server Vulkan on varied drivers** may fail to start or crash. This is why it is
  the M0 spike. The CPU retry (`--device none`) covers most cases. Fallback: also ship
  the CPU-only build.
- **Small local models answer Thai and Chinese poorly.** Mitigations: tier
  recommendations, the API mode, and eval-driven model picks.
- **bge-m3 ONNX on CPU** is slow for large first-time indexing. Mitigations: the background
  queue with progress, and batching. Measure in M0.
- **Trigram FTS** cannot match queries shorter than 3 characters. Dense search still covers
  these.

## 15. AI apps (MCP)

`Tamra.exe mcp` is a stdio MCP server that lets Claude Desktop, Claude Code and other MCP apps
search the user's projects while Tamra is open. It is off by default (Settings > General > AI apps)
and offers two read-only tools, `list_projects` and `search`. Design:
`docs/superpowers/specs/2026-10-22-tamra-mcp-design.md`.
