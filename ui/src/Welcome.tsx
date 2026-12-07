import { AlignLeft, Check, Folder, Lock } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api } from "./api";
import { firstRunStep, nextDownload, recommended, type FirstRunStep } from "./firstRun";
import { useT } from "./i18n";
import logo from "./logo.svg";
import { isDownloading, percent, useModels } from "./models";
import { useSettings } from "./settings";
import { formatSize } from "./SettingsLocal";
import type { Project, SettingsTab } from "./types";

const POLL_MS = 1000;
const STEPS = ["folder", "model", "index"] as const;

type Props = {
  /** The project made in the guide; null until a folder is chosen. */
  project: Project | null;
  onChoose: () => void;
  onOpenSettings: (tab: SettingsTab) => void;
  /** Leave the guide without finishing it; what was done is kept. */
  onLeave: () => void;
  /** The guide is over: the chat takes its place and the question box gets the cursor. */
  onDone: () => void;
};

/** First run: choose a folder, get the model, watch the indexing, then ask. */
export default function Welcome({ project, onChoose, onOpenSettings, onLeave, onDone }: Props) {
  const t = useT();
  return (
    <div className="hero">
      <img className="hero-tile" src={logo} alt="" />
      <h1>{t("welcome.title")}</h1>
      <p className="hero-sub">{t("welcome.subtitle")}</p>
      {project ? (
        <Steps project={project} onOpenSettings={onOpenSettings} onLeave={onLeave} onDone={onDone} />
      ) : (
        <div className="add-card">
          <Rail at={0} />
          <Folder size={28} strokeWidth={1.75} />
          <h2>{t("welcome.addTitle")}</h2>
          <p>{t("welcome.addText")}</p>
          <button type="button" className="btn primary" onClick={onChoose}>
            {t("welcome.choose")}
          </button>
        </div>
      )}
      <div className="badges">
        <span>
          <Lock size={13} />
          {t("welcome.offline")}
        </span>
        <span>
          <Check size={13} />
          {t("welcome.cites")}
        </span>
        <span>
          <AlignLeft size={13} />
          {t("welcome.languages")}
        </span>
      </div>
    </div>
  );
}

/** The three steps as dots on a line; `at` is the current one (0-based), 3 means all done. */
function Rail({ at }: { at: number }) {
  const t = useT();
  return (
    <ol className="first-run-rail">
      {STEPS.map((step, i) => (
        <li key={step} className={i < at ? "done" : i === at ? "current" : undefined} aria-current={i === at ? "step" : undefined}>
          {i < at && <Check size={11} aria-label={t("welcome.stepDone")} />}
          {t(`welcome.step.${step}`)}
        </li>
      ))}
    </ol>
  );
}

function Steps({ project, onOpenSettings, onLeave, onDone }: Omit<Props, "onChoose"> & { project: Project }) {
  const t = useT();
  const { settings, loaded } = useSettings();
  const { models, refresh } = useModels(settings);
  const [error, setError] = useState<string | null>(null);
  const inFlight = useRef(false);
  const lastTarget = useRef<string | null>(null); // what the last click (or chain) started
  const chaining = useRef(false);
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);
  // Until the settings and the models are known, nothing is decided (and nothing is "ready").
  const known = loaded ? models : null;
  const step: FirstRunStep = firstRunStep(project, known, settings);
  const downloading = models ? [models.embedding, ...models.local].find(isDownloading) ?? null : null;
  const next = known ? nextDownload(known, settings.mode) : null;

  // Progress once a second while a model downloads.
  useEffect(() => {
    if (!downloading) return;
    const timer = window.setInterval(() => void refresh(), POLL_MS);
    return () => window.clearInterval(timer);
  }, [downloading, refresh]);

  async function download(manual: boolean) {
    if (!next || downloading || inFlight.current) return;
    inFlight.current = true;
    lastTarget.current = next.id;
    chaining.current = true;
    if (manual) setError(null);
    try {
      await api("POST", `/api/models/${next.id}/download`);
    } catch (e) {
      chaining.current = false;
      if (alive.current) setError((e as Error).message);
    } finally {
      inFlight.current = false;
    }
    await refresh();
  }

  // After a click, a finished download goes on to the next one that is needed. A failed or
  // cancelled one leaves the same model next, so it stops there for the user to retry.
  useEffect(() => {
    if (chaining.current && !downloading && !inFlight.current && next && next.id !== lastTarget.current) {
      void download(false);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps -- only when a download starts or ends
  }, [downloading?.id, next?.id]);

  const skip = (
    <button type="button" className="link-button" onClick={onLeave}>
      {t("welcome.skip")}
    </button>
  );

  if (step === "model" && models) {
    const api_ = settings.mode === "api";
    const pick = recommended(models);
    const failure = models.embedding.error ?? (api_ ? null : pick?.error ?? null);
    const shown = error ?? (downloading ? null : failure);
    return (
      <div className="add-card">
        <Rail at={1} />
        <h2 id="first-run-title">{t("welcome.modelTitle")}</h2>
        {!api_ && pick && <p>{t("welcome.modelText", { name: pick.name, size: formatSize(pick.size, t) })}</p>}
        {!models.embedding.installed && (
          <p className="first-run-note">{t("welcome.searchFirst", { size: formatSize(models.embedding.size, t) })}</p>
        )}
        {downloading ? (
          <div
            className="progress"
            role="progressbar"
            aria-labelledby="first-run-title"
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={percent(downloading)}
          >
            <div className="progress-fill" style={{ width: `${percent(downloading)}%` }} />
          </div>
        ) : (
          next && (
            <button type="button" className="btn primary" onClick={() => void download(true)}>
              {t("welcome.download")}
            </button>
          )
        )}
        {downloading && (
          <p className="first-run-note" role="status">
            {t("welcome.downloading", { name: downloading.name, percent: percent(downloading) })}
          </p>
        )}
        {shown && (
          <p className="field-error" role="alert">
            {shown}
          </p>
        )}
        {(!api_ || !settings.api_key_set) && (
          <button type="button" className="link-button" onClick={() => onOpenSettings("model")}>
            {api_ ? t("welcome.addKey") : t("welcome.useCloud")}
          </button>
        )}
        {skip}
      </div>
    );
  }

  const { indexed, pending, indexing, failed, skipped } = project.index.counts;
  const total = indexed + pending + indexing + failed + skipped;
  return (
    <div className="add-card">
      <Rail at={step === "ready" ? 3 : 2} />
      <h2 id="first-run-title">{step === "ready" ? t("welcome.readyTitle") : t("welcome.indexTitle")}</h2>
      {total > 0 && (
        <div
          className="progress"
          role="progressbar"
          aria-labelledby="first-run-title"
          aria-valuemin={0}
          aria-valuemax={total}
          aria-valuenow={indexed}
        >
          <div className="progress-fill" style={{ width: `${(indexed / total) * 100}%` }} />
        </div>
      )}
      {total > 0 && <p className="first-run-note">{t("welcome.indexText", { indexed, total })}</p>}
      <button type="button" className="btn primary" onClick={onDone} disabled={step !== "ready"}>
        {t("welcome.askFirst")}
      </button>
      {step !== "ready" && skip}
    </div>
  );
}
