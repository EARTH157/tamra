import React from "react";
import {
  Sparkles,
  GitCompare,
  FileCheck2,
  Map as MapIcon,
  ShieldCheck,
  AlertTriangle,
  Send,
  Search as SearchIcon,
  Highlighter,
  Download,
  PanelLeft,
  PanelRight,
  CheckCircle2,
  FileText,
} from "lucide-react";
import type { Strings } from "../i18n";
import type {
  CenterMode,
  CompareResult,
  DraftCheckResult,
  FileRecord,
  MessageRecord,
  ResolvedLang,
  SourceRecord,
  StaleSource,
} from "../types";
import { MarkdownAnswer } from "./MarkdownAnswer";

interface Props {
  strings: Strings;
  lang: ResolvedLang;
  mode: CenterMode;
  onChangeMode: (m: CenterMode) => void;
  messages: MessageRecord[];
  streamingText: string;
  streamingThinking: string;
  streamingSources: SourceRecord[];
  isStreaming: boolean;
  staleSources: StaleSource[];
  activeSourceN: number | null;
  files: FileRecord[];
  checkedFileIds: number[];
  compareResult: CompareResult | null;
  draftResult: DraftCheckResult | null;
  busyVerify: boolean;
  onSendQuestion: (question: string, askMode: "answer" | "search", think: boolean) => void;
  onSelectSource: (src: SourceRecord) => void;
  onVerifySelection: (messageId: number, selection: string) => void;
  onSaveHighlight: (messageId: number, text: string) => void;
  onOpenExport: (msg: MessageRecord) => void;
  onReindex: () => void;
  onRunCompare: (topic: string) => void;
  onRunDraftCheck: (draft: string) => void;
  onPreviewFile: (file: FileRecord) => void;
  onOpenCommandPalette: () => void;
  onToggleSidebar: () => void;
  onToggleInspector: () => void;
}

