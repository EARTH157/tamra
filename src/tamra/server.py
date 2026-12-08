"""HTTP API on 127.0.0.1 (spec §2-§3): token-gated JSON routes, SSE answers, and the built UI."""

import dataclasses
import json
import logging
import secrets
import sys
from collections.abc import AsyncIterator, Callable, Iterator
from pathlib import Path
from typing import Annotated, Any, Literal

import anyio
from fastapi import Depends, FastAPI, HTTPException, Query, Request, Response
from fastapi.exceptions import RequestValidationError
from fastapi.responses import JSONResponse, StreamingResponse
from fastapi.staticfiles import StaticFiles
from pydantic import BaseModel, Field, StringConstraints
from starlette.middleware.trustedhost import TrustedHostMiddleware
from starlette.types import ASGIApp, Message, Receive, Scope, Send

import tamra
from tamra import secrets as key_store
from tamra.answer import NothingIndexed, StaleIndex, location_label, source_payloads
from tamra.core import (
    MAX_PROJECT_NAME,
    AnswerBusy,
    BadName,
    BadNotes,
    Core,
    EmbedderUnavailable,
    FileNameNotAllowed,
    FolderMissing,
    FolderNotAllowed,
    FolderUsed,
    NoProjects,
    UnknownProject,
)
from tamra.ingest.parsers import SUPPORTED
from tamra.llm.base import LLMError, ProviderError
from tamra.models.catalog import ModelEntry
from tamra.models.hardware import _is_integrated, recommend
from tamra.models.manager import DownloadBusy, ImportRefused
from tamra.store import Chat, Highlight, NameTaken
from tamra.viewer import (
    MAX_SCALE,
    MIN_SCALE,
    FileMissing,
    PageMissing,
    PathRefused,
    Unreadable,
    ViewerError,
    find_within,
    locate,
    ocr_rects,
    pdf_page_count,
    pdf_rects,
    render_pdf_page,
    text_view,
)

log = logging.getLogger(__name__)

API_PROVIDERS = ("anthropic", "openai")
_EXAMPLE_MODEL = "C:\\Models\\m.gguf" if sys.platform == "win32" else "/home/me/Models/m.gguf"

ALLOWED_HOSTS = ["127.0.0.1", "localhost"]
CONTENT_SECURITY_POLICY = (
    "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; "
    "img-src 'self' data: blob:; connect-src 'self'; object-src 'none'; base-uri 'none'; "
    "frame-ancestors 'none'; form-action 'none'"
)


class TokenGate:
    """Reject /api requests, HTTP and WebSocket, that lack the right per-launch token: the MCP
    token for /api/mcp/* (AI apps), the UI token for every other /api path. Without an MCP
    token the /api/mcp routes stay closed."""

    def __init__(self, app: ASGIApp, token: str, mcp_token: str | None = None):
        self.app = app
        self.token = token.encode()
        self.mcp_token = mcp_token.encode() if mcp_token else None

    async def __call__(self, scope: Scope, receive: Receive, send: Send) -> None:
        if scope["type"] in ("http", "websocket") and _is_api(scope["path"]):
            expected = self.mcp_token if _is_mcp(scope["path"]) else self.token
            supplied = dict(scope["headers"]).get(b"x-tamra-token", b"")
            if expected is None or not secrets.compare_digest(supplied, expected):
                if scope["type"] == "http":
                    response = JSONResponse({"detail": "invalid token"}, status_code=401)
                    await response(scope, receive, send)
                else:
                    await receive()  # websocket.connect
                    await send({"type": "websocket.close", "code": 1008})
                return
        await self.app(scope, receive, send)


def _is_api(path: str) -> bool:
    path = "/" + path.lstrip("/")
    return path == "/api" or path.startswith("/api/")


def _is_mcp(path: str) -> bool:
    path = "/" + path.lstrip("/")
    return path == "/api/mcp" or path.startswith("/api/mcp/")


class SecurityHeaders:
    """Add the Content-Security-Policy and related headers to every HTTP response."""

    def __init__(self, app: ASGIApp):
        self.app = app

    async def __call__(self, scope: Scope, receive: Receive, send: Send) -> None:
        if scope["type"] != "http":
            await self.app(scope, receive, send)
            return

        async def send_with_headers(message: Message) -> None:
            if message["type"] == "http.response.start":
                headers = list(message.get("headers", []))
                headers += [
                    (b"content-security-policy", CONTENT_SECURITY_POLICY.encode()),
                    (b"x-content-type-options", b"nosniff"),
                    (b"referrer-policy", b"no-referrer"),
                ]
                message = {**message, "headers": headers}
            await send(message)

        await self.app(scope, receive, send_with_headers)


class ProjectBody(BaseModel):
    # Left out, the name is the folder's name. A name that is given is checked by the route,
    # which answers 400 (not 422) for a blank or over-long one.
    name: str | None = None
    folder_path: str = Field(min_length=1, max_length=1000)


class ProjectChangeBody(BaseModel):
    name: str | None = None
    notes: str | None = None


