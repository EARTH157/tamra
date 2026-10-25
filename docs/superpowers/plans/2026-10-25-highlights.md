# Highlights Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let the user select part of a saved answer, save it as a highlight, and find every
highlight in a sidebar list that opens the chat at that sentence.

**Architecture:** One new SQLite table `highlights` (schema v7). Its `chat_id`/`message_id` are
`ON DELETE SET NULL`, and a `BEFORE DELETE ON chats` trigger keeps the chat's last title, so a
highlight outlives its chat. Three routes (`GET`/`POST /api/highlights`,
`DELETE /api/highlights/{id}`); the server slices the text out of the message itself. In the UI,
the selection button becomes `SelectionActions` (Check source + Save). `App` owns the highlights
list and passes it to a new `HighlightList` in the sidebar. `ChatView` gets a `reveal` prop that
scrolls to a highlight and marks it for two seconds.

**Tech Stack:** Python 3.12, SQLite, FastAPI, pytest (uv); React + TypeScript, Vitest, lucide-react.

**Spec:** `docs/superpowers/specs/2026-10-25-highlights-design.md`

## Global Constraints

- `store` is the only module that touches SQL.
- Highlights never go into a prompt, never change retrieval, and are not project notes.
- Offsets sent to and from the core are **code points** (Python indices). The UI converts with
  `utf16ToCp` / `cpToUtf16` from `ui/src/offsets.ts`.
- Longest highlight: 2,000 code points, the same limit as a checked selection.
- Fixed error details: "Message not found.", "Only an answer can be highlighted.",
  "The selection is not part of this answer.", "Highlight not found."
- Every UI string goes in both `ui/src/strings/en.ts` and `ui/src/strings/th.ts` (`th` is
  `Record<TranslationKey, string>`, so a missing Thai key is a type error).
- Code, comments, docs and commit messages are in English. End each commit message with
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Commands: `uv run pytest`, `uv run ruff check`, `uv run ruff format`, `npm --prefix ui test`,
  `npm --prefix ui run build`.

---

### Task 1: Store: the highlights table

**Files:**
- Modify: `src/tamra/store/schema.py` (add `_V7`, bump `SCHEMA_VERSION`, extend `steps`)
- Modify: `src/tamra/store/models.py` (add `Highlight`)
- Modify: `src/tamra/store/repo.py` (import `Highlight`; add a Highlights section at the end of `Store`)
- Modify: `src/tamra/store/__init__.py` (export `Highlight`)
- Modify: `tests/test_store_ocr.py:118`, `tests/test_store_repo.py:243`, `tests/test_store_settings.py:20-21` (version 6 → 7)
- Create: `tests/test_store_highlights.py`

**Interfaces:**
- Produces:
  - `Highlight(id: int, text: str, chat_id: int | None, message_id: int | None, start: int, end: int, chat_title: str, created_at: str)` (frozen dataclass, exported from `tamra.store`)
  - `Store.add_highlight(message_id: int, start: int, end: int, text: str) -> Highlight | None` (None if the message is unknown)
  - `Store.list_highlights() -> list[Highlight]` (newest first; `chat_title` is the live title while the chat exists)
  - `Store.delete_highlight(highlight_id: int) -> bool`

- [ ] **Step 1: Write the failing tests**

Create `tests/test_store_highlights.py`:

```python
"""Highlights: parts of answers the user saved, which outlive their chats."""

import sqlite3

import pytest

from tamra.store import Store
from tamra.store.schema import SCHEMA_VERSION

ANSWER = "Staff get 6 days [1]. Notice is 30 days."


@pytest.fixture
def store(tmp_path):
    s = Store.open(tmp_path / "tamra.db")
    yield s
    s.close()


def answer(store, title="Leave", collection_id=None):
    chat = store.create_chat(title, collection_id)
    store.add_user_message(chat.id, "Leave?")
    message_id = store.add_assistant_message(
        chat.id, ANSWER, provider=None, model=None, sources=[]
    )
    return chat, message_id


def test_a_highlight_is_saved_listed_newest_first_and_deleted(store):
    chat, message_id = answer(store)
    first = store.add_highlight(message_id, 0, 20, "Staff get 6 days [1]")
    second = store.add_highlight(message_id, 22, 40, "Notice is 30 days.")
    assert (first.chat_id, first.message_id) == (chat.id, message_id)
    assert (first.start, first.end, first.text, first.chat_title) == (
        0,
        20,
        "Staff get 6 days [1]",
        "Leave",
    )
    assert [h.id for h in store.list_highlights()] == [second.id, first.id]
    assert store.delete_highlight(first.id) is True
    assert store.delete_highlight(first.id) is False
    assert [h.id for h in store.list_highlights()] == [second.id]


def test_a_highlight_of_an_unknown_message_is_not_saved(store):
    assert store.add_highlight(999, 0, 2, "ab") is None
    assert store.list_highlights() == []


def test_the_list_shows_the_chats_current_title(store):
    chat, message_id = answer(store)
    store.add_highlight(message_id, 0, 5, "Staff")
    store.rename_chat(chat.id, "Leave policy")
    assert store.list_highlights()[0].chat_title == "Leave policy"


def test_deleting_the_chat_keeps_the_highlight_with_the_title_it_had(store):
    chat, message_id = answer(store)
    store.add_highlight(message_id, 0, 5, "Staff")
    store.rename_chat(chat.id, "Leave policy")
    assert store.delete_chat(chat.id)
    [kept] = store.list_highlights()
    assert (kept.chat_id, kept.message_id, kept.text, kept.chat_title) == (
        None,
        None,
        "Staff",
        "Leave policy",
    )


def test_deleting_all_chats_keeps_every_highlight(store):
    _, first = answer(store, "A")
    _, second = answer(store, "B")
    store.add_highlight(first, 0, 5, "Staff")
    store.add_highlight(second, 0, 5, "Staff")
    assert store.delete_all_chats() == 2
    assert [(h.chat_id, h.message_id, h.chat_title) for h in store.list_highlights()] == [
        (None, None, "B"),
        (None, None, "A"),
    ]


def test_deleting_the_home_project_keeps_its_chats_highlights(store):
    coll = store.create_collection("Docs", "C:/docs", "m")
    _, message_id = answer(store, collection_id=coll.id)
    store.add_highlight(message_id, 0, 5, "Staff")
    assert store.delete_collection(coll.id) == 1
    [kept] = store.list_highlights()
    assert (kept.chat_id, kept.message_id, kept.chat_title) == (None, None, "Leave")


def test_a_v6_database_upgrades_to_v7_with_no_highlights(tmp_path):
    from tamra.store.db import connect
    from tamra.store.schema import _V1, _V2, _V3, _V4, _V5, _V6

    path = tmp_path / "tamra.db"
    conn = connect(path)
    conn.executescript(
        "BEGIN;\n" + _V1 + _V2 + _V3 + _V4 + _V5 + _V6 + "\nPRAGMA user_version = 6;\nCOMMIT;"
    )
    conn.execute("INSERT INTO chats (title, created_at, updated_at) VALUES ('Old', 't', 't')")
    conn.commit()
    conn.close()
    store = Store.open(path)
    try:
        assert store.list_highlights() == []
        assert store.delete_chat(1)  # the new trigger runs on an upgraded database
    finally:
        store.close()
    conn = sqlite3.connect(path)
    assert conn.execute("PRAGMA user_version").fetchone()[0] == SCHEMA_VERSION == 7
    conn.close()
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `uv run pytest tests/test_store_highlights.py -v`
Expected: FAIL with `AttributeError: 'Store' object has no attribute 'add_highlight'` (the v7
test fails on `list_highlights`).

- [ ] **Step 3: Add the schema step**

In `src/tamra/store/schema.py`, change `SCHEMA_VERSION = 6` to `SCHEMA_VERSION = 7`, add after `_V6`:

```python
# v7: highlights, the parts of answers the user saved (highlights spec). A highlight outlives its
# chat: the ids become null and the trigger keeps the title the chat had when it was deleted.
_V7 = """
CREATE TABLE highlights (
    id INTEGER PRIMARY KEY,
    text TEXT NOT NULL,
    chat_id INTEGER REFERENCES chats(id) ON DELETE SET NULL,
    message_id INTEGER REFERENCES messages(id) ON DELETE SET NULL,
    span_start INTEGER NOT NULL,
    span_end INTEGER NOT NULL,
    chat_title TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX highlights_by_chat ON highlights(chat_id);
CREATE TRIGGER chats_before_delete BEFORE DELETE ON chats BEGIN
    UPDATE highlights SET chat_title = old.title WHERE chat_id = old.id;
END;
"""
```

and in `migrate`: `steps = [_V1, _V2, _V3, _V4, _V5, _V6, _V7]`.

- [ ] **Step 4: Add the record**

In `src/tamra/store/models.py`, after `MessageRecord`:

```python
@dataclass(frozen=True)
class Highlight:
    id: int
    text: str  # the saved part of the message content, [n] markers included
    chat_id: int | None  # None once the chat is deleted
    message_id: int | None
    start: int  # code points in the message content
    end: int
    chat_title: str  # the chat's current title, or the one it had when it was deleted
    created_at: str
