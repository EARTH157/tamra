import fs from "node:fs";
import path from "node:path";
import { act } from "react";
import { createRoot } from "react-dom/client";
import { describe, expect, it, vi, beforeEach, afterEach } from "vitest";
import { ERROR_MESSAGES, getStrings } from "./i18n";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { MarkdownAnswer } from "./components/MarkdownAnswer";
import { App } from "./App";
import type { ErrorCode } from "./types";

(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;

function parseCssThemeVars(css: string, selector: string): Record<string, string> {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const match = css.match(new RegExp(`${escaped}\\s*\\{([^}]+)\\}`));
  if (!match) throw new Error(`Theme block not found for ${selector}`);
  const vars: Record<string, string> = {};
  for (const line of match[1].split(";")) {
    const [k, v] = line.split(":");
    if (k && v && k.trim().startsWith("--")) {
      vars[k.trim()] = v.trim();
    }
  }
  return vars;
}

function hexToRgb(hex: string): [number, number, number] {
  const h = hex.replace("#", "").trim();
  const full = h.length === 3 ? h.split("").map((c) => c + c).join("") : h;
  const num = parseInt(full, 16);
  return [(num >> 16) & 255, (num >> 8) & 255, num & 255];
}

function luminance(hex: string): number {
  const [r, g, b] = hexToRgb(hex).map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrastRatio(fg: string, bg: string): number {
  const l1 = luminance(fg);
  const l2 = luminance(bg);
  return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
}

describe("Precision Studio Design System (styles.css)", () => {
  const css = fs.readFileSync(path.resolve(__dirname, "styles.css"), "utf8");

  it("never hides scrollbars globally with scrollbar-width: none", () => {
    expect(css).not.toMatch(/scrollbar-width\s*:\s*none/);
  });

  it("meets WCAG AA >= 4.5:1 contrast across studio_light, studio_dark, and warm_paper", () => {
    const themes = [
      '[data-theme="studio_light"]',
      '[data-theme="studio_dark"]',
      '[data-theme="warm_paper"]',
    ];
    for (const selector of themes) {
      const v = parseCssThemeVars(css, selector);
      const pairs: [string, string][] = [
        ["--ink-primary", "--bg-canvas"],
        ["--ink-primary", "--bg-sidebar"],
        ["--ink-primary", "--bg-stage"],
        ["--ink-secondary", "--bg-canvas"],
        ["--ink-secondary", "--bg-sidebar"],
        ["--ink-muted", "--bg-canvas"],
        ["--ink-muted", "--bg-sidebar"],
        ["--accent-ink", "--accent"],
        ["--cite-ink", "--cite-bg"],
        ["--hl-ink", "--hl-bg"],
        ["--ok-ink", "--ok-bg"],
        ["--warn-ink", "--warn-bg"],
        ["--danger-ink", "--danger-bg"],
      ];
      for (const [fg, bg] of pairs) {
        const ratio = contrastRatio(v[fg], v[bg]);
        expect(ratio, `${selector} ${fg}(${v[fg]}) on ${bg}(${v[bg]}) = ${ratio.toFixed(2)}`).toBeGreaterThanOrEqual(4.5);
      }
    }
  });
});

describe("Bilingual i18n consistency", () => {
  it("uses แชต everywhere in Thai copy and never แชท", () => {
    const i18nSrc = fs.readFileSync(path.resolve(__dirname, "i18n.ts"), "utf8");
    expect(i18nSrc).toContain("แชต");
    expect(i18nSrc).not.toContain("แชท");
  });

  it("covers every ErrorCode in both English and Thai", () => {
    const codes: ErrorCode[] = [
      "WORKSPACE_NAME_TAKEN",
      "WORKSPACE_NOT_FOUND",
      "BAD_WORKSPACE_NAME",
      "FOLDER_MISSING",
      "FOLDER_OVERLAP",
      "FOLDER_NOT_ALLOWED",
      "LINKED_FOLDER_READ_ONLY",
      "FILE_UNSUPPORTED",
      "FILE_NAME_NOT_ALLOWED",
      "FILE_TOO_LARGE",
      "FILE_ALREADY_EXISTS",
      "MODEL_MISSING",
      "API_KEY_MISSING",
      "STREAM_BUSY",
      "INVALID_SETTINGS",
      "UNAUTHORIZED",
      "INTERNAL",
    ];
    for (const c of codes) {
      expect(ERROR_MESSAGES.en[c].length).toBeGreaterThan(5);
      expect(ERROR_MESSAGES.th[c].length).toBeGreaterThan(5);
    }
  });
});

describe("MarkdownAnswer & ErrorBoundary", () => {
  let container: HTMLDivElement;

  beforeEach(() => {
    container = document.createElement("div");
    document.body.appendChild(container);
  });

  afterEach(() => {
    container.remove();
  });

  it("renders headings, bold, tables, KaTeX math, and clickable [1] citation pills", () => {
    const onSelect = vi.fn();
    const root = createRoot(container);
    const md = [
      "## Summary",
      "Rent is **18,500 THB** [1] with formula $x^2 + 1$.",
      "",
      "| Item | Amount |",
      "| --- | --- |",
      "| Deposit | 37,000 |",
    ].join("\n");

    act(() => {
      root.render(
        <MarkdownAnswer
          text={md}
          lang="en"
          sources={[
            {
              n: 1,
              chunk_id: 1,
              file_id: 1,
              rel_path: "lease.md",
              text: "Rent is 18,500 THB",
              location: { kind: "text", line_start: 4, line_end: 4 },
              file_hash: "abc",
            },
          ]}
          onSelectSource={onSelect}
        />,
      );
    });

    expect(container.querySelector("h2")?.textContent).toBe("Summary");
    expect(container.querySelector("strong")?.textContent).toBe("18,500 THB");
    expect(container.querySelector("table")).not.toBeNull();
    expect(container.querySelector(".katex")).not.toBeNull();

    const pill = container.querySelector(".cite-pill") as HTMLButtonElement;
    expect(pill).not.toBeNull();
    act(() => {
      pill.click();
    });
    expect(onSelect).toHaveBeenCalledTimes(1);
    act(() => root.unmount());
  });

  it("catches render errors in ErrorBoundary with localized recovery button", () => {
    const spy = vi.spyOn(console, "error").mockImplementation(() => {});
    const Boom = () => {
      throw new Error("boom");
    };
    const root = createRoot(container);
    act(() => {
      root.render(
        <ErrorBoundary strings={getStrings("en")}>
          <Boom />
        </ErrorBoundary>,
      );
    });
    expect(container.querySelector('[role="alert"]')?.textContent).toContain("Something went wrong");
    expect(container.textContent).toContain("Reload Workbench");
    act(() => root.unmount());
    spy.mockRestore();
  });
});

describe("App Onboarding & 3-Pane Workbench", () => {
  let container: HTMLDivElement;

  beforeEach(() => {
    container = document.createElement("div");
    document.body.appendChild(container);
    // jsdom lacks scrollIntoView
    Element.prototype.scrollIntoView = vi.fn();
  });

  afterEach(() => {
    vi.restoreAllMocks();
    container.remove();
  });

  it("loads onboarding with 0 workspaces, enters 3-pane workbench via sample pack, switches modes, and opens ⌘K palette", async () => {
    const ws = {
      id: 1,
      name: "สัญญาเช่า (Sample)",
      folder_path: "/vault/1",
      embedding_model_id: "hash",
      created_at: "2026-12-26",
      notes: "",
      workspace_mode: "managed",
      counts: { indexed: 3 },
    };
    const settings = {
      mode: "local",
      local_model_id: null,
      local_context: "auto",
      api_preset: "anthropic",
      api_provider: "anthropic",
      api_model: "claude-sonnet-4-6",
      api_base_url: "https://api.anthropic.com",
      language: "en",
      theme: "studio_light",
      accent: "indigo",
      text_size: "default",
      spacing: "comfortable",
      ask_before_delete: true,
      mcp_enabled: false,
      auto_update: true,
      memory_evict_secs: 300,
      export_paper: "a4",
      export_orientation: "portrait",
      export_margin_mm: 20,
      export_font_pt: 11,
      export_org: "",
      export_note: "",
      export_logo: false,
    };

    let created = false;
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        const mk = (body: unknown, status = 200) =>
          new Response(JSON.stringify(body), {
            status,
            headers: { "content-type": "application/json" },
          });
        if (url === "/api/health") {
          return mk({ version: "2.0.0-alpha.1", engine: "rust-core", capabilities: { sqlite_version: "3.46.0", vec_version: "v0.1.9", fts5_trigram: true } });
        }
        if (url === "/api/settings") return mk(settings);
        if (url === "/api/presets") return mk({ presets: [] });
        if (url === "/api/workspaces" && (!init?.method || init.method === "GET")) {
          return mk({ workspaces: created ? [ws] : [] });
        }
        if (url === "/api/workspaces/sample" && init?.method === "POST") {
          created = true;
          return mk({ workspace: ws, report: { scanned: 3, indexed: 3, skipped: 0, failed: 0 } }, 201);
        }
        if (url === "/api/workspaces/1/files") {
          return mk({
            files: [
              { id: 10, collection_id: 1, rel_path: "lease.md", size: 512, mtime: 0, content_hash: "h", status: "indexed", error: null, indexed_at: null, needs_ocr: false, file_kind: "md", page_count: null },
            ],
          });
        }
        if (url === "/api/chats" && init?.method === "POST") {
          return mk({ id: 5, title: ws.name, created_at: "", updated_at: "", collection_id: 1, scope: [1], file_scope: [] }, 201);
        }
        if (url === "/api/chats") return mk({ chats: [] });
        if (url === "/api/highlights") return mk({ highlights: [] });
        if (url === "/api/events") return new Response(null, { status: 204 });
        return mk({});
      }),
    );

    const root = createRoot(container);
    await act(async () => {
      root.render(<App />);
    });

    expect(container.textContent).toContain("Try Sample Legal Pack");

    const sampleBtn = Array.from(container.querySelectorAll("button")).find((b) =>
      b.textContent?.includes("Try Sample Legal Pack"),
    )!;
    await act(async () => {
      sampleBtn.click();
    });

    expect(container.querySelector(".app-shell")).not.toBeNull();
    expect(container.textContent).toContain("lease.md");

    const draftTab = Array.from(container.querySelectorAll('[role="tab"]')).find((b) =>
      b.textContent?.includes("Check Draft"),
    ) as HTMLButtonElement;
    act(() => {
      draftTab.click();
    });
    expect(container.textContent).toContain("Check My Draft");

    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "k", ctrlKey: true }));
    });
    expect(container.querySelector('[role="dialog"][aria-label="Command Palette"]')).not.toBeNull();

    act(() => root.unmount());
  });
});
