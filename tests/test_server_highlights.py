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