```

Add `Highlight` to the `from tamra.store.models import (...)` lists in `repo.py` and
`__init__.py`, and to `__all__` in `__init__.py` (keep the alphabetical order).

- [ ] **Step 5: Add the store methods**

At the end of `Store` in `src/tamra/store/repo.py`:

```python
    # Highlights -----------------------------------------------------------------------------

    def _highlights(self, where: str = "", params: tuple = ()) -> list[Highlight]:
        """Highlights (newest first), each with its chat's current title while the chat exists."""
        rows = self._conn.execute(
            "SELECT h.id, h.text, h.chat_id, h.message_id, h.span_start, h.span_end,"
            " COALESCE(c.title, h.chat_title), h.created_at"
            f" FROM highlights h LEFT JOIN chats c ON c.id = h.chat_id{where}"
            " ORDER BY h.id DESC",
            params,
        ).fetchall()
        return [Highlight(*row) for row in rows]

    def add_highlight(self, message_id: int, start: int, end: int, text: str) -> Highlight | None:
        """Save part of an answer for the user; None if the message is unknown."""
        created = _now()
        with self._lock, self._conn:
            cursor = self._conn.execute(
                "INSERT INTO highlights"
                " (text, chat_id, message_id, span_start, span_end, chat_title, created_at)"
                " SELECT ?, m.chat_id, m.id, ?, ?, c.title, ? FROM messages m"
                " JOIN chats c ON c.id = m.chat_id WHERE m.id = ?",
                (text, start, end, created, message_id),
            )
            if cursor.rowcount == 0:
                return None
            return self._highlights(" WHERE h.id = ?", (cursor.lastrowid,))[0]

    def list_highlights(self) -> list[Highlight]:
        with self._lock:
            return self._highlights()

    def delete_highlight(self, highlight_id: int) -> bool:
        with self._lock, self._conn:
            cursor = self._conn.execute("DELETE FROM highlights WHERE id = ?", (highlight_id,))
        return cursor.rowcount > 0
```

- [ ] **Step 6: Update the version assertions**

- `tests/test_store_ocr.py:118`: `== SCHEMA_VERSION == 6` → `== SCHEMA_VERSION == 7`
- `tests/test_store_repo.py:243`: `== SCHEMA_VERSION == 6` → `== SCHEMA_VERSION == 7`
- `tests/test_store_settings.py:20-21`: `SCHEMA_VERSION == 6` and `fetchone()[0] == 6` → `7`

- [ ] **Step 7: Run the store tests**

Run: `uv run pytest tests/test_store_highlights.py tests/test_store.py tests/test_store_chats.py tests/test_store_ocr.py tests/test_store_projects.py tests/test_store_repo.py tests/test_store_settings.py -v`
Expected: all PASS.

- [ ] **Step 8: Lint and commit**

```bash
uv run ruff check; uv run ruff format
git add src/tamra/store tests/test_store_highlights.py tests/test_store_ocr.py tests/test_store_repo.py tests/test_store_settings.py
git commit -m "feat: store highlights, which outlive their chats

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 2: Server: the highlight routes

**Files:**
- Modify: `src/tamra/server.py` (import `Highlight`; `HighlightBody`; `_highlight_payload`; `_add_highlight_routes`; register it in `create_app`)
- Create: `tests/test_server_highlights.py`

**Interfaces:**
- Consumes: `Store.add_highlight`, `Store.list_highlights`, `Store.delete_highlight`, `Highlight` (Task 1); `Store.get_message(id) -> MessageRecord | None` (exists).
- Produces (HTTP):
  - `GET /api/highlights` → `{"highlights": [Payload]}`
  - `POST /api/highlights` `{"message_id": int, "start": int, "end": int}` → 201 `Payload`
  - `DELETE /api/highlights/{id}` → 204
  - `Payload = {id, text, chat_id, message_id, start, end, chat_title, created_at}`

