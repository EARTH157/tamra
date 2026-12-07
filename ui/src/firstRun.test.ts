import { describe, expect, it } from "vitest";
import { firstRunStep, modelReady, nextDownload } from "./firstRun";
import { embeddingModel, localModel, modelsInfo } from "./test-models";
import type { Project } from "./types";

const idle = { stale: false, counts: { pending: 0, indexing: 0, indexed: 2, failed: 0, skipped: 0 }, current: null, error: null, problems: [] };
const project: Project = { id: 1, name: "Contracts", folder_path: "C:/c", notes: "", index: idle };
const local = { mode: "local" as const, api_key_set: false };
const noModel = modelsInfo({
  active: { mode: "local", label: null, id: null },
  local: [localModel({ installed: false, source: null })],
  uncatalogued: [],
});

describe("firstRunStep", () => {
  it("asks for a folder first", () => {
    expect(firstRunStep(null, null, local)).toBe("folder");
  });

  it("asks for a model while none can answer", () => {
    expect(firstRunStep(project, noModel, local)).toBe("model");
  });

  it("waits on indexing, then is ready", () => {
    const busy = { ...project, index: { ...idle, counts: { ...idle.counts, pending: 3 } } };
    expect(firstRunStep(busy, modelsInfo(), local)).toBe("indexing");
    expect(firstRunStep(project, modelsInfo(), local)).toBe("ready");
  });

  it("skips the model step for a cloud API with a key", () => {
    expect(firstRunStep(project, noModel, { mode: "api", api_key_set: true })).toBe("ready");
  });

  it("is not ready before the models are known", () => {
    expect(firstRunStep(project, null, local)).toBe("indexing");
  });
});

describe("modelReady", () => {
  it("needs the search model too", () => {
    expect(modelReady(modelsInfo({ embedding: embeddingModel({ installed: false }) }), local)).toBe(false);
  });
});

describe("nextDownload", () => {
  it("fetches the search model before the recommended AI model", () => {
    const both = modelsInfo({ ...noModel, embedding: embeddingModel({ installed: false }) });
    expect(nextDownload(both)?.id).toBe("bge-m3-int8");
    expect(nextDownload(noModel)?.id).toBe("qwen3-4b");
    expect(nextDownload(modelsInfo())).toBeNull();
  });

  it("never offers a chat model for a cloud API", () => {
    const api = { mode: "api" as const };
    expect(nextDownload(noModel, api.mode)).toBeNull();
    expect(nextDownload(modelsInfo({ ...noModel, embedding: embeddingModel({ installed: false }) }), api.mode)?.id).toBe("bge-m3-int8");
  });
});
