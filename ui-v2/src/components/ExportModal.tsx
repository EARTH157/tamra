import React from "react";
import { X, Download } from "lucide-react";
import { formatLocation, type Strings } from "../i18n";
import type {
  ExportFormat,
  MessageRecord,
  ResolvedLang,
  Settings,
} from "../types";
import { transport } from "../transport";

interface Props {
  open: boolean;
  strings: Strings;
  lang: ResolvedLang;
  settings: Settings;
  message: MessageRecord | null;
  question: string;
  onClose: () => void;
  onSuccess: (msg: string) => void;
  onError: (err: unknown) => void;
}

export function ExportModal({
  open,
  strings,
  lang,
  settings,
  message,
  question,
  onClose,
  onSuccess,
  onError,
}: Props) {
  const [format, setFormat] = React.useState<ExportFormat>("docx");
  const [paper, setPaper] = React.useState(settings.export_paper || "a4");
  const [orientation, setOrientation] = React.useState(settings.export_orientation || "portrait");
  const [org, setOrg] = React.useState(settings.export_org || "");
  const [note, setNote] = React.useState(settings.export_note || "");
  const [busy, setBusy] = React.useState(false);

  if (!open || !message) return null;

  const handleExport = async () => {
    setBusy(true);
    try {
      const artifact = await transport.exportFile(format, {
        language: lang,
        title: question ? question.slice(0, 80) : "Tamra Research Summary",
        question,
        answer: message.content,
        page: {
          paper,
          orientation,
          margin_mm: settings.export_margin_mm || 20,
          font_pt: settings.export_font_pt || 11,
        },
        header: { org, note },
        sources: message.sources.map((s) => ({
          n: s.n,
          file: s.rel_path,
          label: formatLocation(s.location, lang),
          text: s.text,
        })),
        draft_verdicts: [],
      });
      const url = URL.createObjectURL(artifact.blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = artifact.filename;
      document.body.appendChild(a);
      a.click();
      a.remove();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
      onSuccess(`${strings.exported}: ${artifact.filename}`);
      onClose();
    } catch (err) {
      onError(err);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true" aria-label={strings.exportTitle} onClick={onClose}>
      <div className="modal-panel" style={{ maxWidth: 480 }} onClick={(e) => e.stopPropagation()}>
        <div className="modal-head">
          <span>{strings.exportTitle}</span>
          <button type="button" className="btn btn-ghost btn-sm" aria-label={strings.closeBtn} onClick={onClose}>
            <X size={16} aria-hidden="true" />
          </button>
        </div>
        <div className="modal-body">
          <div className="field">
            <label htmlFor="export-format">{strings.formatLabel}</label>
            <select
              id="export-format"
              className="select"
              value={format}
              onChange={(e) => setFormat(e.target.value as ExportFormat)}
            >
              <option value="docx">Word (.docx)</option>
              <option value="pdf">PDF (.pdf)</option>
              <option value="typst">Typst Source (.typ)</option>
              <option value="markdown">Markdown (.md)</option>
            </select>
          </div>
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
            <div className="field">
              <label htmlFor="export-paper">{strings.paperLabel}</label>
              <select
                id="export-paper"
                className="select"
                value={paper}
                onChange={(e) => setPaper(e.target.value)}
              >
                <option value="a4">A4</option>
                <option value="letter">Letter</option>
              </select>
            </div>
            <div className="field">
              <label htmlFor="export-orientation">{strings.orientationLabel}</label>
              <select
                id="export-orientation"
                className="select"
                value={orientation}
                onChange={(e) => setOrientation(e.target.value)}
              >
                <option value="portrait">Portrait</option>
                <option value="landscape">Landscape</option>
              </select>
            </div>
          </div>
          <div className="field">
            <label htmlFor="export-org">{strings.orgHeaderLabel}</label>
            <input
              id="export-org"
              className="input"
              value={org}
              onChange={(e) => setOrg(e.target.value)}
            />
          </div>
          <div className="field">
            <label htmlFor="export-note">{strings.noteLabel}</label>
            <input
              id="export-note"
              className="input"
              value={note}
              onChange={(e) => setNote(e.target.value)}
            />
          </div>
        </div>
        <div className="modal-foot">
          <button type="button" className="btn" onClick={onClose}>
            {strings.cancelBtn}
          </button>
          <button type="button" className="btn btn-primary" disabled={busy} onClick={() => void handleExport()}>
            <Download size={14} aria-hidden="true" />
            {strings.downloadBtn}
          </button>
        </div>
      </div>
    </div>
  );
}