- [ ] **Step 1: Write the failing tests**

Create `tests/test_server_highlights.py`:

```python
"""The highlight routes: save part of an answer, list the highlights, delete one."""

import pytest
from fakes import FakeEmbedder, FakeLocalLLM, fake_spans
from fastapi.testclient import TestClient

from tamra.answer import AnswerSettings
from tamra.core import Core
from tamra.server import create_app

TOKEN = "secret"
AUTH = {"X-Tamra-Token": TOKEN}
ANSWER = "Staff get 6 days [1]. Notice is 30 days."


@pytest.fixture
def api(tmp_path):
    core = Core(
        tmp_path / "data",
        tmp_path / "models",
        tmp_path / "llama.exe",
        embedder_factory=FakeEmbedder,
        token_spans_factory=lambda: fake_spans,
        llm=FakeLocalLLM(),
        answer_settings=AnswerSettings(min_similarity=0.3),
        debounce=0.2,
    )
    core.start()
    yield core, TestClient(create_app(TOKEN, None, core), base_url="http://127.0.0.1")
    core.shutdown()


def answer(core, content=ANSWER):
    chat = core.store.create_chat("Leave")
    question = core.store.add_user_message(chat.id, "Leave?")
    message_id = core.store.add_assistant_message(
        chat.id, content, provider=None, model=None, sources=[]
    )
    return chat, question, message_id


def save(client, message_id, start, end):
    body = {"message_id": message_id, "start": start, "end": end}
    return client.post("/api/highlights", json=body, headers=AUTH)


def test_a_highlight_takes_its_text_from_the_answer(api):
    core, client = api
    chat, _, message_id = answer(core)
    response = save(client, message_id, 0, 16)
    assert response.status_code == 201
    body = response.json()
    assert body["text"] == "Staff get 6 days"
    assert (body["chat_id"], body["message_id"], body["chat_title"]) == (
        chat.id,
        message_id,
        "Leave",
    )
    assert (body["start"], body["end"]) == (0, 16)
    assert client.get("/api/highlights", headers=AUTH).json() == {"highlights": [body]}


def test_highlights_are_listed_newest_first(api):
    core, client = api
    _, _, message_id = answer(core)
    first = save(client, message_id, 0, 5).json()
    second = save(client, message_id, 22, 40).json()
    listed = client.get("/api/highlights", headers=AUTH).json()["highlights"]
    assert [h["id"] for h in listed] == [second["id"], first["id"]]


def test_an_unknown_message_is_a_404(api):
    _, client = api
    response = save(client, 999, 0, 5)
    assert response.status_code == 404
    assert response.json()["detail"] == "Message not found."


def test_a_question_cannot_be_highlighted(api):
    core, client = api
    _, question, _ = answer(core)
    response = save(client, question, 0, 5)
    assert response.status_code == 400
    assert response.json()["detail"] == "Only an answer can be highlighted."


# empty, reversed, past the end, the space after "days" only
@pytest.mark.parametrize(("start", "end"), [(5, 5), (6, 5), (0, 999), (16, 17)])
def test_a_span_outside_the_answer_is_refused(api, start, end):
    core, client = api
    _, _, message_id = answer(core)
    response = save(client, message_id, start, end)
    assert response.status_code == 400
    assert response.json()["detail"] == "The selection is not part of this answer."
    assert client.get("/api/highlights", headers=AUTH).json() == {"highlights": []}


def test_a_highlight_is_at_most_2000_code_points(api):
    core, client = api
    _, _, message_id = answer(core, "a" * 2100)
    assert save(client, message_id, 0, 2000).status_code == 201
    assert save(client, message_id, 0, 2001).status_code == 400


def test_a_highlight_is_deleted_once(api):
    core, client = api
    _, _, message_id = answer(core)
    saved = save(client, message_id, 0, 5).json()
    assert client.delete(f"/api/highlights/{saved['id']}", headers=AUTH).status_code == 204
    gone = client.delete(f"/api/highlights/{saved['id']}", headers=AUTH)
    assert gone.status_code == 404
    assert gone.json()["detail"] == "Highlight not found."
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `uv run pytest tests/test_server_highlights.py -v`
Expected: FAIL (404 or 401 for every `/api/highlights` request: the routes do not exist).

- [ ] **Step 3: Add the body, payload and routes**

In `src/tamra/server.py`:

1. `from tamra.store import Chat, NameTaken` → `from tamra.store import Chat, Highlight, NameTaken`.
2. After `AttributionBody`:

```python
# The longest highlight, in code points: the same limit as a checked selection.
MAX_HIGHLIGHT = 2000


class HighlightBody(BaseModel):
    message_id: int
    # Where the saved part starts and ends in the message content, in code points.
    start: int = Field(ge=0)
    end: int = Field(ge=0)
```

3. After `_chat_payload`:

```python
def _highlight_payload(highlight: Highlight) -> dict:
    return {
        "id": highlight.id,
        "text": highlight.text,
        "chat_id": highlight.chat_id,  # None once the chat is deleted
        "message_id": highlight.message_id,
        "start": highlight.start,
        "end": highlight.end,
        "chat_title": highlight.chat_title,
        "created_at": highlight.created_at,
    }
```

4. Before `_add_viewer_routes`:

```python
def _add_highlight_routes(app: FastAPI, core: Core) -> None:
    @app.get("/api/highlights")
    def list_highlights() -> dict:
        return {"highlights": [_highlight_payload(h) for h in core.store.list_highlights()]}

    @app.post("/api/highlights", status_code=201)
    def save_highlight(body: HighlightBody) -> dict:
        message = core.store.get_message(body.message_id)
        if message is None:
            raise HTTPException(status_code=404, detail="Message not found.")
        if message.role != "assistant":
            raise HTTPException(status_code=400, detail="Only an answer can be highlighted.")
        # The text comes from the answer itself, so a client cannot save what it does not hold.
        text = message.content[body.start : body.end]
        if (
            not body.start < body.end <= len(message.content)
            or body.end - body.start > MAX_HIGHLIGHT
            or not text.strip()
        ):
            raise HTTPException(
                status_code=400, detail="The selection is not part of this answer."
            )
        saved = core.store.add_highlight(message.id, body.start, body.end, text)
        if saved is None:  # the chat was deleted since the message was read
            raise HTTPException(status_code=404, detail="Message not found.")
        return _highlight_payload(saved)

    @app.delete("/api/highlights/{highlight_id}", status_code=204)
    def delete_highlight(highlight_id: int) -> Response:
        if not core.store.delete_highlight(highlight_id):
            raise HTTPException(status_code=404, detail="Highlight not found.")
        return Response(status_code=204)
