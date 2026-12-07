import { activeLocal } from "./models";
import type { LocalModel, ModelsInfo, ModelStatus, Project, Settings } from "./types";

export type FirstRunStep = "folder" | "model" | "indexing" | "ready";

type ModeAndKey = Pick<Settings, "mode" | "api_key_set">;

/** Whether a question can be answered: the search model, and a local model or a cloud key. */
export function modelReady(models: ModelsInfo, settings: ModeAndKey): boolean {
  if (!models.embedding.installed) return false;
  if (settings.mode === "api") return settings.api_key_set;
  const { entry, imported } = activeLocal(models);
  return imported !== null || entry?.installed === true;
}

/** The AI model the guide offers: the catalog's pick for this computer. */
export function recommended(models: ModelsInfo): LocalModel | null {
  return (
    models.local.find((m) => m.recommended) ??
    models.local.find((m) => m.tier === models.recommended_tier) ??
    null
  );
}

/**
 * What to download next: the search model first, then the recommended AI model; null if none.
 * With a cloud API only the search model is ever offered.
 */
export function nextDownload(models: ModelsInfo, mode: Settings["mode"] = "local"): ModelStatus | null {
  if (!models.embedding.installed) return models.embedding;
  if (mode === "api") return null;
  const { entry, imported } = activeLocal(models);
  if (imported || entry?.installed) return null;
  const pick = recommended(models);
  return pick && !pick.installed ? pick : null;
}

/** Where the first-run guide is. Until the models list is known it is never "ready". */
export function firstRunStep(project: Project | null, models: ModelsInfo | null, settings: ModeAndKey): FirstRunStep {
  if (!project) return "folder";
  if (!models) return "indexing";
  if (!modelReady(models, settings)) return "model";
  const { pending, indexing } = project.index.counts;
  return pending + indexing > 0 || project.index.current !== null ? "indexing" : "ready";
}
