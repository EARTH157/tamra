import React from "react";
import { X, RefreshCw, KeyRound, Palette, Plug } from "lucide-react";
import type { Strings } from "../i18n";
import type {
  AppLanguage,
  AppTheme,
  ProviderPreset,
  Settings,
  SettingsPatch,
} from "../types";
import { transport } from "../transport";

interface Props {
  open: boolean;
  strings: Strings;
  settings: Settings;
  presets: ProviderPreset[];
  onClose: () => void;
  onSaveSettings: (patch: SettingsPatch) => Promise<void>;
}

type SettingsTab = "ai" | "appearance" | "integrations";

export function SettingsModal({
  open,
  strings,
  settings,
  presets,
  onClose,
  onSaveSettings,
}: Props) {
  const [tab, setTab] = React.useState<SettingsTab>("ai");
  const [keyInput, setKeyInput] = React.useState("");
  const [keyConfigured, setKeyConfigured] = React.useState(false);
  const [diagnostics, setDiagnostics] = React.useState<Record<string, unknown> | null>(null);

  const activePreset = presets.find((p) => p.id === settings.api_preset) ?? presets[0];

  React.useEffect(() => {
    if (!open) return;
    let alive = true;
    void transport
      .getSecretStatus(settings.api_preset)
      .then((ok) => {
        if (alive) setKeyConfigured(ok);
      })
      .catch(() => {});
    if (tab === "integrations") {
      void transport
        .getDiagnostics()
        .then((d) => {
          if (alive) setDiagnostics(d);
        })
        .catch(() => {});
    }
    return () => {
      alive = false;
    };
  }, [open, settings.api_preset, tab]);

  if (!open) return null;

  const handleSaveKey = async () => {
    if (!keyInput.trim()) return;
    await transport.setSecret(settings.api_preset, keyInput.trim());
    setKeyInput("");
    setKeyConfigured(true);
  };

  const handleDeleteKey = async () => {
    await transport.deleteSecret(settings.api_preset);
    setKeyConfigured(false);
  };

  const refreshDiag = () => {
    void transport.getDiagnostics().then(setDiagnostics).catch(() => {});
  };

  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true" aria-label={strings.settingsTitle} onClick={onClose}>
      <div className="modal-panel" style={{ maxWidth: 680 }} onClick={(e) => e.stopPropagation()}>
        <div className="modal-head">
          <span>{strings.settingsTitle}</span>
          <button type="button" className="btn btn-ghost btn-sm" aria-label={strings.closeBtn} onClick={onClose}>
            <X size={16} aria-hidden="true" />
          </button>
        </div>

        <div style={{ display: "flex", gap: 6, padding: "10px 18px", borderBottom: "1px solid var(--border-hairline)", background: "var(--bg-stage)" }}>
          <button
            type="button"
            className={`mode-tab ${tab === "ai" ? "active" : ""}`}
            onClick={() => setTab("ai")}
          >
            <KeyRound size={14} aria-hidden="true" />
            {strings.tabAi}
          </button>
          <button
            type="button"
            className={`mode-tab ${tab === "appearance" ? "active" : ""}`}
            onClick={() => setTab("appearance")}
          >
            <Palette size={14} aria-hidden="true" />
            {strings.tabAppearance}
          </button>
          <button
            type="button"
            className={`mode-tab ${tab === "integrations" ? "active" : ""}`}
            onClick={() => setTab("integrations")}
          >
            <Plug size={14} aria-hidden="true" />
            {strings.tabIntegrations}
          </button>
        </div>

        <div className="modal-body">
          {tab === "ai" && (
            <>
              <div className="field">
                <label htmlFor="ai-mode-select">{strings.aiModeLabel}</label>
                <select
                  id="ai-mode-select"
                  className="select"
                  value={settings.mode}
                  onChange={(e) => void onSaveSettings({ mode: e.target.value as "local" | "api" })}
                >
                  <option value="local">{strings.privateTitle}</option>
                  <option value="api">{strings.cloudTitle}</option>
                </select>
              </div>

              {settings.mode === "api" && (
                <>
                  <div className="field">
                    <label htmlFor="preset-select">{strings.providerLabel}</label>
                    <select
                      id="preset-select"
                      className="select"
                      value={settings.api_preset}
                      onChange={(e) => {
                        const p = presets.find((x) => x.id === e.target.value);
                        if (!p) return;
                        const rec = p.models.find((m) => m.recommended) ?? p.models[0];
                        void onSaveSettings({
                          api_preset: p.id,
                          api_provider: p.kind,
                          api_base_url: p.base_url,
                          api_model: rec.id,
                        });
                      }}
                    >
                      {presets.map((p) => (
                        <option key={p.id} value={p.id}>
                          {p.label}
                        </option>
                      ))}
                    </select>
                  </div>

                  {activePreset && (
                    <div className="field">
                      <label htmlFor="model-select">{strings.modelLabel}</label>
                      <select
                        id="model-select"
                        className="select"
                        value={settings.api_model}
                        onChange={(e) => void onSaveSettings({ api_model: e.target.value })}
                      >
                        {activePreset.models.map((m) => (
                          <option key={m.id} value={m.id}>
                            {m.label}
                          </option>
                        ))}
                      </select>
                    </div>
                  )}

                  {activePreset?.requires_api_key && (
                    <div className="field">
                      <label htmlFor="api-key-input">
                        {strings.apiKeyLabel} ·{" "}
                        <span style={{ color: keyConfigured ? "var(--ok-ink)" : "var(--warn-ink)" }}>
                          {keyConfigured ? strings.apiKeySaved : strings.apiKeyMissing}
                        </span>
                      </label>
                      <div style={{ display: "flex", gap: 8 }}>
                        <input
                          id="api-key-input"
                          type="password"
                          className="input mono"
                          placeholder="sk-..."
                          value={keyInput}
                          onChange={(e) => setKeyInput(e.target.value)}
                        />
                        <button type="button" className="btn btn-primary" onClick={() => void handleSaveKey()}>
                          {strings.saveKey}
                        </button>
                        {keyConfigured && (
                          <button type="button" className="btn btn-danger" onClick={() => void handleDeleteKey()}>
                            {strings.removeKey}
                          </button>
                        )}
                      </div>
                    </div>
                  )}
                </>
              )}
            </>
          )}

          {tab === "appearance" && (
            <>
              <div className="field">
                <label htmlFor="theme-select">{strings.themeLabel}</label>
                <select
                  id="theme-select"
                  className="select"
                  value={settings.theme}
                  onChange={(e) => void onSaveSettings({ theme: e.target.value as AppTheme })}
                >
                  <option value="studio_light">{strings.themeLight}</option>
                  <option value="studio_dark">{strings.themeDark}</option>
                  <option value="warm_paper">{strings.themeWarm}</option>
                </select>
              </div>
              <div className="field">
                <label htmlFor="lang-select">{strings.languageLabel}</label>
                <select
                  id="lang-select"
                  className="select"
                  value={settings.language}
                  onChange={(e) => void onSaveSettings({ language: e.target.value as AppLanguage })}
                >
                  <option value="auto">{strings.langAuto}</option>
                  <option value="th">{strings.langThai}</option>
                  <option value="en">{strings.langEnglish}</option>
                </select>
              </div>
              <div className="field">
                <label htmlFor="accent-select">{strings.accentLabel}</label>
                <select
                  id="accent-select"
                  className="select"
                  value={settings.accent}
                  onChange={(e) => void onSaveSettings({ accent: e.target.value })}
                >
                  <option value="indigo">Indigo Slate</option>
                  <option value="rust">Rust</option>
                  <option value="green">Forest Green</option>
                  <option value="blue">Cobalt Blue</option>
                  <option value="purple">Plum</option>
                  <option value="slate">Slate</option>
                </select>
              </div>
              <div className="field">
                <label htmlFor="text-size-select">{strings.textSizeLabel}</label>
                <select
                  id="text-size-select"
                  className="select"
                  value={settings.text_size}
                  onChange={(e) => void onSaveSettings({ text_size: e.target.value })}
                >
                  <option value="small">Small</option>
                  <option value="default">Default</option>
                  <option value="large">Large</option>
                </select>
              </div>
            </>
          )}

          {tab === "integrations" && (
            <>
              <label style={{ display: "flex", alignItems: "flex-start", gap: 10, cursor: "pointer" }}>
                <input
                  type="checkbox"
                  checked={settings.mcp_enabled}
                  onChange={(e) => void onSaveSettings({ mcp_enabled: e.target.checked })}
                />
                <span>
                  <strong>{strings.mcpLabel}</strong>
                  <br />
                  <span style={{ fontSize: 12.5, color: "var(--ink-muted)" }}>{strings.mcpDesc}</span>
                </span>
              </label>

              <div className="field">
                <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
                  <label>{strings.diagnosticsTitle}</label>
                  <button type="button" className="btn btn-sm" onClick={refreshDiag}>
                    <RefreshCw size={12} aria-hidden="true" />
                    {strings.refreshDiagnostics}
                  </button>
                </div>
                <pre
                  className="mono"
                  style={{
                    margin: 0,
                    padding: 12,
                    borderRadius: 8,
                    background: "var(--bg-stage)",
                    border: "1px solid var(--border-hairline)",
                    fontSize: 11.5,
                    maxHeight: 220,
                    overflow: "auto",
                  }}
                >
                  {diagnostics ? JSON.stringify(diagnostics, null, 2) : "—"}
                </pre>
              </div>
            </>
          )}
        </div>

        <div className="modal-foot">
          <button type="button" className="btn btn-primary" onClick={onClose}>
            {strings.closeBtn}
          </button>
        </div>
      </div>
    </div>
  );
}