```

5. In `create_app`, under `if core is not None:`, add `_add_highlight_routes(app, core)` after
   `_add_routes(app, core)`.

- [ ] **Step 4: Run the tests**

Run: `uv run pytest tests/test_server_highlights.py tests/test_server.py -v`
Expected: all PASS.

- [ ] **Step 5: Lint and commit**

```bash
uv run ruff check; uv run ruff format
git add src/tamra/server.py tests/test_server_highlights.py
git commit -m "feat: highlight routes that take the text from the answer itself

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 3: UI: Save next to Check source

**Files:**
- Move: `ui/src/CheckSourceButton.tsx` → `ui/src/SelectionActions.tsx` (`git mv`)
- Modify: `ui/src/ChatView.tsx` (import; `Answer` gets `onSave`; `ChatView` gets `onSaveHighlight`)
- Modify: `ui/src/styles.css:1132-1153` (`.check-source` → `.selection-actions`)
- Modify: `ui/src/strings/en.ts`, `ui/src/strings/th.ts` (all the strings of this plan)
- Test: `ui/src/ChatView.check.test.tsx` (new `describe` block)

**Interfaces:**
- Produces:
  - `SelectionActions` default export, props `{ rootRef: RefObject<HTMLElement | null>; content: string; onCheck?: (selected: Selected) => void; onSave?: (selected: Selected) => void }`
  - `ChatView` prop `onSaveHighlight?: (messageId: number, start: number, end: number) => void` (code points)
  - String keys: `chat.saveHighlight`, `highlights.title`, `highlights.empty`, `highlights.chatDeleted`, `highlights.options`, `highlights.delete`, `highlights.deleteTitle`, `highlights.deleteText`, `highlights.deleteConfirm`

- [ ] **Step 1: Write the failing tests**

At the end of `ui/src/ChatView.check.test.tsx` (it already has `selectIn`, `answerText`,
`checkButton`, `chat`, `message`, `sources`, `base`):

```tsx
const saveButton = () => buttonByText(view!.container, "Save");

describe("saving a highlight from an answer", () => {
  async function openWith(text: string, found: Source[], onSaveHighlight = vi.fn()) {
    calls = mockFetch({
      "GET /api/chats/5": () =>
        json({ ...chat, messages: [message(1, "user", "Leave?"), message(2, "assistant", text, found)] }),
    });
    view = await mount(<ChatView {...base} chatId={5} onSaveHighlight={onSaveHighlight} />);
    return onSaveHighlight;
  }

  it("offers Save beside Check source and sends code-point offsets", async () => {
    const onSaveHighlight = await openWith("😀 Staff get 6 days [1].", sources);
    const first = answerText().querySelector("span[data-start]")!;
    await selectIn(first, 3, 8); // "Staff": the emoji is two UTF-16 units, then a space
    expect(checkButton()).toBeDefined();
    await click(saveButton());
    expect(onSaveHighlight).toHaveBeenCalledWith(2, 2, 7);
    expect(saveButton()).toBeUndefined();
  });

  it("offers only Save on a Chat-mode reply", async () => {
    await openWith("Paris is the capital of France.", []);
    const first = answerText().querySelector("span[data-start]")!;
    await selectIn(first, 0, 5);
    expect(saveButton()).toBeDefined();
    expect(checkButton()).toBeUndefined();
  });

  it("offers no Save when the app does not ask for highlights", async () => {
    await open(() => json({ matches: [] }));
    const first = answerText().querySelector("span[data-start]")!;
    await selectIn(first, 0, 5);
    expect(checkButton()).toBeDefined();
    expect(saveButton()).toBeUndefined();
  });
});
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `npm --prefix ui test -- ChatView.check`
Expected: the three new tests FAIL (no "Save" button; `onSaveHighlight` is not a prop yet).

- [ ] **Step 3: Rename and extend the selection button**

```bash
git mv ui/src/CheckSourceButton.tsx ui/src/SelectionActions.tsx
```

In `ui/src/SelectionActions.tsx`:
- Import `Bookmark` beside `SearchCheck` from `lucide-react`.
- `Props`: replace `onCheck: (selected: Selected) => void;` with

```tsx
  /** Find where the selection comes from; left out where there is nothing to check. */
  onCheck?: (selected: Selected) => void;
  /** Save the selection as a highlight; left out where saving is not offered. */
  onSave?: (selected: Selected) => void;
```

- Rename the component to `SelectionActions({ rootRef, content, onCheck, onSave }: Props)`,
  rename `button` to `bar` with type `useRef<HTMLDivElement>(null)`, and update its doc comment's
  first sentence to: "A small toolbar near the end of a selection inside one answer's text:
  "Check source" and "Save"."
- Replace the final `return (<button …>…</button>);` with:

```tsx
  /** Run an action on the selection: the toolbar and the selection go away first. */
  const run = (action: (selected: Selected) => void) => () => {
    const { text, start, end } = shown;
    setShown(null);
    window.getSelection()?.removeAllRanges();
    action({ text, start, end });
  };
  return (
    <div
      ref={bar}
      className="selection-actions"
      // Keep the selection and the focus where they are while a button is pressed.
      onMouseDown={(event) => event.preventDefault()}
    >
      {onCheck && (
        <button type="button" onClick={run(onCheck)}>
          <SearchCheck size={15} />
          {t("chat.checkSource")}
        </button>
      )}
      {onSave && (
        <button type="button" onClick={run(onSave)}>
          <Bookmark size={15} />
          {t("chat.saveHighlight")}
        </button>
      )}
    </div>
  );
```

The `onMouseDown` listener in the effect keeps `bar.current?.contains(event.target)`.

- [ ] **Step 4: Use it in ChatView**

In `ui/src/ChatView.tsx`:
- `import CheckSourceButton from "./CheckSourceButton";` → `import SelectionActions from "./SelectionActions";`
- `Props`: add

```tsx
  /** Save part of a saved answer as a highlight; offsets in code points. Left out: no Save. */
  onSaveHighlight?: (messageId: number, start: number, end: number) => void;
```

  and take `onSaveHighlight` in the destructured props of `ChatView`.
- `AnswerProps`: add `/** Save a selection of the saved answer as a highlight. */ onSave?: (selected: Selected) => void;` and take `onSave` in `Answer`'s parameters.
- In `Answer`, replace the `CheckSourceButton` element with:

```tsx
      {messageId !== undefined && (onSave || (onCheck && !general)) && (
        <SelectionActions
          rootRef={textRoot}
          content={text}
          onCheck={onCheck && !general ? (selected) => onCheck(selected, null) : undefined}
          onSave={onSave}
        />
      )}