class FolderBody(BaseModel):
    folder_path: str = Field(min_length=1, max_length=1000)


class NewChatBody(BaseModel):
    project_id: int | None = None
    general: bool = False  # a general chat (spec §6): no home project, listed under Chats


class ChatChangeBody(BaseModel):
    title: str | None = Field(default=None, min_length=1, max_length=200)
    project_id: int | None = None


class ScopeBody(BaseModel):
    project_ids: list[int]


class QuestionBody(BaseModel):
    content: str = Field(min_length=1, max_length=4000)
    mode: Literal["answer", "search", "chat"] = "answer"
    think: bool = False


class AttributionBody(BaseModel):
    message_id: int
    # The UI sends a raw substring of the message; surrounding whitespace is not part of it.
    selection: Annotated[
        str, StringConstraints(strip_whitespace=True, min_length=1, max_length=2000)
    ]
    n: int | None = Field(default=None, ge=1)
    # Where the selection starts in the message content, in code points (Python's indices). It
    # tells apart repeated sentences; a start that does not point at the selection is ignored.
    start: int | None = Field(default=None, ge=0)


# The longest highlight, in code points: the same limit as a checked selection.
MAX_HIGHLIGHT = 2000


class HighlightBody(BaseModel):
    message_id: int
    # Where the saved part starts and ends in the message content, in code points.
    start: int = Field(ge=0)
    end: int = Field(ge=0)


class ApiKeyBody(BaseModel):
    provider: str = Field(max_length=40)
    key: str


class ImportBody(BaseModel):
    path: str = Field(min_length=1, max_length=1000)


class UnlinkBody(BaseModel):
    path: str = Field(min_length=1, max_length=1000)


ProjectName = Annotated[str, StringConstraints(min_length=1, max_length=MAX_PROJECT_NAME)]


class McpSearchBody(BaseModel):
    query: Annotated[str, StringConstraints(strip_whitespace=True, min_length=1, max_length=4000)]
    # Left out: every project. Given: 1 to 50 names.
    projects: Annotated[list[ProjectName], Field(min_length=1, max_length=50)] | None = None
    k: int = Field(default=8, ge=1, le=20)


MCP_OFF_DETAIL = "AI access is off. Turn it on in Tamra: Settings > General > AI apps."


def create_app(
    token: str,
    ui_dir: Path | None,
    core: Core | None = None,
    pick_folder: Callable[[], str | None] | None = None,
    pick_file: Callable[[], str | None] | None = None,
    open_data_folder: Callable[[], None] | None = None,
    open_external: Callable[[Path], None] | None = None,
    mcp_token: str | None = None,
) -> FastAPI:
    if not token:
        raise ValueError("the API token must not be empty")  # an empty token would match ""
    app = FastAPI(docs_url=None, redoc_url=None, openapi_url=None)

    @app.exception_handler(RequestValidationError)
    async def invalid_request(request: Request, exc: RequestValidationError) -> JSONResponse:
        # FastAPI's default body echoes each field's input, which here can be an API key.
        errors = [{"loc": e["loc"], "msg": e["msg"], "type": e["type"]} for e in exc.errors()]
        return JSONResponse({"detail": errors}, status_code=422)

    @app.get("/api/health")
    def health() -> dict[str, str]:
        return {"status": "ok", "version": tamra.__version__}

    @app.post("/api/pick-folder")
    def choose_folder() -> dict:
        if pick_folder is None:
            raise HTTPException(
                status_code=501, detail="The folder picker is only available in the Tamra window."
            )
        return {"folder_path": pick_folder()}

    @app.post("/api/pick-file")
    def choose_file() -> dict:
        if pick_file is None:
            raise HTTPException(
                status_code=501, detail="The file picker is only available in the Tamra window."
            )
        return {"file_path": pick_file()}

    @app.post("/api/open-data-folder", status_code=204)
    def show_data_folder() -> Response:
        if open_data_folder is None:
            raise HTTPException(
                status_code=501,
                detail="Opening the data folder is only available in the Tamra window.",
            )
        try:
            open_data_folder()
        except OSError as e:
            log.warning("cannot open the data folder: %s", e)
            raise HTTPException(status_code=500, detail="Could not open the data folder.") from e
        return Response(status_code=204)

    if core is not None:
        _add_routes(app, core)
        _add_highlight_routes(app, core)
        _add_viewer_routes(app, core, open_external)
        _add_settings_routes(app, core)
        _add_model_routes(app, core)
        _add_mcp_routes(app, core)
    if ui_dir is not None:
        if not (ui_dir / "index.html").is_file():
            raise RuntimeError(
                f"The user interface is missing ({ui_dir / 'index.html'}). "
                "Build it with: npm --prefix ui run build"
            )
        app.mount("/", StaticFiles(directory=ui_dir, html=True), name="ui")
    # The last one added runs first: response headers, then the host check, then the token.
    app.add_middleware(TokenGate, token=token, mcp_token=mcp_token)
    app.add_middleware(TrustedHostMiddleware, allowed_hosts=ALLOWED_HOSTS)
    app.add_middleware(SecurityHeaders)
    return app