export function CenterCanvas({
  strings,
  lang,
  mode,
  onChangeMode,
  messages,
  streamingText,
  streamingThinking,
  streamingSources,
  isStreaming,
  staleSources,
  activeSourceN,
  files,
  checkedFileIds,
  compareResult,
  draftResult,
  busyVerify,
  onSendQuestion,
  onSelectSource,
  onVerifySelection,
  onSaveHighlight,
  onOpenExport,
  onReindex,
  onRunCompare,
  onRunDraftCheck,
  onPreviewFile,
  onOpenCommandPalette,
  onToggleSidebar,
  onToggleInspector,
}: Props) {
  const [question, setQuestion] = React.useState("");
  const [askMode, setAskMode] = React.useState<"answer" | "search">("answer");
  const [think, setThink] = React.useState(false);
  const [topic, setTopic] = React.useState("");
  const [draftText, setDraftText] = React.useState("");
  const bottomRef = React.useRef<HTMLDivElement>(null);

  React.useEffect(() => {
    bottomRef.current?.scrollIntoView({ behavior: "smooth", block: "end" });
  }, [messages.length, streamingText]);

  const submitQuestion = () => {
    const q = question.trim();
    if (!q || isStreaming) return;
    onSendQuestion(q, askMode, think);
    setQuestion("");
  };

  const getVerdictLabel = (v: string) => {
    if (v === "supported") return strings.verdictSupported;
    if (v === "partial") return strings.verdictPartial;
    if (v === "contradicted") return strings.verdictContradicted;
    return strings.verdictNotInSources;
  };

  const handleSelectionAction = (messageId: number, action: "verify" | "highlight") => {
    const selected = window.getSelection()?.toString().trim() ?? "";
    if (!selected) return;
    if (action === "verify") onVerifySelection(messageId, selected);
    else onSaveHighlight(messageId, selected);
  };

  const activeFiles =
    checkedFileIds.length === 0 ? files : files.filter((f) => checkedFileIds.includes(f.id));

  return (
    <main className="center-canvas">
      <header className="center-topbar">
        <div style={{ display: "flex", alignItems: "center", gap: 6, minWidth: 0 }}>
          <button
            type="button"
            className="btn btn-ghost btn-sm"
            aria-label={strings.showSidebar}
            title={strings.showSidebar}
            onClick={onToggleSidebar}
          >
            <PanelLeft size={16} aria-hidden="true" />
          </button>
          <div className="mode-tabs" role="tablist" aria-label="Workbench modes">
            <button
              type="button"
              role="tab"
              aria-selected={mode === "synthesis"}
              className={`mode-tab ${mode === "synthesis" ? "active" : ""}`}
              onClick={() => onChangeMode("synthesis")}
            >
              <Sparkles size={14} aria-hidden="true" />
              {strings.modeSynthesis}
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={mode === "compare"}
              className={`mode-tab ${mode === "compare" ? "active" : ""}`}
              onClick={() => onChangeMode("compare")}
            >
              <GitCompare size={14} aria-hidden="true" />
              {strings.modeCompare}
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={mode === "draft"}
              className={`mode-tab ${mode === "draft" ? "active" : ""}`}
              onClick={() => onChangeMode("draft")}
            >
              <FileCheck2 size={14} aria-hidden="true" />
              {strings.modeDraft}
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={mode === "map"}
              className={`mode-tab ${mode === "map" ? "active" : ""}`}
              onClick={() => onChangeMode("map")}
            >
              <MapIcon size={14} aria-hidden="true" />
              {strings.modeMap}
            </button>
          </div>
        </div>

        <div className="topbar-actions">
          <button
            type="button"
            className="btn btn-sm"
            onClick={onOpenCommandPalette}
            aria-label={strings.paletteTitle}
          >
            <SearchIcon size={13} aria-hidden="true" />
            <span className="mono" style={{ fontSize: 11 }}>⌘K</span>
          </button>
          <button
            type="button"
            className="btn btn-ghost btn-sm"
            aria-label={strings.showInspector}
            title={strings.showInspector}
            onClick={onToggleInspector}
          >
            <PanelRight size={16} aria-hidden="true" />
          </button>
        </div>
      </header>

      <div className="center-body">
        <div className="center-content">
          {staleSources.length > 0 && mode === "synthesis" && (
            <div className="stale-banner" role="alert">
              <span style={{ display: "inline-flex", alignItems: "center", gap: 8 }}>
                <AlertTriangle size={16} aria-hidden="true" />
                {strings.staleBanner(staleSources.length)}
              </span>
              <button type="button" className="btn btn-sm" onClick={onReindex}>
                {strings.recheckNow}
              </button>
            </div>
          )}

          {mode === "synthesis" && (
            <>
              {messages.length === 0 && !isStreaming ? (
                <div
                  style={{
                    padding: "48px 20px",
                    textAlign: "center",
                    display: "flex",
                    flexDirection: "column",
                    alignItems: "center",
                    gap: 10,
                  }}
                >
                  <ShieldCheck size={32} style={{ color: "var(--accent)" }} aria-hidden="true" />
                  <h2 style={{ margin: 0, fontSize: 20 }}>{strings.emptySynthesisTitle}</h2>
                  <p style={{ margin: 0, maxWidth: 460, color: "var(--ink-secondary)" }}>
                    {strings.emptySynthesisHint}
                  </p>
                </div>
              ) : (
                messages.map((msg) => (
                  <article
                    key={msg.id}
                    className={`message-card ${msg.role === "user" ? "user" : ""}`}
                  >
                    <div className="message-header">
                      <span style={{ fontWeight: 600, color: "var(--ink-primary)" }}>
                        {msg.role === "user" ? (lang === "th" ? "คุณ" : "You") : "Tamra"}
                      </span>
                      {msg.role === "assistant" && msg.sources.length > 0 && (
                        <span className="verified-badge">
                          <CheckCircle2 size={12} aria-hidden="true" />
                          {strings.verifiedAgainst(msg.sources.length)}
                        </span>
                      )}
                    </div>

                    {msg.thinking && (
                      <details className="thinking-box">
                        <summary>{strings.thinkingLabel}</summary>
                        <div style={{ whiteSpace: "pre-wrap", marginTop: 6 }}>{msg.thinking}</div>
                      </details>
                    )}

                    <MarkdownAnswer
                      text={msg.content}
                      sources={msg.sources}
                      lang={lang}
                      activeSourceN={activeSourceN}
                      onSelectSource={onSelectSource}
                    />

                    {msg.role === "assistant" && (
                      <div className="msg-actions">
                        <button
                          type="button"
                          className="btn btn-sm"
                          onClick={() => handleSelectionAction(msg.id, "verify")}
                        >
                          <ShieldCheck size={13} aria-hidden="true" />
                          {strings.verifySelection}
                        </button>
                        <button
                          type="button"
                          className="btn btn-sm"
                          onClick={() => handleSelectionAction(msg.id, "highlight")}
                        >
                          <Highlighter size={13} aria-hidden="true" />
                          {strings.saveHighlight}
                        </button>
                        <button
                          type="button"
                          className="btn btn-sm"
                          onClick={() => onOpenExport(msg)}
                        >
                          <Download size={13} aria-hidden="true" />
                          {strings.exportAnswer}
                        </button>
                      </div>
                    )}
                  </article>
                ))
              )}

              {isStreaming && (
                <article className="message-card">
                  <div className="message-header">
                    <span style={{ fontWeight: 600 }}>Tamra</span>
                    {streamingSources.length > 0 && (
                      <span className="verified-badge">
                        <CheckCircle2 size={12} aria-hidden="true" />
                        {strings.verifiedAgainst(streamingSources.length)}
                      </span>
                    )}
                  </div>
                  {streamingThinking && (
                    <details className="thinking-box" open>
                      <summary>{strings.thinkingLabel}</summary>
                      <div style={{ whiteSpace: "pre-wrap", marginTop: 6 }}>{streamingThinking}</div>
                    </details>
                  )}
                  <MarkdownAnswer
                    text={streamingText || "…"}
                    sources={streamingSources}
                    lang={lang}
                    activeSourceN={activeSourceN}
                    onSelectSource={onSelectSource}
                  />
                </article>
              )}
              <div ref={bottomRef} />
            </>
          )}

          {mode === "compare" && (
            <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
              <h2 style={{ margin: 0, fontSize: 18 }}>{strings.compareTitle}</h2>
              <div style={{ display: "flex", gap: 8 }}>
                <input
                  className="input"
                  placeholder={strings.compareTopicPlaceholder}
                  value={topic}
                  onChange={(e) => setTopic(e.target.value)}
                />
                <button
                  type="button"
                  className="btn btn-primary"
                  disabled={busyVerify}
                  onClick={() => onRunCompare(topic)}
                >
                  <GitCompare size={15} aria-hidden="true" />
                  {strings.runCompare}
                </button>
              </div>
              {compareResult && compareResult.contradictions.length === 0 && (
                <div className="message-card">{strings.noContradictions}</div>
              )}
              {compareResult?.contradictions.map((c, idx) => (
                <div key={idx} className="message-card">
                  <div className="message-header">
                    <strong style={{ color: "var(--ink-primary)" }}>{c.topic}</strong>
                    <span className={`verdict-pill ${c.severity === "high" ? "contradicted" : "partial"}`}>
                      {strings.severity}: {c.severity}
                    </span>
                  </div>
                  <div style={{ display: "grid", gridTemplateColumns: "repeat(2, minmax(0, 1fr))", gap: 10 }}>
                    <div style={{ padding: 10, borderRadius: 8, background: "var(--bg-stage)", border: "1px solid var(--border-hairline)" }}>
                      <div style={{ fontSize: 11.5, color: "var(--ink-muted)", marginBottom: 4 }}>
                        Source [{c.source_a}]
                      </div>
                      <div>{c.claim_a}</div>
                    </div>
                    <div style={{ padding: 10, borderRadius: 8, background: "var(--bg-stage)", border: "1px solid var(--border-hairline)" }}>
                      <div style={{ fontSize: 11.5, color: "var(--ink-muted)", marginBottom: 4 }}>
                        Source [{c.source_b}]
                      </div>
                      <div>{c.claim_b}</div>
                    </div>
                  </div>
                  <div style={{ fontSize: 13, color: "var(--ink-secondary)" }}>{c.explanation}</div>
                </div>
              ))}
            </div>
          )}

          {mode === "draft" && (
            <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
              <h2 style={{ margin: 0, fontSize: 18 }}>{strings.draftTitle}</h2>
              <textarea
                className="textarea"
                rows={6}
                placeholder={strings.draftPlaceholder}
                value={draftText}
                onChange={(e) => setDraftText(e.target.value)}
              />
              <div>
                <button
                  type="button"
                  className="btn btn-primary"
                  disabled={busyVerify || !draftText.trim()}
                  onClick={() => onRunDraftCheck(draftText)}
                >
                  <FileCheck2 size={15} aria-hidden="true" />
                  {strings.checkDraftBtn}
                </button>
              </div>
              {draftResult?.verdicts.map((v, idx) => (
                <div key={idx} className="message-card">
                  <div className="message-header">
                    <span className={`verdict-pill ${v.verdict}`}>{getVerdictLabel(v.verdict)}</span>
                    <div style={{ display: "flex", gap: 4 }}>
                      {v.cited_sources.map((n) => {
                        const src = draftResult.sources.find((s) => s.n === n);
                        return src ? (
                          <button
                            key={n}
                            type="button"
                            className="cite-pill"
                            onClick={() => onSelectSource(src)}
                          >
                            [{n}]
                          </button>
                        ) : null;
                      })}
                    </div>
                  </div>
                  <div style={{ fontWeight: 500 }}>{v.sentence}</div>
                  {v.explanation && (
                    <div style={{ fontSize: 13, color: "var(--ink-secondary)" }}>{v.explanation}</div>
                  )}
                  {v.number_warnings.length > 0 && (
                    <div className="num-warning">
                      ⚠ {strings.numberMismatchLabel}: {v.number_warnings.join(", ")}
                    </div>
                  )}
                </div>
              ))}
            </div>
          )}

          {mode === "map" && (
            <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
              <h2 style={{ margin: 0, fontSize: 18 }}>
                {strings.modeMap} ({activeFiles.length})
              </h2>
              <div className="source-map-grid">
                {activeFiles.map((f) => (
                  <button
                    key={f.id}
                    type="button"
                    className="source-map-card"
                    onClick={() => onPreviewFile(f)}
                  >
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", width: "100%" }}>
                      <FileText size={16} style={{ color: "var(--accent)" }} aria-hidden="true" />
                      <span className="kind-badge">{f.file_kind}</span>
                    </div>
                    <strong style={{ fontSize: 13, overflowWrap: "anywhere" }}>{f.rel_path}</strong>
                    <span style={{ fontSize: 11.5, color: "var(--ink-muted)" }}>
                      {f.status} · {(f.size / 1024).toFixed(1)} KB
                    </span>
                  </button>
                ))}
              </div>
            </div>
          )}
        </div>
      </div>

      {mode === "synthesis" && (
        <div className="composer-wrap">
          <div className="composer-box">
            <textarea
              className="composer-textarea"
              placeholder={strings.askPlaceholder}
              value={question}
              onChange={(e) => setQuestion(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.shiftKey) {
                  e.preventDefault();
                  submitQuestion();
                }
              }}
            />
            <div className="composer-toolbar">
              <div className="composer-left">
                <select
                  aria-label="Query mode"
                  className="select"
                  style={{ width: "auto", padding: "3px 8px", fontSize: 12 }}
                  value={askMode}
                  onChange={(e) => setAskMode(e.target.value as "answer" | "search")}
                >
                  <option value="answer">{strings.answerMode}</option>
                  <option value="search">{strings.searchOnlyMode}</option>
                </select>
                {askMode === "answer" && (
                  <label style={{ display: "inline-flex", alignItems: "center", gap: 5, cursor: "pointer" }}>
                    <input
                      type="checkbox"
                      checked={think}
                      onChange={(e) => setThink(e.target.checked)}
                    />
                    <span>{strings.deepReasoning}</span>
                  </label>
                )}
              </div>
              <button
                type="button"
                className="btn btn-primary btn-sm"
                disabled={isStreaming || !question.trim()}
                onClick={submitQuestion}
              >
                <Send size={13} aria-hidden="true" />
                {strings.send}
              </button>
            </div>
          </div>
        </div>
      )}
    </main>
  );
}