```

- In the `messages.map` `<Answer …>` element, add:

```tsx
                onSave={
                  onSaveHighlight &&
                  ((selected) =>
                    onSaveHighlight(
                      message.id,
                      utf16ToCp(message.content, selected.start),
                      utf16ToCp(message.content, selected.end),
                    ))
                }
```

- [ ] **Step 5: Restyle**

Run `grep -rn "check-source" ui/src` and expect only `styles.css`. Replace the
`/* "Check source" next to a selection */` rule and its `:hover` rule with:

```css
/* "Check source" and "Save" next to a selection */
.selection-actions {
  position: fixed;
  z-index: 60;
  display: inline-flex;
  overflow: hidden;
  border-radius: 999px;
  background: var(--primary);
  box-shadow: var(--shadow-menu);
}

.selection-actions button {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 32px;
  padding: 0 14px 0 11px;
  border: 0;
  background: none;
  color: var(--on-primary);
  font-size: 13px;
  font-weight: 500;
  white-space: nowrap;
}

.selection-actions button + button {
  border-left: 1px solid color-mix(in srgb, var(--on-primary) 30%, transparent);
}

.selection-actions button:hover {
  background: var(--primary-hover);
}
```

- [ ] **Step 6: Add the strings**

`ui/src/strings/en.ts`, after `"chat.checkSource": "Check source",`:

```ts
  "chat.saveHighlight": "Save",
  "highlights.title": "Highlights",
  "highlights.empty": "Select text in an answer and press Save.",
  "highlights.chatDeleted": "Chat deleted",
  "highlights.options": "Options for this highlight",
  "highlights.delete": "Delete",
  "highlights.deleteTitle": "Delete this highlight?",
  "highlights.deleteText": "The saved text is removed from Highlights. The chat stays as it is.",
  "highlights.deleteConfirm": "Delete highlight",
```

`ui/src/strings/th.ts`, after `"chat.checkSource": "ตรวจสอบแหล่งที่มา",`:

```ts
  "chat.saveHighlight": "บันทึก",
  "highlights.title": "ไฮไลต์",
  "highlights.empty": "เลือกข้อความในคำตอบ แล้วกด บันทึก",
  "highlights.chatDeleted": "แชทถูกลบแล้ว",
  "highlights.options": "ตัวเลือกของไฮไลต์นี้",
  "highlights.delete": "ลบ",
  "highlights.deleteTitle": "ลบไฮไลต์นี้ไหม?",
  "highlights.deleteText": "ข้อความที่บันทึกไว้จะหายจากไฮไลต์ ส่วนแชทยังอยู่เหมือนเดิม",
  "highlights.deleteConfirm": "ลบไฮไลต์",
```

(The `"chat.checkSource"` entry shares a line with the previous key in both files; put each new
key on its own line.)

- [ ] **Step 7: Run the tests and the build**

Run: `npm --prefix ui test -- ChatView` then `npm --prefix ui run build`
Expected: all PASS; the build type-checks.

- [ ] **Step 8: Commit**

```bash
git add ui/src
git commit -m "feat: Save a selection of an answer beside Check source

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 4: UI: the sidebar list

**Files:**
- Modify: `ui/src/types.ts` (add `SavedHighlight`)
- Modify: `ui/src/citations.ts` (add `withoutMarkers`)
- Modify: `ui/src/citations.test.ts`
- Create: `ui/src/HighlightList.tsx`, `ui/src/HighlightList.test.tsx`
- Modify: `ui/src/styles.css` (after the `.project-empty` rule)

**Interfaces:**
- Consumes: string keys from Task 3; `RowMenu` (`{above, below, left, label, onClose(refocus), children}`), `ConfirmDialog` (`{title, text, confirmLabel, danger, onConfirm(): Promise<void>, onCancel}`).
- Produces:
  - `type SavedHighlight = { id: number; text: string; chat_id: number | null; message_id: number | null; start: number; end: number; chat_title: string; created_at: string }` (in `types.ts`)
  - `withoutMarkers(text: string): string` (in `citations.ts`)
  - `HighlightList` default export, props `{ highlights: SavedHighlight[]; onOpen: (highlight: SavedHighlight) => void; onDelete: (highlight: SavedHighlight) => Promise<void> }`

- [ ] **Step 1: Write the failing tests**

Append to `ui/src/citations.test.ts` (add `withoutMarkers` to its import from `./citations`):

```ts
describe("withoutMarkers", () => {
  it("drops the markers and the space before them", () => {
    expect(withoutMarkers("Staff get 6 days [1]. Notice is 30 days [2, 3]")).toBe(
      "Staff get 6 days. Notice is 30 days",
    );
  });
});
```

Create `ui/src/HighlightList.test.tsx`:

