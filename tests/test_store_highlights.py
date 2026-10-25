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
    message_id = store.add_assistant_message(chat.id, ANSWER, provider=None, model=None, sources=[])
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
