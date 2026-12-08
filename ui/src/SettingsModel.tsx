import { Cloud, Lock } from "lucide-react";
import { useState } from "react";
import { useT } from "./i18n";
import { useModels } from "./models";
import { useSettings } from "./settings";
import SettingsCloud from "./SettingsCloud";
import { RadioMark, Section } from "./SettingsControls";
import SettingsLocal, { ContextSetting, ImportModel } from "./SettingsLocal";
import SettingsSearchModel from "./SettingsSearchModel";
import type { Mode } from "./types";

export const ADVANCED_KEY = "tamra.settings.advanced";

function advancedWasOpen(): boolean {
  try {
    return localStorage.getItem(ADVANCED_KEY) === "1";
  } catch {
    return false; // storage unavailable
  }
}

/** The AI model tab: the mode cards, then the local model list or the Cloud API form. */
export default function SettingsModel() {
  const t = useT();
  const { settings, update } = useSettings();
  const modelsApi = useModels(settings);
  const [error, setError] = useState<string | null>(null);
  const [advanced, setAdvanced] = useState(advancedWasOpen);

  // Search needs the search model: its Download button must not hide in a closed section.
  const embedding = modelsApi.models?.embedding;
  const needsSearchModel = !!embedding && (!embedding.installed || embedding.state === "error");
  const shown = advanced || needsSearchModel;

  function choose(mode: Mode) {
    if (mode === settings.mode) return;
    setError(null);
    update({ mode }).catch((e: Error) => setError(e.message));
  }

  const cards = [
    { mode: "local", icon: <Lock size={16} />, title: "settings.modeLocal", text: "settings.modeLocalText" },
    { mode: "api", icon: <Cloud size={16} />, title: "settings.modeCloud", text: "settings.modeCloudText" },
  ] as const;

  return (
    <>
      <Section title={t("settings.aiMode")}>
        {error && (
          <p className="field-error settings-error" role="alert">
            {error}
          </p>
        )}
        <div className="mode-cards" role="radiogroup" aria-label={t("settings.aiMode")}>
          {cards.map((card) => (
            <button
              key={card.mode}
              type="button"
              role="radio"
              aria-checked={settings.mode === card.mode}
              className={settings.mode === card.mode ? "mode-card selected" : "mode-card"}
              onClick={() => choose(card.mode)}
            >
              <span className="mode-icon">{card.icon}</span>
              <span className="mode-text">
                <span className="mode-title">{t(card.title)}</span>
                <span className="mode-detail">{t(card.text)}</span>
              </span>
              <RadioMark on={settings.mode === card.mode} />
            </button>
          ))}
        </div>
      </Section>
      {settings.mode === "api" ? <SettingsCloud /> : <SettingsLocal {...modelsApi} />}
      <details
        className="settings-advanced"
        open={shown}
        onToggle={(event) => {
          const open = event.currentTarget.open;
          if (open === shown) return; // the page opened it: not the user's choice to keep
          setAdvanced(open);
          try {
            localStorage.setItem(ADVANCED_KEY, open ? "1" : "0");
          } catch {
            // storage unavailable: it opens closed next time
          }
        }}
      >
        <summary>{t("settings.advanced")}</summary>
        <SettingsSearchModel {...modelsApi} />
        <SettingsSearchModel {...modelsApi} kind="reranker" />
        <SettingsSearchModel {...modelsApi} kind="ocr" />
        {settings.mode === "local" && modelsApi.models?.context && (
          <ContextSetting context={modelsApi.models.context} />
        )}
        {settings.mode === "local" && <ImportModel refresh={modelsApi.refresh} />}
      </details>
    </>
  );
}