```tsx
import { afterEach, describe, expect, it, vi } from "vitest";
import HighlightList from "./HighlightList";
import { buttonByText, click, type Mounted, mount } from "./test-utils";
import type { SavedHighlight } from "./types";

let view: Mounted | undefined;

afterEach(async () => {
  await view?.unmount();
  view = undefined;
});

const kept: SavedHighlight = {
  id: 1,
  text: "Staff get 6 days [1].",
  chat_id: 5,
  message_id: 2,
  start: 0,
  end: 21,
  chat_title: "Leave",
  created_at: "2026-10-25T10:00:00+00:00",
};
const orphan: SavedHighlight = { ...kept, id: 2, chat_id: null, message_id: null, chat_title: "Rent" };

const q = (selector: string) => view!.container.querySelector(selector);

describe("HighlightList", () => {
  it("shows a highlight without markers, with its chat's title", async () => {
    view = await mount(<HighlightList highlights={[kept]} onOpen={vi.fn()} onDelete={vi.fn()} />);
    expect(q(".highlight-text")?.textContent).toBe("Staff get 6 days.");
    expect(q(".highlight-meta")?.textContent).toContain("Leave");
    expect(q(".highlights-head")?.textContent).toContain("1");
  });

  it("opens a highlight whose chat exists", async () => {
    const onOpen = vi.fn();
    view = await mount(<HighlightList highlights={[kept]} onOpen={onOpen} onDelete={vi.fn()} />);
    await click(q("button.highlight-body"));
    expect(onOpen).toHaveBeenCalledWith(kept);
  });

  it("says when the chat is deleted, and opens nothing", async () => {
    view = await mount(<HighlightList highlights={[orphan]} onOpen={vi.fn()} onDelete={vi.fn()} />);
    expect(q("button.highlight-body")).toBeNull();
    expect(q(".highlight-meta")?.textContent).toContain("Chat deleted");
  });

  it("tells how to save one when there are none", async () => {
    view = await mount(<HighlightList highlights={[]} onOpen={vi.fn()} onDelete={vi.fn()} />);
    expect(view.container.textContent).toContain("Select text in an answer and press Save.");
  });

  it("folds", async () => {
    view = await mount(<HighlightList highlights={[kept]} onOpen={vi.fn()} onDelete={vi.fn()} />);
    await click(q(".highlights-head"));
    expect(q(".highlights-list")).toBeNull();
    expect(q(".highlights-head")?.getAttribute("aria-expanded")).toBe("false");
  });

  it("asks before deleting", async () => {
    const onDelete = vi.fn(async () => {});
    view = await mount(<HighlightList highlights={[kept]} onOpen={vi.fn()} onDelete={onDelete} />);
    await click(q('button[aria-label="Options for this highlight"]'));
    await click(buttonByText(document.body, "Delete"));
    expect(onDelete).not.toHaveBeenCalled();
    await click(buttonByText(document.body, "Delete highlight"));
    expect(onDelete).toHaveBeenCalledWith(kept);
    expect(document.querySelector('[role="dialog"]')).toBeNull();
  });
});
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `npm --prefix ui test -- HighlightList citations`
Expected: FAIL (`./HighlightList` cannot be resolved; `withoutMarkers` is not exported).

- [ ] **Step 3: Add the type and the helper**

`ui/src/types.ts`, after `ChatDetail`:

```ts
/** A part of an answer the user saved. Offsets are code points in the message content. */
export type SavedHighlight = {
  id: number;
  /** The saved text as it was, [n] markers included. */
  text: string;
  /** Null once the chat is deleted; the text and the title stay. */
  chat_id: number | null;
  message_id: number | null;
  start: number;
  end: number;
  chat_title: string;
  created_at: string;
};
```

`ui/src/citations.ts`, after `const MARKER = …`:

```ts
const MARKER_AND_SPACE = new RegExp(String.raw`\s*${MARKER_SOURCE}`, "g");

/** Text without its [n] markers, for a place that has no sources to point them at. */
export function withoutMarkers(text: string): string {
  return text.replace(MARKER_AND_SPACE, "").trim();
}
```

- [ ] **Step 4: Write the component**

Create `ui/src/HighlightList.tsx`:

```tsx
import { Bookmark, ChevronDown, ChevronRight, Copy, MoreHorizontal, Trash2 } from "lucide-react";
import { useRef, useState } from "react";
import { withoutMarkers } from "./citations";
import ConfirmDialog from "./ConfirmDialog";
import { getLanguage, useT } from "./i18n";
import RowMenu from "./RowMenu";
import type { SavedHighlight } from "./types";

type Props = {
  highlights: SavedHighlight[];
  /** Open the highlight's chat at the highlight; only offered while the chat exists. */
  onOpen: (highlight: SavedHighlight) => void;
  /** Delete it in the core; reject with an Error to show its message in the dialog. */
  onDelete: (highlight: SavedHighlight) => Promise<void>;
};

type MenuState = { id: number; above: number; below: number; left: number };

const MENU_GAP = 3; // the menu starts this far right of the button's left edge

