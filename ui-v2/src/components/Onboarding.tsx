import React from "react";
import { ShieldCheck, Sparkles, UploadCloud, FileText, ArrowRight, Globe } from "lucide-react";
import type { Strings } from "../i18n";
import type { AppLanguage, ProviderPreset, Settings } from "../types";

interface Props {
  strings: Strings;
  settings: Settings;
  presets: ProviderPreset[];
  busy: boolean;
  onChangeLanguage: (lang: AppLanguage) => void;
  onSelectAiMode: (mode: "local" | "api", presetId?: string) => void;
  onTrySample: () => void;
  onDropFiles: (files: FileList | File[]) => void;
  onSkipToWorkbench?: () => void;
}

export function Onboarding({
  strings,
  settings,
  presets,
  busy,
  onChangeLanguage,
  onSelectAiMode,
  onTrySample,
  onDropFiles,
  onSkipToWorkbench,
}: Props) {
  const [dragOver, setDragOver] = React.useState(false);
  const [selectedPreset, setSelectedPreset] = React.useState(settings.api_preset || "anthropic");
  const fileInputRef = React.useRef<HTMLInputElement>(null);

  return (
    <div className="onboarding-page">
      <div className="onboarding-card">
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12 }}>
          <div className="brand-mark" style={{ fontSize: 18 }}>
            <span className="brand-dot" style={{ width: 28, height: 28 }}>T</span>
            <span>{strings.appName}</span>
            <span style={{ fontWeight: 400, fontSize: 13, color: "var(--ink-muted)" }}>
              · {strings.tagline}
            </span>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
            <Globe size={15} style={{ color: "var(--ink-muted)" }} aria-hidden="true" />
            <select
              aria-label={strings.languageLabel}
              className="select"
              style={{ width: "auto", padding: "4px 8px", fontSize: 12.5 }}
              value={settings.language}
              onChange={(e) => onChangeLanguage(e.target.value as AppLanguage)}
            >
              <option value="auto">{strings.langAuto}</option>
              <option value="th">{strings.langThai}</option>
              <option value="en">{strings.langEnglish}</option>
            </select>
          </div>
        </div>

        <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
          <h1 style={{ margin: 0, fontSize: 26, letterSpacing: "-0.02em", lineHeight: 1.25 }}>
            {strings.welcomeTitle}
          </h1>
          <p style={{ margin: 0, color: "var(--ink-secondary)", fontSize: 14.5 }}>
            {strings.welcomeSubtitle}
          </p>
        </div>

        <div
          className={`drop-zone ${dragOver ? "dragover" : ""}`}
          onDragOver={(e) => {
            e.preventDefault();
            setDragOver(true);
          }}
          onDragLeave={() => setDragOver(false)}
          onDrop={(e) => {
            e.preventDefault();
            setDragOver(false);
            if (e.dataTransfer.files.length > 0) {
              onDropFiles(e.dataTransfer.files);
            }
          }}
        >
          <UploadCloud size={30} style={{ color: "var(--accent)" }} aria-hidden="true" />
          <div style={{ fontWeight: 600, fontSize: 15 }}>{strings.dropTitle}</div>
          <div style={{ fontSize: 12.5, color: "var(--ink-muted)", maxWidth: 520 }}>
            {strings.dropHint}
          </div>
          <div style={{ display: "flex", gap: 10, flexWrap: "wrap", justifyContent: "center", marginTop: 6 }}>
            <input
              ref={fileInputRef}
              type="file"
              multiple
              style={{ display: "none" }}
              onChange={(e) => {
                if (e.target.files && e.target.files.length > 0) {
                  onDropFiles(e.target.files);
                }
              }}
            />
            <button
              type="button"
              className="btn"
              disabled={busy}
              onClick={() => fileInputRef.current?.click()}
            >
              <FileText size={15} aria-hidden="true" />
              {strings.chooseFiles}
            </button>
            <button
              type="button"
              className="btn btn-primary"
              disabled={busy}
              onClick={onTrySample}
            >
              <Sparkles size={15} aria-hidden="true" />
              {busy ? strings.sampleLoading : strings.trySample}
            </button>
          </div>
        </div>

        <div className="ai-cards-grid" role="radiogroup" aria-label={strings.aiModeLabel}>
          <button
            type="button"
            className={`ai-card ${settings.mode === "local" ? "active" : ""}`}
            onClick={() => onSelectAiMode("local")}
          >
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", width: "100%" }}>
              <span style={{ display: "inline-flex", alignItems: "center", gap: 7, fontWeight: 700 }}>
                <ShieldCheck size={18} style={{ color: "var(--ok-ink)" }} aria-hidden="true" />
                {strings.privateTitle}
              </span>
              <span className="kind-badge">{strings.recommended}</span>
            </div>
            <span style={{ fontSize: 12.5, color: "var(--ink-secondary)", lineHeight: 1.5 }}>
              {strings.privateDesc}
            </span>
          </button>

          <div
            role="button"
            tabIndex={0}
            className={`ai-card ${settings.mode === "api" ? "active" : ""}`}
            onClick={() => onSelectAiMode("api", selectedPreset)}
            onKeyDown={(e) => {
              if (e.key === "Enter" || e.key === " ") {
                e.preventDefault();
                onSelectAiMode("api", selectedPreset);
              }
            }}
          >
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", width: "100%" }}>
              <span style={{ display: "inline-flex", alignItems: "center", gap: 7, fontWeight: 700 }}>
                <Sparkles size={18} style={{ color: "var(--accent)" }} aria-hidden="true" />
                {strings.cloudTitle}
              </span>
            </div>
            <span style={{ fontSize: 12.5, color: "var(--ink-secondary)", lineHeight: 1.5 }}>
              {strings.cloudDesc}
            </span>
            <select
              aria-label={strings.providerLabel}
              className="select"
              style={{ marginTop: 4, fontSize: 12.5 }}
              value={selectedPreset}
              onClick={(e) => e.stopPropagation()}
              onChange={(e) => {
                setSelectedPreset(e.target.value);
                onSelectAiMode("api", e.target.value);
              }}
            >
              {presets.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.label}
                </option>
              ))}
            </select>
          </div>
        </div>

        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
          <span style={{ fontSize: 12, color: "var(--ink-muted)" }}>{strings.smartSetupNote}</span>
          {onSkipToWorkbench && (
            <button type="button" className="btn" onClick={onSkipToWorkbench}>
              {strings.openWorkbench}
              <ArrowRight size={15} aria-hidden="true" />
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
