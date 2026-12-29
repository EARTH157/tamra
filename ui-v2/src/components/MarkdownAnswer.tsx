import React from "react";
import katex from "katex";
import type { ResolvedLang, SourceRecord } from "../types";
import { formatLocation } from "../i18n";

interface Props {
  text: string;
  sources: SourceRecord[];
  lang: ResolvedLang;
  activeSourceN?: number | null;
  onSelectSource?: (src: SourceRecord) => void;
}

function renderKatex(tex: string, displayMode: boolean, key: string): React.ReactNode {
  try {
    const html = katex.renderToString(tex, {
      displayMode,
      throwOnError: false,
      strict: "ignore",
    });
    return displayMode ? (
      <div key={key} dangerouslySetInnerHTML={{ __html: html }} style={{ margin: "10px 0", overflowX: "auto" }} />
    ) : (
      <span key={key} dangerouslySetInnerHTML={{ __html: html }} />
    );
  } catch {
    return <code key={key}>{tex}</code>;
  }
}

export function MarkdownAnswer({ text, sources, lang, activeSourceN, onSelectSource }: Props) {
  const sourceMap = React.useMemo(() => {
    const map = new Map<number, SourceRecord>();
    for (const s of sources) map.set(s.n, s);
    return map;
  }, [sources]);

  const renderInline = (line: string, keyPrefix: string): React.ReactNode[] => {
    const nodes: React.ReactNode[] = [];
    // Tokenize inline math, code, bold, italic, and [n] citations in a single safe pass (no raw HTML injection).
    const regex = /(\$\$[\s\S]+?\$\$|\$[^$\n]+?\$|`[^`]+`|\*\*[^*]+\*\*|\*[^*\n]+\*|\[\d+\])/g;
    let last = 0;
    let idx = 0;
    for (const match of line.matchAll(regex)) {
      const start = match.index ?? 0;
      if (start > last) {
        nodes.push(line.slice(last, start));
      }
      const token = match[0];
      const key = `${keyPrefix}-${idx++}`;
      if (token.startsWith("$$") && token.endsWith("$$")) {
        nodes.push(renderKatex(token.slice(2, -2).trim(), true, key));
      } else if (token.startsWith("$") && token.endsWith("$")) {
        nodes.push(renderKatex(token.slice(1, -1).trim(), false, key));
      } else if (token.startsWith("`") && token.endsWith("`")) {
        nodes.push(<code key={key}>{token.slice(1, -1)}</code>);
      } else if (token.startsWith("**") && token.endsWith("**")) {
        nodes.push(<strong key={key}>{renderInline(token.slice(2, -2), key)}</strong>);
      } else if (token.startsWith("*") && token.endsWith("*")) {
        nodes.push(<em key={key}>{token.slice(1, -1)}</em>);
      } else if (/^\[\d+\]$/.test(token)) {
        const n = Number(token.slice(1, -1));
        const src = sourceMap.get(n);
        if (src) {
          const loc = formatLocation(src.location, lang);
          nodes.push(
            <button
              key={key}
              type="button"
              className={`cite-pill ${activeSourceN === n ? "active" : ""}`}
              title={`${src.rel_path}${loc ? ` · ${loc}` : ""}\n${src.text.slice(0, 140)}`}
              aria-label={`Source ${n}: ${src.rel_path}`}
              onClick={() => onSelectSource?.(src)}
            >
              [{n}]
            </button>,
          );
        } else {
          nodes.push(<span key={key}>{token}</span>);
        }
      }
      last = start + token.length;
    }
    if (last < line.length) nodes.push(line.slice(last));
    return nodes;
  };

  const blocks = React.useMemo(() => {
    const lines = text.replace(/\r\n/g, "\n").split("\n");
    const out: React.ReactNode[] = [];
    let i = 0;
    let b = 0;

    while (i < lines.length) {
      const line = lines[i];
      const trimmed = line.trim();

      if (!trimmed) {
        i += 1;
        continue;
      }

      // Fenced code block
      if (trimmed.startsWith("```")) {
        const langTag = trimmed.slice(3).trim();
        const codeLines: string[] = [];
        i += 1;
        while (i < lines.length && !lines[i].trim().startsWith("```")) {
          codeLines.push(lines[i]);
          i += 1;
        }
        i += 1;
        out.push(
          <pre key={`b-${b++}`} data-lang={langTag || undefined}>
            <code>{codeLines.join("\n")}</code>
          </pre>,
        );
        continue;
      }

      // Display math block
      if (trimmed.startsWith("$$")) {
        if (trimmed.endsWith("$$") && trimmed.length > 4) {
          out.push(renderKatex(trimmed.slice(2, -2).trim(), true, `b-${b++}`));
          i += 1;
          continue;
        }
        const texLines: string[] = [trimmed.slice(2)];
        i += 1;
        while (i < lines.length && !lines[i].trim().endsWith("$$")) {
          texLines.push(lines[i]);
          i += 1;
        }
        if (i < lines.length) {
          texLines.push(lines[i].trim().slice(0, -2));
          i += 1;
        }
        out.push(renderKatex(texLines.join("\n").trim(), true, `b-${b++}`));
        continue;
      }

      // Headings
      const hMatch = trimmed.match(/^(#{1,4})\s+(.+)$/);
      if (hMatch) {
        const level = hMatch[1].length;
        const body = renderInline(hMatch[2], `h-${b}`);
        const key = `b-${b++}`;
        if (level === 1) out.push(<h1 key={key}>{body}</h1>);
        else if (level === 2) out.push(<h2 key={key}>{body}</h2>);
        else if (level === 3) out.push(<h3 key={key}>{body}</h3>);
        else out.push(<h4 key={key}>{body}</h4>);
        i += 1;
        continue;
      }

      // GFM Table
      if (
        trimmed.includes("|") &&
        i + 1 < lines.length &&
        /^\|?[\s:|-]+\|[\s:|-]*$/.test(lines[i + 1].trim())
      ) {
        const parseRow = (r: string) =>
          r
            .trim()
            .replace(/^\|/, "")
            .replace(/\|$/, "")
            .split("|")
            .map((cell) => cell.trim());
        const headers = parseRow(trimmed);
        i += 2;
        const rows: string[][] = [];
        while (i < lines.length && lines[i].trim().includes("|")) {
          rows.push(parseRow(lines[i]));
          i += 1;
        }
        const key = `b-${b++}`;
        out.push(
          <table key={key}>
            <thead>
              <tr>
                {headers.map((h, hi) => (
                  <th key={`${key}-th-${hi}`}>{renderInline(h, `${key}-th-${hi}`)}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {rows.map((row, ri) => (
                <tr key={`${key}-tr-${ri}`}>
                  {headers.map((_, ci) => (
                    <td key={`${key}-td-${ri}-${ci}`}>
                      {renderInline(row[ci] ?? "", `${key}-td-${ri}-${ci}`)}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>,
        );
        continue;
      }

      // Unordered list
      if (/^[-*]\s+/.test(trimmed)) {
        const items: string[] = [];
        while (i < lines.length && /^[-*]\s+/.test(lines[i].trim())) {
          items.push(lines[i].trim().replace(/^[-*]\s+/, ""));
          i += 1;
        }
        const key = `b-${b++}`;
        out.push(
          <ul key={key}>
            {items.map((item, idx) => (
              <li key={`${key}-li-${idx}`}>{renderInline(item, `${key}-li-${idx}`)}</li>
            ))}
          </ul>,
        );
        continue;
      }

      // Ordered list
      if (/^\d+\.\s+/.test(trimmed)) {
        const items: string[] = [];
        while (i < lines.length && /^\d+\.\s+/.test(lines[i].trim())) {
          items.push(lines[i].trim().replace(/^\d+\.\s+/, ""));
          i += 1;
        }
        const key = `b-${b++}`;
        out.push(
          <ol key={key}>
            {items.map((item, idx) => (
              <li key={`${key}-li-${idx}`}>{renderInline(item, `${key}-li-${idx}`)}</li>
            ))}
          </ol>,
        );
        continue;
      }

      // Paragraph (join contiguous plain lines)
      const pLines: string[] = [];
      while (
        i < lines.length &&
        lines[i].trim() &&
        !lines[i].trim().startsWith("#") &&
        !lines[i].trim().startsWith("```") &&
        !lines[i].trim().startsWith("$$") &&
        !/^[-*]\s+/.test(lines[i].trim()) &&
        !/^\d+\.\s+/.test(lines[i].trim())
      ) {
        pLines.push(lines[i].trim());
        i += 1;
      }
      const key = `b-${b++}`;
      out.push(<p key={key}>{renderInline(pLines.join(" "), key)}</p>);
    }

    return out;
  }, [text, sourceMap, lang, activeSourceN]);

  return <div className="md-answer">{blocks}</div>;
}
