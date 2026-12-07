import { act } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { SettingsProvider } from "./settings";
import { embeddingModel, localModel, modelsInfo, saved } from "./test-models";
import { buttonByText, click, json, type Mounted, mockFetch, mount, settle } from "./test-utils";
import type { ModelsInfo, Project, Settings } from "./types";
import Welcome from "./Welcome";

let view: Mounted | undefined;

afterEach(async () => {
  await view?.unmount();
  view = undefined;
  vi.unstubAllGlobals();
});

const idle = { stale: false, counts: { pending: 0, indexing: 0, indexed: 2, failed: 0, skipped: 0 }, current: null, error: null, problems: [] };
const project: Project = { id: 1, name: "Contracts", folder_path: "C:/c", notes: "", index: idle };
const noChatModel = (over: Partial<ModelsInfo> = {}) =>
  modelsInfo({
    active: { mode: "local", label: null, id: null },
    local: [localModel({ installed: false, source: null })],
    uncatalogued: [],
    ...over,
  });

async function open(settings: Partial<Settings>, models: () => ModelsInfo, extra: Record<string, () => Response> = {}) {
  const onLeave = vi.fn();
  const calls = mockFetch({
    "GET /api/settings": () => json(saved(settings)),
    "GET /api/models": () => json(models()),
    ...extra,
  });
  view = await mount(
    <SettingsProvider>
      <Welcome project={project} onChoose={() => {}} onOpenSettings={() => {}} onLeave={onLeave} onDone={() => {}} />
    </SettingsProvider>,
  );
  await settle();
  return { calls, onLeave };
}

const posts = (calls: { key: string }[]) => calls.filter((c) => c.key.startsWith("POST"));

describe("first-run model step", () => {
  it("sends one download per click", async () => {
    const { calls } = await open({}, () => noChatModel(), {
      "POST /api/models/qwen3-4b/download": () => json({}),
    });
    const button = buttonByText(view!.container, "Download");
    await act(async () => {
      button?.click();
      button?.click(); // before the first request has answered
    });
    await settle();
    expect(posts(calls).map((c) => c.key)).toEqual(["POST /api/models/qwen3-4b/download"]);
  });

  it("stops on a failed download and retries only on a click", async () => {
    let failed = true;
    const { calls } = await open(
      {},
      () => noChatModel({ local: [localModel({ installed: false, source: null, state: failed ? "error" : "idle", error: failed ? "sha256 mismatch" : null })] }),
      { "POST /api/models/qwen3-4b/download": () => json({}) },
    );
    expect(view!.container.querySelector('[role="alert"]')?.textContent).toBe("sha256 mismatch");
    expect(posts(calls)).toHaveLength(0);
    failed = false;
    await click(buttonByText(view!.container, "Download"));
    expect(posts(calls)).toHaveLength(1);
  });

  it("never offers a chat model download for a cloud API without a key", async () => {
    await open({ mode: "api", api_key_set: false }, () => noChatModel({ embedding: embeddingModel({}) }));
    expect(buttonByText(view!.container, "Download")).toBeUndefined();
    expect(buttonByText(view!.container, "Add your API key")).toBeDefined();
  });

  it("offers no cloud link once the cloud API has its key", async () => {
    await open({ mode: "api", api_key_set: true }, () => noChatModel({ embedding: embeddingModel({}) }));
    expect(buttonByText(view!.container, "Add your API key")).toBeUndefined();
    expect(buttonByText(view!.container, "Use a cloud API instead")).toBeUndefined();
  });

  it("offers a cloud API instead in local mode", async () => {
    await open({}, () => noChatModel());
    expect(buttonByText(view!.container, "Use a cloud API instead")).toBeDefined();
  });

  it("leaves the guide on Skip for now", async () => {
    const { onLeave } = await open({}, () => noChatModel());
    await click(buttonByText(view!.container, "Skip for now"));
    expect(onLeave).toHaveBeenCalledOnce();
  });
});

describe("first-run ready step", () => {
  it("keeps the first question disabled until the models are known", async () => {
    vi.stubGlobal("fetch", () => new Promise<Response>(() => {}));
    view = await mount(
      <SettingsProvider>
        <Welcome project={project} onChoose={() => {}} onOpenSettings={() => {}} onLeave={() => {}} onDone={() => {}} />
      </SettingsProvider>,
    );
    expect(buttonByText(view.container, "Ask your first question")?.disabled).toBe(true);
  });
});
