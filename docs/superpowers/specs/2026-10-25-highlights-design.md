# Highlights: keep the sentences of an answer you want to read again

Status: implemented (plan docs/superpowers/plans/2026-10-25-highlights.md).
Date: 2026-10-25.

## Goal

A good answer is often one or two sentences inside a longer reply, in a chat that scrolls away.
Today the only way to keep such a sentence is to copy it somewhere else. The user can now
**select part of an answer and save it as a highlight**. Highlights from every chat and every
project are listed in the sidebar. Clicking one opens its chat at that sentence, where its
sources can be checked as usual.

Highlights are **for the user only**. They never go into a prompt, never change retrieval, and are
not project notes. So an earlier answer of the model can never come back as a "source" of a new
answer.

Out of scope (YAGNI): editing a highlight's text, tags or folders, searching highlights,
exporting them, refusing a duplicate, highlights in the MCP server, and saving from a search-only
or not-found reply (they have no answer text).

## 1. Data

### Storage

Schema v7 adds one table and one trigger. A database at v6 is upgraded in place.

```sql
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
CREATE INDEX highlights_by_message ON highlights(message_id);
CREATE TRIGGER chats_before_delete BEFORE DELETE ON chats BEGIN
    UPDATE highlights SET chat_title = old.title WHERE chat_id = old.id;
END;
```

- `text` is the saved part of the message content, exactly as it was. It keeps any `[n]`
  markers. `span_start`/`span_end` are its offsets in the message content, in code points (as
  `/api/attribution` counts them).
- `chat_title` is the chat's title when the highlight was saved. The trigger sets it to the
  title the chat had when it is deleted. While the chat exists, the list shows its current title.
- **A highlight outlives its chat.** Deleting a chat, all chats, or a project (which deletes its
  home chats) sets `chat_id` and `message_id` to null. The text and title stay. Every one of
  those paths runs a direct `DELETE FROM chats`, so the trigger fires for each.
- The store gains a `Highlight` record (`id, text, chat_id, message_id, start, end, chat_title,
  created_at`) and:
  - `add_highlight(message_id, start, end, text) -> Highlight`. It reads the message's chat and
    the chat's title in the same transaction.
  - `list_highlights() -> list[Highlight]`, newest first. `chat_title` is the chat's current
    title when the chat exists, else the saved one.
  - `delete_highlight(id) -> bool` (False if unknown).

### API

- `GET /api/highlights` returns `{"highlights": [...]}`, newest first. Each item is
  `{id, text, chat_id, message_id, start, end, chat_title, created_at}`. `chat_id` and
  `message_id` are null once the chat is gone.
- `POST /api/highlights` takes `{"message_id": int, "start": int, "end": int}` (code points)
  and returns the new highlight with 201. The server takes the text from the message itself,
  so the client cannot save text that the answer does not hold:
  - an unknown message is a 404 "Message not found.";
  - a user message is a 400 "Only an answer can be highlighted.";
  - offsets outside the content, `start >= end`, more than 2,000 code points, or a span that is
    only whitespace are a 400 "The selection is not part of this answer.". 2,000 is the same
    limit as a checked selection.
- `DELETE /api/highlights/{id}` is a 204, or a 404 "Highlight not found.".

## 2. UI

### Saving

- The button that appears under a selection inside an answer becomes a small toolbar with two
  buttons: **Check source** (as today) and **Save** (a bookmark icon). `CheckSourceButton` is
  renamed `SelectionActions`, and both actions are optional props.
  - A saved answer from Answer mode shows both.
  - A Chat-mode reply shows only Save: it has nothing to check, but its sentences can be kept.
  - An answer still being written shows neither, as today: it has no message id yet.
  - The selection limits are the ones that apply today (2 to 2,000 characters after trimming).
- Save sends `POST /api/highlights`, with the offsets turned from UTF-16 into code points
  (`utf16ToCp`). Pressing Save clears the selection, so the toolbar goes away. On success the new
  highlight is at the top of the sidebar list; a failure shows in the app's problem banner.

### The sidebar list

- A **Highlights** section sits under the project tree, above the index status. Its header shows
  the count and a chevron that folds it. The fold is not saved: it starts open on each launch.
- Open, it has a maximum height of about a third of the sidebar and scrolls inside itself, so the
  chats above stay reachable.
- With no highlights it shows one line: "Select text in an answer and press Save."
- Each highlight is a card:
  - its text, without the `[n]` markers, up to three lines with an ellipsis;
  - its chat's title (an untitled chat is named as in the chat list, "New chat") and the date
    it was saved;
  - a "Chat deleted" label in place of the title link once the chat is gone.
- Clicking a card whose chat exists opens that chat, scrolls its message so the highlight is
  in view, and marks the highlight with the highlight colour for about two seconds (the same mark
  a checked selection gets). A card whose chat is gone does not open anything.
- A card's menu (`RowMenu`) has **Copy** (the text as shown, without markers) and **Delete**.
  Delete asks first in a `ConfirmDialog`, as deleting a chat does.
- The list is loaded when the app starts, every time the chat list is refreshed (after an
  answer, a deleted project, or "delete all chats"), and after a chat is renamed or deleted in
  the sidebar. So the titles and the "Chat deleted" labels follow the chats.

### Opening at the highlight

`ChatView` gets a `reveal` prop: `{messageId, start, end, key}` in code points, as the core
stores them; ChatView turns them into UTF-16 with `cpToUtf16` against the message content. Once the chat's messages are loaded
and hold that message, the view scrolls it into view and passes the span as the answer's
`highlight` for about two seconds. A newer `key` reveals again, even in the same chat. A
message that cannot be found opens the chat without a mark.

## 3. Tests

- Store:
  - add, list (newest first, current chat title) and delete;
  - deleting the chat, all chats, or the home project keeps the highlight with null ids and
    the title the chat had when it was deleted;
  - a v6 database upgrades to v7.
- Server:
  - POST: 201 with the text taken from the message; 404 for an unknown message; 400 for a user
    message, bad offsets, a span over 2,000 code points, and whitespace only;
  - GET order;
  - DELETE: 204, then 404.
- UI:
  - `SelectionActions` shows Save and Check source on an Answer-mode reply, and only Save on a
    Chat-mode reply;
  - Save posts code-point offsets and the new card appears;
  - a card opens its chat and marks the span;
  - a deleted chat's card shows "Chat deleted" and does not open anything;
  - Delete asks, then removes the card;
  - markers are removed from the shown and copied text.