/** The sidebar's highlights, newest first: open one at its chat, copy it, or delete it. */
export default function HighlightList({ highlights, onOpen, onDelete }: Props) {
  const t = useT();
  const [open, setOpen] = useState(true); // shortcut: not saved; save it if people want it to stay
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [deleting, setDeleting] = useState<SavedHighlight | null>(null);
  const trigger = useRef<HTMLElement | null>(null);
  const menuHighlight = highlights.find((highlight) => highlight.id === menu?.id);

  function openMenu(id: number, button: HTMLElement) {
    if (menu?.id === id) {
      setMenu(null);
      return;
    }
    trigger.current = button;
    const rect = button.getBoundingClientRect();
    setMenu({ id, above: rect.top, below: rect.bottom, left: rect.left + MENU_GAP });
  }

  function closeMenu(refocus: boolean) {
    setMenu(null);
    if (refocus) trigger.current?.focus();
  }

  return (
    <section className="highlights">
      <button
        type="button"
        className="highlights-head"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
      >
        {open ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
        <Bookmark size={16} />
        <span className="highlights-title">{t("highlights.title")}</span>
        <span className="project-count">{highlights.length}</span>
      </button>
      {open &&
        (highlights.length === 0 ? (
          <p className="project-empty">{t("highlights.empty")}</p>
        ) : (
          <ul className="highlights-list">
            {highlights.map((highlight) => {
              const gone = highlight.chat_id === null || highlight.message_id === null;
              const body = (
                <>
                  <span className="highlight-text">{withoutMarkers(highlight.text)}</span>
                  <span className="highlight-meta">
                    {gone ? t("highlights.chatDeleted") : highlight.chat_title || t("chatList.untitled")}
                    {" · "}
                    {new Date(highlight.created_at).toLocaleDateString(getLanguage())}
                  </span>
                </>
              );
              return (
                <li key={highlight.id} className="highlight">
                  {gone ? (
                    <div className="highlight-body">{body}</div>
                  ) : (
                    <button type="button" className="highlight-body" onClick={() => onOpen(highlight)}>
                      {body}
                    </button>
                  )}
                  <button
                    type="button"
                    className="icon-button row-more"
                    aria-label={t("highlights.options")}
                    aria-haspopup="menu"
                    aria-expanded={menu?.id === highlight.id}
                    onClick={(event) => openMenu(highlight.id, event.currentTarget)}
                  >
                    <MoreHorizontal size={16} />
                  </button>
                </li>
              );
            })}
          </ul>
        ))}
      {menu && menuHighlight && (
        <RowMenu
          above={menu.above}
          below={menu.below}
          left={menu.left}
          label={t("highlights.options")}
          onClose={closeMenu}
        >
          <button
            type="button"
            role="menuitem"
            className="menu-item"
            onClick={() => {
              setMenu(null);
              // Some web views refuse clipboard writes; there is nothing else to do then.
              navigator.clipboard?.writeText(withoutMarkers(menuHighlight.text)).catch(() => undefined);
            }}
          >
            <Copy size={16} />
            {t("chat.copy")}
          </button>
          <button
            type="button"
            role="menuitem"
            className="menu-item danger"
            onClick={() => {
              setMenu(null);
              setDeleting(menuHighlight);
            }}
          >
            <Trash2 size={16} />
            {t("highlights.delete")}
          </button>
        </RowMenu>
      )}
      {deleting && (
        <ConfirmDialog
          title={t("highlights.deleteTitle")}
          text={t("highlights.deleteText")}
          confirmLabel={t("highlights.deleteConfirm")}
          danger
          onConfirm={async () => {
            await onDelete(deleting);
            setDeleting(null);
          }}
          onCancel={() => setDeleting(null)}
        />
      )}
    </section>
  );
}
```

- [ ] **Step 5: Style it**

`ui/src/styles.css`, after the `.project-empty` rule:

```css
/* Highlights: the saved parts of answers, under the project tree */
.highlights {
  flex: none;
  margin-top: 12px;
  padding-top: 8px;
  border-top: 1px solid var(--border);
}

.highlights-head {
  display: flex;
  align-items: center;
  gap: 6px;
  width: 100%;
  padding: 6px 4px;
  border: 0;
  background: none;
  color: var(--text);
  font-size: 13px;
  font-weight: 600;
  text-align: left;
}

.highlights-title {
  flex: 1;
}

.highlights-list {
  max-height: 33vh;
  margin: 0 -4px;
  padding: 0 4px;
  overflow-y: auto;
  list-style: none;
}

.highlight {
  display: flex;
  align-items: flex-start;
  gap: 2px;
  border-radius: 8px;
}

.highlight:hover {
  background: var(--hover);
}

.highlight-body {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
  padding: 6px 4px;
  border: 0;
  background: none;
  color: var(--text);
  font-size: 13px;
  text-align: left;
}

.highlight-text {
  display: -webkit-box;
  overflow: hidden;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 3;
}

.highlight-meta {
  overflow: hidden;
  color: var(--muted);
  font-size: 12px;
  text-overflow: ellipsis;
  white-space: nowrap;
}
```

Check that `--hover`, `--text` and `--muted` exist in `styles.css` (`grep -n "^  --hover\|^  --text\|^  --muted" ui/src/styles.css`); use the names the chat rows use if one differs.

- [ ] **Step 6: Run the tests**

Run: `npm --prefix ui test -- HighlightList citations`
Expected: all PASS.

- [ ] **Step 7: Commit**

```bash
git add ui/src
git commit -m "feat: the sidebar list of highlights

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 5: Wire it up: App state, saving, opening at the highlight

**Files:**
- Modify: `ui/src/ChatView.tsx` (`Reveal` type and prop; reveal effects; `highlightFor`; `data-message-id`)
- Modify: `ui/src/App.tsx` (state, refresh, save, delete, open; render `HighlightList`; pass props to `ChatView`)
- Modify: `ui/src/App.test.tsx` (route `GET /api/highlights` in every `mockFetch`; one new test)
- Modify: `ui/src/App.chats.test.tsx` (route `GET /api/highlights` in its fetch stub)
- Test: `ui/src/ChatView.check.test.tsx` (reveal test)

**Interfaces:**
- Consumes: `SavedHighlight` (Task 4), `HighlightList` (Task 4), `ChatView`'s `onSaveHighlight` (Task 3), the routes (Task 2).
- Produces: `export type Reveal = { messageId: number; start: number; end: number; key: number }` in `ChatView.tsx` (code points; a new `key` reveals again); `ChatView` prop `reveal?: Reveal | null`.

- [ ] **Step 1: Write the failing tests**

In `ui/src/ChatView.check.test.tsx`, add `vi.useRealTimers();` and
`delete (Element.prototype as Partial<Element>).scrollIntoView;` to `afterEach`, then append:

```tsx
describe("opening a saved highlight", () => {
  it("scrolls to the highlight and marks it for a moment", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const scrolled = vi.fn();
    Element.prototype.scrollIntoView = scrolled; // jsdom has none
    mockFetch({
      "GET /api/chats/5": () =>
        json({ ...chat, messages: [message(1, "user", "Leave?"), message(2, "assistant", content, sources)] }),
    });
    view = await mount(<ChatView {...base} chatId={5} reveal={{ messageId: 2, start: 0, end: 5, key: 1 }} />);
    expect(answerText().querySelector("mark.answer-hit")?.textContent).toBe("Staff");
    expect(scrolled).toHaveBeenCalled();
    await act(async () => {
      vi.advanceTimersByTime(2000);
    });
    expect(answerText().querySelector("mark.answer-hit")).toBeNull();
  });
});
```

In `ui/src/App.test.tsx`, add `"GET /api/highlights": () => json({ highlights: [] }),` to
`withChats` (before `...extra`) and to each of the three other `mockFetch({…})` calls. In
`ui/src/App.chats.test.tsx`, add to the stub, before the `throw`:

```ts
        if (key === "GET /api/highlights") return json({ highlights: [] });
```

Then add to the `describe("App", …)` block of `App.test.tsx`:

```tsx
  it("opens a highlight's chat from the sidebar at the highlight", async () => {
    const saved = {
      id: 1,
      text: "Rent is due",
      chat_id: lease.id,
      message_id: 2,
      start: 0,
      end: 11,
      chat_title: lease.title,
      created_at: "2026-10-25T10:00:00+00:00",
    };
    const said = (id: number, role: string, content: string) => ({
      id,
      role,
      content,
      provider: null,
      model: null,
      created_at: "t",
      sources: [],
    });
    withChats({
      "GET /api/highlights": () => json({ highlights: [saved] }),
      [`GET /api/chats/${lease.id}`]: () =>
        json({
          ...lease,
          messages: [said(1, "user", "Rent?"), said(2, "assistant", "Rent is due on the 1st.")],
          context: null,
        }),
    });
    view = await mount(<App />);
    await click(view.container.querySelector("button.highlight-body"));
    expect(view.container.querySelector("mark.answer-hit")?.textContent).toBe("Rent is due");
  });
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `npm --prefix ui test -- App ChatView.check`
Expected: the reveal test and the new App test FAIL (no mark; no `.highlight-body`).

- [ ] **Step 3: Reveal in ChatView**

In `ui/src/ChatView.tsx`:
- Import `cpToUtf16` beside `utf16ToCp` from `./offsets`.
- Above `type Props`:

```tsx
/** A highlight to show: its message and span (code points). A new `key` shows it again. */
export type Reveal = { messageId: number; start: number; end: number; key: number };

/** How long an opened highlight stays marked, in ms. */
const REVEAL_MS = 2000;
```

- `Props`: add `/** A highlight opened from the sidebar: scrolled to and marked for a moment. */ reveal?: Reveal | null;` and take `reveal` in the destructured props.
- Near the other state of `ChatView`:

```tsx
  // The opened highlight while it is marked (UTF-16 offsets), and the reveal already shown.
  const [revealed, setRevealed] = useState<(Highlight & { messageId: number }) | null>(null);
  const revealedKey = useRef<number | null>(null);

  useEffect(() => {
    if (!reveal || reveal.key === revealedKey.current || !detail || detail.id !== chatId) return;
    const message = detail.messages.find((m) => m.id === reveal.messageId);
    if (!message) return;
    revealedKey.current = reveal.key;
    setRevealed({
      messageId: message.id,
      start: cpToUtf16(message.content, reveal.start),
      end: cpToUtf16(message.content, reveal.end),
    });
  }, [reveal, detail, chatId]);

  useEffect(() => {
    if (!revealed) return;
    scroller.current
      ?.querySelector(`[data-message-id="${revealed.messageId}"] mark.answer-hit`)
      ?.scrollIntoView?.({ block: "center" });
    const timer = window.setTimeout(() => setRevealed(null), REVEAL_MS);
    return () => window.clearTimeout(timer);
  }, [revealed]);
```

(Place it after `detail` and `scroller` are declared. `Highlight` is already imported for
`highlightFor`; if not, import the type from `./AnswerText`.)

- Change `highlightFor` to:

```tsx
  const highlightFor = (owner: number): Highlight | null =>
    revealed?.messageId === owner
      ? revealed
      : lastCheck?.messageId === owner
        ? { start: lastCheck.start, end: lastCheck.end }
        : null;
```

- In `Answer`'s last `return`, give the root `data-message-id={messageId}`:
  `<div className="message assistant" data-message-id={messageId}>`.

- [ ] **Step 4: App state and handlers**

In `ui/src/App.tsx`:
- Imports: `import HighlightList from "./HighlightList";`, add `type Reveal` to the
  `ChatView` import (`import ChatView, { type Reveal } from "./ChatView";`), and add
  `SavedHighlight` to the import from `./types`.
- State, beside the others:

```tsx
  const [highlights, setHighlights] = useState<SavedHighlight[]>([]);
  // The highlight to show in the chat; the sequence makes a second click show it again.
  const [reveal, setReveal] = useState<Reveal | null>(null);
  const revealSeq = useRef(0);
```

- Before `refreshChats`:

```tsx
  // The highlights' titles and "Chat deleted" labels follow the chats, so they reload with them.
  const refreshHighlights = useCallback(async () => {
    try {
      setHighlights((await api<{ highlights: SavedHighlight[] }>("GET", "/api/highlights")).highlights);
    } catch (e) {
      setProblem((e as Error).message);
    }
  }, []);
```

- In `refreshChats`, first line inside the callback: `void refreshHighlights();`, and change its
  dependency list from `[]` to `[refreshHighlights]`.
- In `renameChat` and `deleteChat`, after their `setChats(…)` line: `void refreshHighlights();`.
- After `requestDelete`:

```tsx
  async function saveHighlight(messageId: number, start: number, end: number) {
    try {
      const saved = await api<SavedHighlight>("POST", "/api/highlights", {
        message_id: messageId,
        start,
        end,
      });
      setHighlights((list) => [saved, ...list]);
    } catch (e) {
      setProblem((e as Error).message);
    }
  }

  /** Delete a highlight; a failure is thrown to the dialog, which shows it and stays open. */
  async function deleteHighlight(highlight: SavedHighlight) {
    await api("DELETE", `/api/highlights/${highlight.id}`);
    setHighlights((list) => list.filter((item) => item.id !== highlight.id));
  }

  function openHighlight(highlight: SavedHighlight) {
    if (highlight.chat_id === null || highlight.message_id === null) return;
    selectChat(highlight.chat_id);
    setReveal({
      messageId: highlight.message_id,
      start: highlight.start,
      end: highlight.end,
      key: ++revealSeq.current,
    });
  }
```

- Render, right after the `<ProjectTree … />` element and before `<div className="sidebar-fill" />`:

```tsx
        <HighlightList highlights={highlights} onOpen={openHighlight} onDelete={deleteHighlight} />
```

- On `<ChatView …>`, add:

```tsx
              onSaveHighlight={(messageId, start, end) => void saveHighlight(messageId, start, end)}
              reveal={reveal}
```

- [ ] **Step 5: Run every UI test and the build**

Run: `npm --prefix ui test` then `npm --prefix ui run build`
Expected: all PASS; the build type-checks.

- [ ] **Step 6: Check it in the app**

Run the core and the UI (`uv run tamra --dev`, then `npm --prefix ui run dev`, open
`http://localhost:5173/#token=dev`). Ask a question, select a sentence, press Save, and check:
the card appears at the top of Highlights; clicking it scrolls to the sentence and marks it for
two seconds; deleting the chat turns the card into "Chat deleted"; Copy and Delete work; the
list scrolls on its own once it is taller than a third of the window.

- [ ] **Step 7: Commit**

```bash
git add ui/src
git commit -m "feat: save highlights from answers and open them from the sidebar

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 6: Docs and the full check

**Files:**
- Modify: `docs/superpowers/specs/2026-10-02-tamra-design.md` (§4 data model; the features list near "Project notes")
- Modify: `docs/superpowers/specs/2026-10-25-highlights-design.md` (status line)

- [ ] **Step 1: Update the design spec**

In §4, after the `message_sources(…)` line:

```markdown
- `highlights(id, text, chat_id, message_id, span_start, span_end, chat_title, created_at)` —
  parts of answers the user saved (highlights spec). `chat_id` and `message_id` become null when
  the chat is deleted; a trigger keeps the title the chat had then. Never used in a prompt.
```

In the features list, after the "Project notes" item:

```markdown
- **Highlights** (`docs/superpowers/specs/2026-10-25-highlights-design.md`): select part of an
  answer and press Save; the sidebar lists every highlight, newest first, and opens its chat at
  that sentence. Highlights outlive their chats and never reach the model.
```

In the highlights spec, change `Status: designed, not implemented.` to
`Status: implemented (plan docs/superpowers/plans/2026-10-25-highlights.md).`

- [ ] **Step 2: Run everything**

Run: `uv run pytest`, `uv run ruff check`, `npm --prefix ui test`, `npm --prefix ui run build`
Expected: all PASS.

- [ ] **Step 3: Commit**

```bash
git add docs
git commit -m "docs: mark highlights implemented

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```