async def _sse(events: Iterator[dict]) -> AsyncIterator[str]:
    """Server-Sent Events from a blocking event iterator, advanced on worker threads.

    When the client goes away the response is cancelled; closing the iterator then lets the
    answer service keep the partial answer and stop generating.
    """
    try:
        while True:
            event = await anyio.to_thread.run_sync(next, events, None)
            if event is None:
                break
            yield f"data: {json.dumps(event, ensure_ascii=False)}\n\n"
    finally:
        with anyio.CancelScope(shield=True):
            await anyio.to_thread.run_sync(events.close)


def _project_payload(view: dict) -> dict:
    """A project as the API shows it, from `Core.projects()` / `Core.project()`."""
    return {
        "id": view["id"],
        "name": view["name"],
        "folder_path": view["folder_path"],
        "notes": view["notes"],
        "index": {
            key: view[key] for key in ("counts", "stale", "current", "error", "reading", "problems")
        },
    }


SEARCH_LIMIT = 30  # chats a search lists
EXCERPT_CHARS = 120


def _excerpt(text: str, query: str) -> str:
    """About EXCERPT_CHARS of text around the first place it contains query, on one line."""
    at = text.lower().find(query.lower())
    start = max(0, at - EXCERPT_CHARS // 3)  # at -1 (a case the store folded): from the start
    end = start + EXCERPT_CHARS
    cut = " ".join(text[start:end].split())
    return ("…" if start else "") + cut + ("…" if end < len(text) else "")


def _chat_payload(chat: Chat) -> dict:
    return {
        "id": chat.id,
        "title": chat.title,
        "created_at": chat.created_at,
        "updated_at": chat.updated_at,
        "project_id": chat.collection_id,  # the home project; None for a chat made before any
        "scope": chat.scope,  # the project ids a question searches
    }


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


BAD_NAME_DETAIL = (
    f"The project name must be 1 to {MAX_PROJECT_NAME} characters, "
    "without control or format characters."
)
BAD_NOTES_DETAIL = "Project notes must be at most 1,000 characters, without control characters."
# How a ValueError from a project change shows to the client: the first class that matches wins.
# The details are fixed, so a path the user typed is never sent back.
_PROJECT_ERRORS: tuple[tuple[type[ValueError], int, str], ...] = (
    (NameTaken, 409, "Another project already has this name."),
    (FolderUsed, 409, "This folder is already used by another project."),
    (FolderMissing, 400, "Folder not found."),
    (
        FolderNotAllowed,
        400,
        "Choose a folder of documents, not a whole drive or Tamra's own folder.",
    ),
    (BadName, 400, BAD_NAME_DETAIL),
    (BadNotes, 400, BAD_NOTES_DETAIL),
)


def _project_error(e: ValueError) -> HTTPException:
    for kind, status, detail in _PROJECT_ERRORS:
        if isinstance(e, kind):
            return HTTPException(status_code=status, detail=detail)
    return HTTPException(status_code=400, detail="The project could not be changed.")


def _project_response(core: Core, collection_id: int) -> dict:
    view = core.project(collection_id)
    if view is None:  # deleted since the change
        raise HTTPException(status_code=404, detail="Project not found.")
    return _project_payload(view)


def _add_project_routes(app: FastAPI, core: Core) -> None:
    @app.get("/api/projects")
    def list_projects() -> dict:
        return {"projects": [_project_payload(view) for view in core.projects()]}

    @app.post("/api/projects", status_code=201)
    def create_project(body: ProjectBody) -> dict:
        if body.name is not None and not body.name.strip():
            raise _project_error(BadName())  # left out is fine; given, it must not be blank
        try:
            collection = core.create_project(body.name or "", body.folder_path)
        except ValueError as e:
            raise _project_error(e) from e
        return _project_response(core, collection.id)

    @app.patch("/api/projects/{project_id}")
    def change_project(project_id: int, body: ProjectChangeBody) -> dict:
        """Rename a project and/or set its notes; a refused part changes nothing."""
        if body.name is not None or body.notes is not None:
            try:
                changed = core.change_project(project_id, name=body.name, notes=body.notes)
            except ValueError as e:
                raise _project_error(e) from e
            if changed is None:
                raise HTTPException(status_code=404, detail="Project not found.")
        return _project_response(core, project_id)

    @app.put("/api/projects/{project_id}/folder")
    def change_folder(project_id: int, body: FolderBody) -> dict:
        try:
            collection = core.change_project_folder(project_id, body.folder_path)
        except ValueError as e:
            raise _project_error(e) from e
        if collection is None:
            raise HTTPException(status_code=404, detail="Project not found.")
        return _project_response(core, project_id)

    @app.put("/api/projects/{project_id}/files/{name}", status_code=201)
    async def add_file(project_id: int, name: str, request: Request) -> dict:
        """Add a dropped file to the project's folder; the body is the file's bytes."""
        content = await request.body()
        try:
            added = await anyio.to_thread.run_sync(core.add_file, project_id, name, content)
        except FileNameNotAllowed as e:
            raise HTTPException(
                status_code=400, detail="Only PDF, DOCX, TXT and MD files can be added."
            ) from e
        except FileExistsError as e:
            raise HTTPException(
                status_code=409, detail="A file with this name is already in the project."
            ) from e
        except OSError as e:  # the folder is gone, full or read-only: no path is sent back
            log.warning("cannot add %s to project %s: %s", name, project_id, e)
            raise HTTPException(status_code=400, detail="The file could not be saved.") from e
        if added is None:
            raise HTTPException(status_code=404, detail="Project not found.")
        return {"name": added.name}

    @app.post("/api/projects/{project_id}/rebuild", status_code=202)
    def rebuild_project(project_id: int) -> dict:
        if not core.rebuild_project(project_id):
            raise HTTPException(status_code=404, detail="Project not found.")
        return {"status": "rebuilding"}

    @app.delete("/api/projects/{project_id}")
    def delete_project(project_id: int) -> dict:
        try:
            deleted = core.delete_project(project_id)
        except AnswerBusy as e:
            raise HTTPException(
                status_code=409, detail="An answer is being written. Wait for it to finish."
            ) from e
        if deleted is None:
            raise HTTPException(status_code=404, detail="Project not found.")
        return {"chats_deleted": deleted}


def _add_routes(app: FastAPI, core: Core) -> None:
    _add_project_routes(app, core)

    @app.get("/api/chats")
    def list_chats() -> dict:
        return {"chats": [_chat_payload(chat) for chat in core.store.list_chats()]}

    # Before /api/chats/{chat_id}, which would take "search" for an id.
    @app.get("/api/chats/search")
    def search_chats(q: Annotated[str, Query(min_length=1, max_length=200)]) -> dict:
        """Chats whose title or messages contain q, each with an excerpt of the newest match."""
        query = q.strip()
        if not query:
            return {"chats": []}
        found = core.store.search_chats(query, SEARCH_LIMIT)
        return {
            "chats": [
                {**_chat_payload(chat), "match": None if hit is None else _excerpt(hit, query)}
                for chat, hit in found
            ]
        }

    @app.post("/api/chats", status_code=201)
    def create_chat(body: NewChatBody | None = None) -> dict:
        if body is not None and body.general:
            if body.project_id is not None:
                raise HTTPException(status_code=400, detail="A general chat has no project.")
            return _chat_payload(core.store.create_chat("", None))
        project_id = body.project_id if body is not None else None
        if project_id is None:
            # No project named: the oldest one (lowest id) is home. Before any project the chat
            # has no home, so it is a general chat.
            projects = core.store.list_collections()
            project_id = min(p.id for p in projects) if projects else None
        try:
            return _chat_payload(core.store.create_chat("", project_id))
        except ValueError as e:  # an unknown project
            raise HTTPException(status_code=404, detail="Project not found.") from e

    @app.get("/api/chats/{chat_id}")
    def get_chat(chat_id: int) -> dict:
        chat = core.store.get_chat(chat_id)
        if chat is None:
            raise HTTPException(status_code=404, detail="Chat not found.")
        messages = [
            {
                "id": m.id,
                "role": m.role,
                "content": m.content,
                "provider": m.provider,
                "model": m.model,
                "created_at": m.created_at,
                "sources": source_payloads(core.store, m.sources),
            }
            for m in core.store.list_messages(chat_id)
        ]
        return {
            **_chat_payload(chat),
            "messages": messages,
            "context": core.store.chat_context(chat_id),
        }

    @app.patch("/api/chats/{chat_id}")
    def change_chat(chat_id: int, body: ChatChangeBody) -> dict:
        """Rename a chat and/or move it to another home project."""
        if core.store.get_chat(chat_id) is None:
            raise HTTPException(status_code=404, detail="Chat not found.")
        if body.project_id is not None and core.store.get_collection(body.project_id) is None:
            raise HTTPException(status_code=404, detail="Project not found.")
        if body.title is not None:  # first: it is the step a bad request can still fail
            try:
                core.store.rename_chat(chat_id, body.title)
            except ValueError as e:
                raise HTTPException(
                    status_code=400, detail="The chat title must not be empty."
                ) from e
        if body.project_id is not None:
            try:
                core.store.move_chat(chat_id, body.project_id)
            except ValueError as e:  # the project was deleted since the check above
                raise HTTPException(status_code=404, detail="Project not found.") from e
        chat = core.store.get_chat(chat_id)
        if chat is None:  # deleted meanwhile
            raise HTTPException(status_code=404, detail="Chat not found.")
        return _chat_payload(chat)

    @app.put("/api/chats/{chat_id}/scope")
    def set_scope(chat_id: int, body: ScopeBody) -> dict:
        if core.store.get_chat(chat_id) is None:
            raise HTTPException(status_code=404, detail="Chat not found.")
        if not body.project_ids:
            raise HTTPException(status_code=400, detail="Choose at least one project to search.")
        try:
            core.store.set_chat_scope(chat_id, body.project_ids)
        except ValueError as e:  # an unknown project
            raise HTTPException(status_code=400, detail="Unknown project.") from e
        chat = core.store.get_chat(chat_id)
        if chat is None:  # deleted meanwhile
            raise HTTPException(status_code=404, detail="Chat not found.")
        return _chat_payload(chat)

    @app.delete("/api/chats", status_code=204)
    def delete_all_chats() -> Response:
        if not core.answers.run_if_idle(core.store.delete_all_chats):
            raise HTTPException(
                status_code=409, detail="An answer is being written. Wait for it to finish."
            )
        return Response(status_code=204)

    @app.delete("/api/chats/{chat_id}", status_code=204)
    def delete_chat(chat_id: int) -> Response:
        if not core.store.delete_chat(chat_id):
            raise HTTPException(status_code=404, detail="Chat not found.")
        return Response(status_code=204)

    @app.post("/api/chats/{chat_id}/messages")
    def ask(chat_id: int, body: QuestionBody) -> StreamingResponse:
        return StreamingResponse(
            _sse(core.answers.ask(chat_id, body.content, mode=body.mode, think=body.think)),
            media_type="text/event-stream",
            headers={"Cache-Control": "no-store"},
        )

    @app.post("/api/answer/cancel", status_code=204)
    def cancel() -> Response:
        core.answers.cancel()
        return Response(status_code=204)


def _viewer_error(e: ViewerError) -> HTTPException:
    """The HTTP error for a ViewerError, with a fixed message: a raw path is never sent."""
    if isinstance(e, FileMissing):
        return HTTPException(status_code=404, detail="File not found.")
    if isinstance(e, PageMissing):
        return HTTPException(status_code=404, detail="Page not found.")
    if isinstance(e, PathRefused):
        return HTTPException(status_code=400, detail="The file path is not valid.")
    if isinstance(e, Unreadable) and e.pdf:
        return HTTPException(status_code=422, detail="This PDF could not be read.")
    return HTTPException(status_code=422, detail="This file could not be read.")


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
            raise HTTPException(status_code=400, detail="The selection is not part of this answer.")
        saved = core.store.add_highlight(message.id, body.start, body.end, text)
        if saved is None:  # the chat was deleted since the message was read
            raise HTTPException(status_code=404, detail="Message not found.")
        return _highlight_payload(saved)

    @app.delete("/api/highlights/{highlight_id}", status_code=204)
    def delete_highlight(highlight_id: int) -> Response:
        if not core.store.delete_highlight(highlight_id):
            raise HTTPException(status_code=404, detail="Highlight not found.")
        return Response(status_code=204)


def _add_viewer_routes(
    app: FastAPI, core: Core, open_external: Callable[[Path], None] | None
) -> None:
    @app.post("/api/attribution")
    def attribute(body: AttributionBody) -> dict:
        message = core.store.get_message(body.message_id)
        if message is None:
            raise HTTPException(status_code=404, detail="Message not found.")
        if message.role != "assistant":
            raise HTTPException(status_code=400, detail="Only an answer has sources.")
        try:
            matches = core.attribute(message, body.selection, body.n, body.start)
        except EmbedderUnavailable as e:
            log.warning("attribution: the embedding model cannot be loaded: %s", e)
            raise HTTPException(
                status_code=503, detail="The embedding model is unavailable."
            ) from e
        except Exception:  # a bug: the client gets a plain 500, the log gets the traceback
            log.error("attribution failed", exc_info=True)
            raise
        sources = {s.n: s for s in message.sources}
        changed: dict[int, bool] = {}
        out = []
        for match in matches:
            source = sources[match.n]
            if match.n not in changed:
                changed[match.n] = core.source_changed(source)
            out.append(
                {
                    "n": match.n,
                    "start": match.start,
                    "end": match.end,
                    "text": source.text[match.start : match.end],
                    "label": match.label,  # "strong" | "partial": never a raw score
                    "file_id": source.file_id,
                    "file": source.rel_path,
                    "location_label": location_label(source.location),
                    "changed": changed[match.n],
                }
            )
        return {"matches": out}

    @app.get("/api/sources/{message_id}/{n}/locate")
    def locate_source(
        message_id: int,
        n: int,
        start: int | None = None,
        end: int | None = None,
        focus: Annotated[str | None, Query(max_length=2000)] = None,
    ) -> dict:
        message = core.store.get_message(message_id)
        source = next((s for s in message.sources if s.n == n), None) if message else None
        if source is None:
            raise HTTPException(status_code=404, detail="Source not found.")
        if (start is None) != (end is None):
            raise HTTPException(status_code=400, detail="Give both start and end, or neither.")
        passage = source.text
        if start is not None and end is not None:
            if not 0 <= start < end <= len(source.text):
                raise HTTPException(status_code=400, detail="The range is outside the source.")
            passage = source.text[start:end]
        if source.file_id is None:
            raise HTTPException(status_code=404, detail="File not found.")
        try:
            record, path, doc = core.document(source.file_id)
            reply: dict = {
                "file_id": record.id,
                "kind": doc.kind,
                "changed": core.file_changed(record, path, source.file_hash),
                "found": False,
            }
            if doc.kind == "pdf":
                reply["page_count"] = pdf_page_count(path)
            found = locate(doc, passage, source.location)
            if found is None:
                return reply
            reply.update(found=True, start=found.start, end=found.end)
            if found.kind == "pdf" and found.page is not None:
                scanned = core.store.ocr_page(record.id, found.page)

                def rects(begin: int, stop: int) -> list[list[float]]:
                    boxes = (
                        ocr_rects(scanned.text, scanned.boxes, begin, stop)
                        if scanned is not None
                        else pdf_rects(path, found.page, begin, stop)
                    )
                    return [list(r) for r in boxes]

                reply.update(
                    page=found.page, rects=rects(found.start, found.end), ocr=scanned is not None
                )
                if focus is not None:
                    # A part of the passage the user selected: every place it is in the passage.
                    reply["focus_rects"] = [
                        r for span in find_within(doc, found, focus) for r in rects(*span)
                    ]
            return reply
        except ViewerError as e:
            raise _viewer_error(e) from e

    @app.get("/api/files/{file_id}/pages/{page}")
    def page_image(file_id: int, page: int, scale: float = 1.5) -> Response:
        if not MIN_SCALE <= scale <= MAX_SCALE:  # also false for NaN
            raise HTTPException(
                status_code=400, detail=f"The scale must be from {MIN_SCALE} to {MAX_SCALE}."
            )
        try:
            _, path = core.file_path(file_id)
            if path.suffix.lower() != ".pdf":
                raise HTTPException(status_code=404, detail="This file has no pages.")
            png = render_pdf_page(path, page, scale)
        except ViewerError as e:
            raise _viewer_error(e) from e
        return Response(png, media_type="image/png", headers={"Cache-Control": "no-store"})

    @app.get("/api/files/{file_id}/text")
    def file_text(file_id: int) -> dict:
        try:
            _, path = core.file_path(file_id)
            if path.suffix.lower() == ".pdf":
                raise HTTPException(status_code=400, detail="A PDF is shown as page images.")
            _, _, doc = core.document(file_id)
            return text_view(doc)
        except ViewerError as e:
            raise _viewer_error(e) from e

    @app.post("/api/files/{file_id}/open", status_code=204)
    def open_file(file_id: int) -> Response:
        if open_external is None:
            raise HTTPException(
                status_code=501, detail="Opening files is only available in the Tamra window."
            )
        try:
            _, path = core.file_path(file_id)  # from the store, never from the request
        except ViewerError as e:
            raise _viewer_error(e) from e
        if path.suffix.lower() not in SUPPORTED:  # never start a program
            raise HTTPException(status_code=400, detail="This file type cannot be opened.")
        try:
            open_external(path)
        except OSError as e:
            log.warning("cannot open a file: %s", type(e).__name__)
            raise HTTPException(status_code=500, detail="Could not open the file.") from e
        return Response(status_code=204)


def _stored_key(provider: str) -> str | None:
    """The saved key, or None when there is none or the key store cannot be read."""
    try:
        return key_store.get_api_key(provider)
    except Exception as e:  # any keyring backend failure; the key is never in the message
        log.warning("cannot read the API key: %s", type(e).__name__)
        return None


def _mcp_command() -> list[str]:
    """How an AI app starts Tamra's MCP server: this exe, or this Python when run from source."""
    if getattr(sys, "frozen", False):
        return [sys.executable, "mcp"]
    return [sys.executable, "-m", "tamra", "mcp"]


def _settings_payload(core: Core) -> dict:
    """The settings, plus whether a key is saved for the selected provider and its last 4
    characters (only for a key longer than 8, so a short key is never nearly revealed)."""
    settings = core.settings
    key = _stored_key(settings.api_provider)
    payload = dataclasses.asdict(settings)
    del payload["linked_models"]  # server-owned: changed by importing or unlinking a model
    return {
        **payload,
        "data_dir": str(core.data_dir),  # read-only: shown in Settings, never a setting
        "api_key_set": key is not None,
        "api_key_hint": key[-4:] if key is not None and len(key) > 8 else None,
        "mcp_command": _mcp_command(),  # read-only: for the "Copy setup" button
        "platform": "windows" if sys.platform == "win32" else "linux",  # read-only: wording
    }


def _add_settings_routes(app: FastAPI, core: Core) -> None:
    @app.get("/api/settings")
    def get_settings() -> dict:
        return _settings_payload(core)

    @app.put("/api/settings")
    def put_settings(changes: dict[str, Any]) -> dict:
        if "linked_models" in changes:
            raise HTTPException(
                status_code=400, detail="linked_models is changed by importing a model file."
            )
        try:
            core.apply_settings(changes)
        except ValueError as e:  # names the unknown or invalid field
            raise HTTPException(status_code=400, detail=str(e)) from e
        return _settings_payload(core)

    @app.put("/api/settings/api-key", status_code=204)
    def put_api_key(body: ApiKeyBody) -> Response:
        if body.provider not in API_PROVIDERS:
            raise HTTPException(status_code=400, detail="Unknown API provider.")
        key = body.key.strip()
        try:
            if key:
                key_store.set_api_key(body.provider, key)
            else:
                key_store.delete_api_key(body.provider)
        except Exception as e:  # never put the key or the backend's message in the response
            log.warning("cannot save the API key: %s", type(e).__name__)
            raise HTTPException(
                status_code=500, detail="The API key could not be saved to the system."
            ) from e
        core.retire_api()  # the cached provider holds the old key
        return Response(status_code=204)

    @app.post("/api/settings/test-connection")
    def test_connection() -> dict:
        """Send a 1-token request with the saved API settings and the stored key.

        It tests the API settings whatever the current mode is, so a key can be tried before
        switching to API mode. It always answers 200 with {ok, reason, message}.
        """
        generator = None
        try:
            provider = core.open_api()
            generator = provider.generate([{"role": "user", "content": "ping"}], max_tokens=1)
            next(generator, None)  # the first chunk, or the end: either proves the call worked
        except ProviderError as e:
            return {"ok": False, "reason": e.reason, "message": str(e)}
        except LLMError as e:
            return {"ok": False, "reason": "other", "message": str(e)}
        except Exception as e:  # never a 500, and never the exception's text (it may name a URL)
            log.warning("connection test failed: %s", type(e).__name__)
            return {"ok": False, "reason": "other", "message": "The connection test failed."}
        finally:
            if generator is not None:
                try:
                    generator.close()
                except Exception as e:  # the route must never answer 500
                    log.warning("closing the connection test failed: %s", type(e).__name__)
        return {"ok": True, "reason": None, "message": "Connected."}


def _entry_payload(entry: ModelEntry, installed: bool, status: dict) -> dict:
    return {
        "id": entry.id,
        "name": entry.name,
        "size": sum(f.size for f in entry.files),
        "installed": installed,
        "state": status["state"],  # idle | downloading | verifying | error
        "done": status["done"],
        "total": status["total"],
        "error": status["error"],
    }


def _add_model_routes(app: FastAPI, core: Core) -> None:
    @app.get("/api/models")
    def get_models() -> dict:
        hardware = core.hardware()  # probed once (it runs llama-server), then remembered
        catalog = core.models.catalog
        models_dir = core.models.models_dir
        installed = catalog.installed(models_dir)  # file sizes only: nothing is hashed here
        status = core.models.status()
        tier = recommend(hardware, catalog)
        choices = core.local_choices()
        sources = {c.id: c.source for c in choices if c.catalogued}
        local = [
            {
                **_entry_payload(m, m.id in sources, status[m.id]),
                "tier": m.tier,
                "recommended": m.tier == tier,
                "license": m.license,
                "languages": list(m.languages),
                "context_length": m.context_length,
                "thinking": m.thinking,
                "min_vram_gb": m.min_vram_gb,
                "source": sources.get(m.id),  # where the installed copy is; None if not installed
            }
            for m in catalog.llms()
        ]
        uncatalogued = []
        for choice in choices:
            if choice.catalogued:
                continue
            try:
                size = choice.path.stat().st_size
            except OSError:
                continue  # removed since the listing
            uncatalogued.append(
                {
                    "id": choice.id,
                    "name": choice.label,
                    "file": choice.path.name,
                    "size": size,
                    "source": choice.source,
                    "path": str(choice.path),
                }
            )
        embedding = catalog.embedding()
        reranker = catalog.reranker()
        ocr = catalog.ocr()
        settings = core.settings
        # The local model that local mode would serve now; the same resolution LocalLLM uses.
        try:
            local_id: str | None
            local_id, local_path, local_name = core.resolve_local_model()
            local_label: str | None = local_name
            # The local model's context window as set, and what "auto" picks on this computer.
            context: dict | None = {
                "tokens": core.local_context(local_path),
                "auto": core.local_context(local_path, "auto"),
            }
        except ProviderError:  # no local model is installed
            local_id = local_label = context = None
        label = settings.api_model if settings.mode == "api" else local_label
        return {
            "hardware": {
                "ram_gb": round(hardware.ram_gb, 1),
                "gpus": [
                    {"name": g.name, "vram_mb": g.vram_mb, "integrated": _is_integrated(g)}
                    for g in hardware.gpus
                ],
            },
            "recommended_tier": tier,
            "active": {"mode": settings.mode, "label": label, "id": local_id},
            "context": context,
            "gpu_offload": core.local.gpu_offload,
            "local": local,
            "uncatalogued": uncatalogued,
            "embedding": _entry_payload(embedding, embedding.id in installed, status[embedding.id]),
            "reranker": None
            if reranker is None
            else _entry_payload(reranker, reranker.id in installed, status[reranker.id]),
            "ocr": None
            if ocr is None
            else _entry_payload(ocr, ocr.id in installed, status[ocr.id]),
        }

    @app.post("/api/models/import")
    def import_model(body: ImportBody) -> dict:
        raw = body.path.strip()
        if raw.startswith(("\\\\?\\", "\\\\.\\")):  # device and extended-length paths
            raise HTTPException(status_code=400, detail=f"Choose an ordinary file path: {raw}")
        path = Path(raw)
        if not path.is_absolute():
            raise HTTPException(
                status_code=400, detail=f"Choose a full file path, for example {_EXAMPLE_MODEL}."
            )
        if not path.is_file():
            raise HTTPException(status_code=400, detail=f"File not found: {raw}")
        try:
            result = core.import_model(path)
        except ImportRefused as e:
            raise HTTPException(status_code=400, detail=str(e)) from e
        except OSError as e:  # the destination: a full disk, or the model file is in use
            log.warning("model import failed: %s", e)
            raise HTTPException(
                status_code=500,
                detail="The model file could not be copied. "
                "Check free disk space and that the model is not in use.",
            ) from e
        return {
            "id": result.id,
            "path": str(result.path),
            "catalogued": result.catalogued,
            "linked": result.linked,
            "warning": result.warning,
        }

    @app.post("/api/models/unlink", status_code=204)
    def unlink_model(body: UnlinkBody) -> Response:
        """Stop using a linked model file. The file itself is never deleted."""
        try:
            core.unlink_model(body.path.strip())
        except KeyError as e:
            raise HTTPException(status_code=404, detail="This file is not linked.") from e
        return Response(status_code=204)

    @app.post("/api/models/{model_id}/download", status_code=202)
    def download_model(model_id: str) -> dict:
        try:
            entry = core.models.catalog.get(model_id)
        except KeyError as e:
            raise HTTPException(status_code=404, detail="Model not found.") from e
        if entry.id in core.models.catalog.installed(core.models.models_dir):
            raise HTTPException(status_code=409, detail="Already installed.")
        try:
            core.models.start_download(model_id)
        except KeyError as e:
            raise HTTPException(status_code=404, detail="Model not found.") from e
        except DownloadBusy as e:
            raise HTTPException(status_code=409, detail="Another download is running.") from e
        return {"status": "downloading"}

    @app.delete("/api/models/{model_id}/download", status_code=204)
    def cancel_download(model_id: str) -> Response:
        try:
            core.models.catalog.get(model_id)
        except KeyError as e:
            raise HTTPException(status_code=404, detail="Model not found.") from e
        core.models.cancel_download(model_id)
        return Response(status_code=204)


def _add_mcp_routes(app: FastAPI, core: Core) -> None:
    """The read-only routes `Tamra.exe mcp` calls for AI apps (MCP spec §5). The TokenGate lets
    only the MCP token in; the switch is read on every request, so turning it off applies at
    once. Every detail is fixed text: no path or query goes back."""

    def require_access() -> None:
        if not core.settings.mcp_enabled:
            raise HTTPException(status_code=403, detail=MCP_OFF_DETAIL)

    @app.get("/api/mcp/projects", dependencies=[Depends(require_access)])
    def mcp_projects() -> dict:
        return {
            "projects": [
                {"name": v["name"], "indexed_files": v["counts"]["indexed"], "stale": v["stale"]}
                for v in core.projects()
            ]
        }

    @app.post("/api/mcp/search", dependencies=[Depends(require_access)])
    def mcp_search(body: McpSearchBody) -> dict:
        try:
            sources, skipped = core.search(body.query, body.projects, body.k)
        except NoProjects as e:
            raise HTTPException(status_code=409, detail="Tamra has no projects yet.") from e
        except UnknownProject as e:
            raise HTTPException(
                status_code=400,
                detail=f"Unknown project: {e.name}. Call list_projects for the names.",
            ) from e
        except StaleIndex as e:
            raise HTTPException(
                status_code=409,
                detail=f"The index of {', '.join(e.names)} was built with a different embedding "
                "model. Rebuild it in Tamra.",
            ) from e
        except NothingIndexed as e:
            raise HTTPException(
                status_code=409,
                detail="No documents are indexed yet. Wait for indexing to finish in Tamra.",
            ) from e
        except EmbedderUnavailable as e:
            raise HTTPException(
                status_code=503,
                detail="The search model is not installed. Download it in Tamra: "
                "Settings > AI model.",
            ) from e
        notices = []
        if skipped:
            notices.append(f"Not searched (rebuild needed): {', '.join(skipped)}")
        if not sources:
            notices.append("No passage matches this query closely enough.")
        return {
            "passages": [
                {
                    "project": s["project"],
                    "file": s["file"],
                    "location": s["label"],
                    "text": s["text"],
                }
                for s in sources
            ],
            "notices": notices,
        }
