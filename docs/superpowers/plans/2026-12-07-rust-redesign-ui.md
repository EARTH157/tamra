# Rust Redesign, Part 1 (UI) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give Tamra's React UI the "Rust" look (rust accent, charcoal sidebar, Plex Mono for sources), expressive motion, and four usability changes: citation previews, a Ctrl+K command palette with shortcuts, model-first settings, and a guided first run.

**Architecture:** CSS design tokens in `ui/src/styles.css` carry the palette and motion. A new `ui/src/motion.ts` holds the two motion helpers (`transition` for View Transitions, `useExitGhost` for exit animations). Each feature goes into the component that already owns it. Pure logic (palette ranking, first-run steps) sits in small modules with unit tests. The only core change is renaming the `orange` accent to `rust` in `src/tamra/settings.py`.

**Tech Stack:** React 19, TypeScript, Vite, Vitest (jsdom), CSS custom properties, View Transitions API (WebView2/Chromium), Python 3.12 + pytest for the one settings change.

**Spec:** `docs/superpowers/specs/2026-12-07-rust-redesign-ui-design.md`

## Global Constraints

- No new runtime dependency except `@fontsource/ibm-plex-mono` (OFL-1.1). No animation or component library.
- The UI talks to the core only through `ui/src/api.ts`. No new or changed API routes. The only Python change is the accent rename.
- Every keyframe animation sits inside `@media (prefers-reduced-motion: no-preference)`. `transition()` and `useExitGhost` do nothing extra under reduced motion.
- Animate `transform` and `opacity` only. The one exception is the indexing bar's `width` transition.
- Shortcuts match `event.code` (the physical key), so a Thai keyboard layout works.
- Every new string goes in both `ui/src/strings/en.ts` and `ui/src/strings/th.ts`.
- Text/background pairs keep a 4.5:1 contrast (checked in `ui/src/theme.test.ts`).
- Code, comments and commit messages are in English. Every commit message ends with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Run UI commands from the repo root: `npm --prefix ui test`, `npm --prefix ui run build`. Python: `uv run pytest`.

---

### Task 1: Rename the `orange` accent to `rust` and make it the default

**Files:**
- Modify: `src/tamra/settings.py` (the `Accent` literal, `Settings.accent`, `_CHOICES["accent"]`, `load_settings`)
- Modify: `tests/test_settings.py` (lines 26, 70-72, 132), `tests/test_server_settings.py` (line 217)
- Modify: `ui/src/types.ts:258`, `ui/src/settings.ts` (`DEFAULT_SETTINGS.accent`), `ui/src/SettingsStyle.tsx:8`
- Modify: `ui/src/strings/en.ts:443`, `ui/src/strings/th.ts:439`
- Modify: `ui/src/settings.test.tsx:56`

**Interfaces:**
- Produces: the accent values `"rust" | "green" | "blue" | "purple" | "slate"`, default `"rust"`. A stored `"orange"` loads as `"rust"`.

- [ ] **Step 1: Write the failing Python tests**

Append to `tests/test_settings.py`:

```python
def test_rust_is_the_default_accent(store):
    assert load_settings(store).accent == "rust"


def test_a_stored_orange_accent_loads_as_rust(store):
    store.set_settings({"accent": "orange"})  # saved before the Rust redesign
    assert load_settings(store).accent == "rust"


def test_orange_is_no_longer_a_valid_accent(store):
    with pytest.raises(ValueError, match="accent"):
        save_settings(store, {"accent": "orange"})
```

- [ ] **Step 2: Run them to see them fail**

Run: `uv run pytest tests/test_settings.py -k "rust or orange" -v`
Expected: 3 FAIL (default is `green`, `orange` loads as `orange`, `orange` is accepted).

- [ ] **Step 3: Implement in `src/tamra/settings.py`**

```python
Accent = Literal["rust", "green", "blue", "purple", "slate"]
```

In `Settings`: `accent: Accent = "rust"`.

In `_CHOICES`: `"accent": ("rust", "green", "blue", "purple", "slate"),`

In `load_settings`, right after `stored = store.all_settings()`:

```python
    if stored.get("accent") == "orange":
        stored = {**stored, "accent": "rust"}  # "orange" was renamed "rust" in the Rust redesign
```

- [ ] **Step 4: Update the existing Python tests**

- `tests/test_settings.py:26`: `assert settings.accent == "rust"`
- `tests/test_settings.py:70-72`: save `{"accent": "rust"}` and assert `saved.accent == "rust"`.
- `tests/test_settings.py:132`: `assert settings.accent == "rust"`
- `tests/test_server_settings.py:217`: `"accent": "rust",`

Run: `uv run pytest tests/test_settings.py tests/test_server_settings.py tests/test_store_settings.py -v`
Expected: all PASS.

- [ ] **Step 5: Update the UI types, default, picker and strings**

- `ui/src/types.ts:258`: `export type Accent = "rust" | "green" | "blue" | "purple" | "slate";`
- `ui/src/settings.ts`: `accent: "rust",` in `DEFAULT_SETTINGS`
- `ui/src/SettingsStyle.tsx:8`: `const ACCENTS: Accent[] = ["rust", "green", "blue", "purple", "slate"];`
- `ui/src/strings/en.ts:443`: replace the orange line with `"settings.accent.rust": "Rust",`
- `ui/src/strings/th.ts:439`: replace the orange line with `"settings.accent.rust": "สนิม",`
- `ui/src/settings.test.tsx:56`: `expect(html.dataset.accent).toBe("rust");`

`theme.test.ts` still lists `orange`. Task 2 rewrites it, so leave that test failing for now and run only the files below.

- [ ] **Step 6: Run the UI tests that cover settings**

Run: `npm --prefix ui test -- settings SettingsPage i18n`
Expected: PASS. Then run `npx --prefix ui tsc -p ui --noEmit` and expect no errors.

- [ ] **Step 7: Commit**

```bash
git add src/tamra/settings.py tests/test_settings.py tests/test_server_settings.py ui/src/types.ts ui/src/settings.ts ui/src/SettingsStyle.tsx ui/src/strings/en.ts ui/src/strings/th.ts ui/src/settings.test.tsx
git commit -m "feat(settings): the orange accent becomes rust, the new default"
```

---

### Task 2: Rust palette, charcoal sidebar and Plex Mono

**Files:**
- Modify: `ui/src/styles.css` (the `:root` token rules at the top, the accent rules, `.sidebar`, swatches, the Style preview `.tp-side`, the `.cite` and source label fonts)
- Modify: `ui/src/fonts.css`
- Modify: `ui/package.json` (add `@fontsource/ibm-plex-mono`)
- Modify: `ui/src/theme.test.ts`

**Interfaces:**
- Produces: tokens `--rail`, `--rail-text`, `--rail-muted`, `--rail-border`, `--rail-surface`, `--rail-hover`, `--rail-ink`, `--font-mono`, and the `--base-*` copies. Later tasks use `--font-mono`.

- [ ] **Step 1: Rewrite the contrast tests first**

In `ui/src/theme.test.ts`:

```ts
const ACCENTS = ["rust", "green", "blue", "purple", "slate"];
```

In "define every accent in both themes", change the filter to `ACCENTS.filter((a) => a !== "rust")`. Rust is the `:root` default and has no rule of its own.

Replace the body of "keep the colours sampled from the Style frame" with:

```ts
    const fills = ACCENTS.map((accent) => effective("light", accent)["--primary"]);
    expect(fills).toEqual(["#b7410e", "#0f5c56", "#2b3fd1", "#7a3e8e", "#3f4a5a"]);
    const dark = effective("dark", "rust");
    expect(dark["--bg"]).toBe("#151413");
    expect(dark["--sidebar"]).toBe("#1d1b19");
    expect(dark["--primary-soft"]).toBe("#3a2a22");
    expect(effective("dark", "green")["--primary-soft"]).toBe("#1f4a45");
```

Replace "keep the highlight sampled from the answer-with-source frame" with:

```ts
  it("use the rust highlight", () => {
    const light = effective("light", "rust");
    expect(light["--highlight"]).toBe("#f9d9b8");
    expect(light["--highlight-edge"]).toBe("#b7410e");
  });
```

In the highlight-readable and dark-palette tests, change `effective(theme, "green")` / `effective("dark", "green")` to `"rust"`.

Add:

```ts
  for (const theme of ["light", "dark"] as const) {
    for (const accent of ACCENTS) {
      it(`keep the sidebar readable: ${theme} ${accent}`, () => {
        const t = effective(theme, accent);
        for (const fg of ["--rail-text", "--rail-muted", "--rail-ink"]) {
          expect(t[fg], fg).toMatch(/^#[0-9a-f]{6}$/);
          expect(contrast(t[fg], t["--rail"]), `${fg} on rail`).toBeGreaterThanOrEqual(MIN);
        }
      });
    }
  }
```

- [ ] **Step 2: Run it to see it fail**

Run: `npm --prefix ui test -- theme`
Expected: FAIL (old fills, no rail tokens).

- [ ] **Step 3: Light tokens in the first `:root` rule of `styles.css`**

Change these values and leave the other tokens as they are:

```css
  --bg: #fbf7f2;
  --sidebar: #f3ebe3; /* the secondary warm surface: source panel, viewer stage, search results */
  --border: #e8ddd2;
  --border-strong: #d6c8b9;
  --surface: #ffffff;
  --primary: #b7410e;
  --primary-hover: #9a3609;
  --primary-ink: #9a3609;
  --primary-soft: #f6e1d5;
  --primary-soft-hover: #efd0bf;
  --track: #eadfd3;
  --text: #221c18;
  --highlight: #f9d9b8;
  --highlight-edge: #b7410e;
  --shadow-menu: 0 8px 24px rgba(34, 28, 24, 0.14), 0 1px 3px rgba(34, 28, 24, 0.08);
  --shadow-dialog: 0 16px 40px rgba(34, 28, 24, 0.16), 0 2px 6px rgba(34, 28, 24, 0.06);
```

Add to the same rule:

```css
  /* The charcoal app sidebar ("rail"); .sidebar re-scopes the shared tokens to these. */
  --rail: #2a2522;
  --rail-text: #e9e1d9;
  --rail-muted: #b3a79c;
  --rail-border: #3d3530;
  --rail-surface: #342d29;
  --rail-hover: rgba(255, 255, 255, 0.06);
  --rail-ink: #f2a77e; /* the accent's light tone, for icons and links on the rail */

  /* The page's own values, for popups opened inside the sidebar (see .sidebar :is(...)). A var()
     in a custom property resolves here, on <html>, so these follow the theme and accent. */
  --base-text: var(--text);
  --base-muted: var(--muted);
  --base-faint: var(--faint);
  --base-border: var(--border);
  --base-border-strong: var(--border-strong);
  --base-surface: var(--surface);
  --base-row-hover: var(--row-hover);
  --base-primary-ink: var(--primary-ink);
  --base-primary-soft: var(--primary-soft);
  --base-primary-soft-hover: var(--primary-soft-hover);

  --font-mono: "IBM Plex Mono", Consolas, monospace;
```

- [ ] **Step 4: Accent rules**

Delete both `orange` rules (`:root[data-accent="orange"]` and `:root[data-theme="dark"][data-accent="orange"]`).

Add the old default as its own rule:

```css
:root[data-accent="green"] {
  --primary: #0f5c56;
  --primary-hover: #0c4a45;
  --primary-ink: #0f5c56;
  --primary-soft: #ddece9;
  --primary-soft-hover: #c9e0dc;
  --rail-ink: #75d7cf;
}
```

Add `--rail-ink` to the remaining light accent rules: blue `#909adf`, purple `#cb90df`, slate `#8caede`.

- [ ] **Step 5: Dark tokens**

In `:root[data-theme="dark"]` set:

```css
  --bg: #151413;
  --sidebar: #1d1b19;
  --border: #2c2926;
  --border-strong: #3d3833;
  --surface: #211f1c;
  --primary: #b7410e;
  --primary-hover: #c24f1d;
  --primary-ink: #f2a77e;
  --primary-soft: #3a2a22;
  --primary-soft-hover: #4a3529;
  --track: #2c2926;
  --text: #ece6df;
  --muted: #8f877e;
  --faint: #857d74;
  --highlight: #5a4214;
  --highlight-edge: #d0602a;
  --rail: #1d1b19;
  --rail-text: #ece6df;
  --rail-muted: #8f877e;
  --rail-border: #2c2926;
  --rail-surface: #262320;
```

Add the old dark default as its own rule:

```css
:root[data-theme="dark"][data-accent="green"] {
  --primary: #0f5c56;
  --primary-hover: #226964;
  --primary-ink: #75d7cf;
  --primary-soft: #1f4a45;
  --primary-soft-hover: #285a54;
}
```

- [ ] **Step 6: Re-scope the sidebar, and reset popups inside it**

Replace the `background: var(--sidebar);` line of `.sidebar` and add these rules right after `.sidebar`:

```css
.sidebar {
  /* (keep the layout declarations above) */
  border-right: 1px solid var(--rail-border);
  background: var(--rail);
  color: var(--text);
  --text: var(--rail-text);
  --muted: var(--rail-muted);
  --faint: var(--rail-muted);
  --border: var(--rail-border);
  --border-strong: #52483f;
  --surface: var(--rail-surface);
  --row-hover: var(--rail-hover);
  --primary-ink: var(--rail-ink);
  --primary-soft: var(--rail-surface);
  --primary-soft-hover: #3f3631;
  --logo-t: var(--rail-ink);
}

.sidebar .chat-row.active {
  border-color: transparent;
  background: var(--primary);
  color: var(--on-primary);
}

/* Menus, dialogs and tooltips opened from inside the sidebar look as they do everywhere else. */
.sidebar :is(.menu, .overlay, .tooltip) {
  --text: var(--base-text);
  --muted: var(--base-muted);
  --faint: var(--base-faint);
  --border: var(--base-border);
  --border-strong: var(--base-border-strong);
  --surface: var(--base-surface);
  --row-hover: var(--base-row-hover);
  --primary-ink: var(--base-primary-ink);
  --primary-soft: var(--base-primary-soft);
  --primary-soft-hover: var(--base-primary-soft-hover);
  color: var(--text);
}
```

In the Style tab miniature, make the light preview's sidebar charcoal. In the `.tp-side` rule (around line 3367) set `background: #2a2522;`, and in `.tp-half[data-look="dark"] .tp-side` set `background: #1d1b19;`.

Swatches: rename `.swatch[data-swatch="orange"]` to `.swatch[data-swatch="rust"]` with `background: #b7410e;`.

- [ ] **Step 7: Bolder headings and Plex Mono**

Run: `npm --prefix ui install @fontsource/ibm-plex-mono@^5`

Append to `ui/src/fonts.css`:

```css
@font-face {
  font-family: "IBM Plex Mono";
  font-style: normal;
  font-display: swap;
  font-weight: 400;
  src: url("@fontsource/ibm-plex-mono/files/ibm-plex-mono-latin-400-normal.woff2") format("woff2");
  unicode-range: U+0000-00FF, U+0131, U+0152-0153, U+02BB-02BC, U+02C6, U+02DA, U+02DC, U+0304, U+0308, U+0329, U+2000-206F, U+20AC, U+2122, U+2191, U+2193, U+2212, U+2215, U+FEFF, U+FFFD;
}

@font-face {
  font-family: "IBM Plex Mono";
  font-style: normal;
  font-display: swap;
  font-weight: 500;
  src: url("@fontsource/ibm-plex-mono/files/ibm-plex-mono-latin-500-normal.woff2") format("woff2");
  unicode-range: U+0000-00FF, U+0131, U+0152-0153, U+02BB-02BC, U+02C6, U+02DA, U+02DC, U+0304, U+0308, U+0329, U+2000-206F, U+20AC, U+2122, U+2191, U+2193, U+2212, U+2215, U+FEFF, U+FFFD;
}
```

Also update the comment at the top of `fonts.css` to name Plex Mono. Confirm the two `.woff2` paths exist under `ui/node_modules/@fontsource/ibm-plex-mono/files/`.

Append to `styles.css`, before the Motion section:

```css
/* Rust redesign: bolder headings, and sources and keys in Plex Mono. Thai text in these
   falls back to Plex Sans Thai through --font. */
h1,
h2 {
  font-weight: 600;
}

.cite,
.source-num,
.source-label,
.passage-label,
.cite-preview-head,
kbd {
  font-family: var(--font-mono), var(--font);
}

/* The composer: a larger radius and a 1px accent ring while it has focus. */
.composer-card {
  border-radius: var(--radius-lg);
}

.composer-card:focus-within {
  border-color: var(--primary);
  box-shadow: 0 0 0 1px var(--primary);
}
```

Check the existing `.composer-card` rule first (`grep -n "^\.composer-card" ui/src/styles.css`) and merge into it.

- [ ] **Step 8: Run the tests**

Run: `npm --prefix ui test`
Expected: all PASS. If a contrast pair fails, adjust only the failing token toward more contrast and note the new value in the commit body.

- [ ] **Step 9: Look at it**

Start `tamra-core-dev` and `tamra-ui-dev` (`.claude/launch.json`). Open `http://localhost:5174/#token=dev` and switch light, dark and each accent in Settings → Style. Check that:
- the sidebar is charcoal and its text and icons are readable;
- a row menu opened in the sidebar looks like menus elsewhere;
- the active chat is a rust pill.

- [ ] **Step 10: Commit**

```bash
git add ui/src/styles.css ui/src/fonts.css ui/package.json ui/package-lock.json ui/src/theme.test.ts
git commit -m "feat(ui): rust palette, charcoal sidebar and Plex Mono for sources"
```

---

### Task 3: Motion tokens, `motion.ts`, and exit animations

**Files:**
- Create: `ui/src/motion.ts`
- Create: `ui/src/motion.test.tsx`
- Modify: `ui/src/Modal.tsx`, `ui/src/PopMenu.tsx`, `ui/src/RowMenu.tsx`
- Modify: `ui/src/styles.css` (the Motion section at the end, the `.source-panel` animation, `.progress-fill`)

**Interfaces:**
- Produces:
  - `prefersReducedMotion(): boolean`
  - `transition(update: () => void): void`
  - `useExitGhost(ref: RefObject<HTMLElement | null>): void`
  - CSS tokens `--dur-fast`, `--dur-base`, `--dur-slow`, `--ease-out`, `--ease-in`, `--ease-spring`

- [ ] **Step 1: Write the failing tests** (`ui/src/motion.test.tsx`)

```tsx
import { StrictMode, useRef } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { transition, useExitGhost } from "./motion";
import { mount, settle } from "./test-utils";

function Menu() {
  const box = useRef<HTMLDivElement>(null);
  useExitGhost(box);
  return (
    <div ref={box} className="menu" role="menu" id="m1">
      Rename
    </div>
  );
}

const ghost = () => document.body.querySelector<HTMLElement>('[data-state="closing"]');

describe("useExitGhost", () => {
  beforeEach(() => {
    // jsdom has no animations; the hook only runs where Element.animate exists.
    HTMLElement.prototype.animate = vi.fn() as unknown as typeof HTMLElement.prototype.animate;
  });
  afterEach(() => {
    delete (HTMLElement.prototype as Partial<HTMLElement>).animate;
    document.body.innerHTML = "";
    vi.unstubAllGlobals();
    vi.useRealTimers();
  });

  it("leaves an inert closing copy that goes away when its animation ends", async () => {
    const view = await mount(<Menu />);
    await view.unmount();
    await settle();
    const copy = ghost();
    expect(copy?.textContent).toBe("Rename");
    expect(copy?.getAttribute("aria-hidden")).toBe("true");
    expect(copy?.hasAttribute("role")).toBe(false);
    expect(copy?.hasAttribute("id")).toBe(false);
    copy?.dispatchEvent(new Event("animationend"));
    expect(ghost()).toBeNull();
  });

  it("removes the copy after 500 ms if no animation ends", async () => {
    const view = await mount(<Menu />); // mount settles on real timers; fake them only after
    vi.useFakeTimers({ toFake: ["setTimeout"] });
    await view.unmount();
    await Promise.resolve();
    expect(ghost()).not.toBeNull();
    vi.advanceTimersByTime(500);
    expect(ghost()).toBeNull();
  });

  it("makes no copy for StrictMode's rehearsal unmount", async () => {
    const view = await mount(
      <StrictMode>
        <Menu />
      </StrictMode>,
    );
    expect(ghost()).toBeNull();
    await view.unmount();
  });

  it("makes no copy when motion is reduced", async () => {
    vi.stubGlobal("matchMedia", (query: string) => ({ matches: query.includes("reduce") }));
    const view = await mount(<Menu />);
    await view.unmount();
    await settle();
    expect(ghost()).toBeNull();
  });
});

describe("transition", () => {
  afterEach(() => {
    delete (document as Partial<Document> & { startViewTransition?: unknown }).startViewTransition;
    vi.unstubAllGlobals();
  });

  it("runs the update directly where View Transitions are missing", () => {
    const update = vi.fn();
    transition(update);
    expect(update).toHaveBeenCalledOnce();
  });

  it("runs the update inside a view transition where it can", () => {
    const start = vi.fn((cb: () => void) => cb());
    Object.assign(document, { startViewTransition: start });
    const update = vi.fn();
    transition(update);
    expect(start).toHaveBeenCalledOnce();
    expect(update).toHaveBeenCalledOnce();
  });

  it("skips the view transition when motion is reduced", () => {
    const start = vi.fn();
    Object.assign(document, { startViewTransition: start });
    vi.stubGlobal("matchMedia", (query: string) => ({ matches: query.includes("reduce") }));
    const update = vi.fn();
    transition(update);
    expect(start).not.toHaveBeenCalled();
    expect(update).toHaveBeenCalledOnce();
  });
});
```

- [ ] **Step 2: Run them to see them fail**

Run: `npm --prefix ui test -- motion`
Expected: FAIL ("Failed to resolve import ./motion").

- [ ] **Step 3: Implement `ui/src/motion.ts`**

```ts
import { type RefObject, useLayoutEffect } from "react";
import { flushSync } from "react-dom";

/** How long a closing copy may stay if its animation never reports an end. */
const EXIT_FALLBACK_MS = 500;

/** Windows' "Animation effects" off (or any reduced-motion preference). */
export function prefersReducedMotion(): boolean {
  return typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

type WithViewTransition = Document & { startViewTransition?: (update: () => void) => unknown };

/**
 * Change what the main area shows through a View Transition (a cross-fade and short slide, see
 * styles.css). Where the API is missing or motion is reduced the change happens at once.
 */
export function transition(update: () => void): void {
  const doc = document as WithViewTransition;
  if (typeof doc.startViewTransition !== "function" || prefersReducedMotion()) {
    update();
    return;
  }
  doc.startViewTransition(() => flushSync(update));
}

/**
 * Animate an element out after React has removed it. Dialogs and menus are unmounted by their
 * parents the moment they close, so an inert copy with data-state="closing" takes their place
 * until its CSS animation ends. Dialogs and menus are position: fixed, so <body> is a fine home
 * once their parent is gone too.
 */
export function useExitGhost(ref: RefObject<HTMLElement | null>): void {
  useLayoutEffect(() => {
    const node = ref.current;
    const parent = node?.parentNode ?? null;
    return () => {
      // jsdom (the tests) has no animations: without Element.animate there is nothing to wait for.
      if (!node || typeof node.animate !== "function" || prefersReducedMotion()) return;
      queueMicrotask(() => {
        if (node.isConnected) return; // StrictMode's rehearsal unmount: the element is still shown
        const ghost = node.cloneNode(true) as HTMLElement;
        for (const el of [ghost, ...ghost.querySelectorAll("*")]) {
          el.removeAttribute("id");
          el.removeAttribute("role");
        }
        ghost.dataset.state = "closing";
        ghost.setAttribute("aria-hidden", "true");
        ghost.inert = true;
        ghost.style.pointerEvents = "none";
        (parent?.isConnected ? parent : document.body).appendChild(ghost);
        const remove = () => ghost.remove();
        ghost.addEventListener("animationend", (event) => event.target === ghost && remove());
        window.setTimeout(remove, EXIT_FALLBACK_MS);
      });
    };
  }, [ref]);
}
```

- [ ] **Step 4: Run the tests**

Run: `npm --prefix ui test -- motion`
Expected: PASS.

- [ ] **Step 5: Use the ghost in the dialog and the menus**

`ui/src/Modal.tsx`: add `const overlay = useRef<HTMLDivElement>(null);` and `useExitGhost(overlay);` next to `box`. Put `ref={overlay}` on the `<div className="overlay" …>`. Import `useExitGhost` from `./motion`.

`ui/src/PopMenu.tsx` and `ui/src/RowMenu.tsx`: add `useExitGhost(box);` right after `const box = useRef<HTMLDivElement>(null);` and import it.

Run: `npm --prefix ui test`
Expected: all PASS. jsdom has no `Element.animate`, so no ghosts appear in other tests.

- [ ] **Step 6: Motion tokens and moments in `styles.css`**

Add to the first `:root` rule (outside any media query, so the tokens always exist):

```css
  --dur-fast: 120ms;
  --dur-base: 220ms;
  --dur-slow: 380ms;
  --ease-out: cubic-bezier(0.2, 0.8, 0.2, 1);
  --ease-in: cubic-bezier(0.4, 0, 1, 1);
  /* About 6% overshoot, then settle. */
  --ease-spring: linear(0, 0.12 4%, 0.46 12%, 0.82 22%, 1.04 32%, 1.06 38%, 1.03 50%, 0.995 68%, 1);
```

In the Motion section, delete the `:root { --ease-out: … }` block inside the media query. Replace the literal durations with tokens as follows:
- `.message.arriving`: `rise var(--dur-slow) var(--ease-spring) both`
- `.hero > *`: `rise 460ms var(--ease-out) both` (keep the stagger delays)
- `.overlay, .drop-overlay`: `fade-in var(--dur-base) ease both`
- `.dialog, .drop-card`: `pop var(--dur-slow) var(--ease-spring) both`
- `.menu`: `menu-in var(--dur-base) var(--ease-spring) both`
- the button and menu-item transitions: `var(--dur-fast)`
- `.btn:active` and `.icon-button:active`: `transform: scale(0.97);`

Change `@keyframes rise` to `translateY(10px)`.

Then add inside the same `@media (prefers-reduced-motion: no-preference)` block:

```css
  /* Exits: the closing copies useExitGhost leaves behind */
  .overlay[data-state="closing"] {
    animation: fade-out var(--dur-base) var(--ease-in) both;
  }

  .overlay[data-state="closing"] .dialog {
    animation: pop-out var(--dur-base) var(--ease-in) both;
  }

  .menu[data-state="closing"] {
    animation: menu-out var(--dur-fast) var(--ease-in) both;
  }

  /* Citation chips of the answer being written pop in as they appear */
  .message.arriving .cite {
    animation: cite-pop var(--dur-slow) var(--ease-spring) both;
  }

  /* The answer being written: its newest line fades in under a short mask */
  .message.arriving .answer-text {
    mask-image: linear-gradient(to bottom, #000 calc(100% - 0.9em), rgba(0, 0, 0, 0.35) 100%);
  }

  /* New rows in the sidebar lists, 30 ms apart, at most 8 */
  .project-tree li,
  .highlight-list li {
    animation: rise var(--dur-base) var(--ease-out) both;
  }

  :is(.project-tree, .highlight-list) li:nth-child(2) { animation-delay: 30ms; }
  :is(.project-tree, .highlight-list) li:nth-child(3) { animation-delay: 60ms; }
  :is(.project-tree, .highlight-list) li:nth-child(4) { animation-delay: 90ms; }
  :is(.project-tree, .highlight-list) li:nth-child(5) { animation-delay: 120ms; }
  :is(.project-tree, .highlight-list) li:nth-child(6) { animation-delay: 150ms; }
  :is(.project-tree, .highlight-list) li:nth-child(7) { animation-delay: 180ms; }
  :is(.project-tree, .highlight-list) li:nth-child(n + 8) { animation-delay: 210ms; }

  /* Indexing: the bar eases to each value and shimmers while work goes on */
  .progress-fill {
    position: relative;
    overflow: hidden;
    transition: width var(--dur-slow) var(--ease-out);
  }

  .progress-fill::after {
    content: "";
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, transparent, rgba(255, 255, 255, 0.35), transparent);
    animation: shimmer 1.6s ease-in-out infinite;
  }

  .cite:hover {
    transform: translateY(-1px);
  }
```

Add after the existing keyframes:

```css
@keyframes fade-out {
  to {
    opacity: 0;
  }
}

@keyframes pop-out {
  to {
    opacity: 0;
    transform: translateY(4px) scale(0.98);
  }
}

@keyframes menu-out {
  to {
    opacity: 0;
    transform: translateY(-2px) scale(0.98);
  }
}

@keyframes cite-pop {
  from {
    opacity: 0;
    transform: scale(0.2);
  }
}

@keyframes shimmer {
  from {
    transform: translateX(-100%);
  }
  to {
    transform: translateX(100%);
  }
}
```

Check the highlight list class: run `grep -n "className=\"highlight" ui/src/HighlightList.tsx`. If its `<ul>` uses another class, use that class name in the two selectors above.

The source panel: in `.source-panel` (around line 2010), change `animation: source-pop 180ms cubic-bezier(0.2, 0.9, 0.3, 1.2);` to `animation: source-pop var(--dur-slow) var(--ease-spring);`. The existing reduced-motion rule below it keeps it still.

- [ ] **Step 7: Run the tests, then look**

Run: `npm --prefix ui test`
Expected: PASS.

In the preview:
- ask a question and watch the question rise, the answer fade in line by line and the chips pop;
- open and close a dialog and a row menu: both animate out;
- open a source.

Then emulate reduced motion with `matchMedia` in DevTools, or turn Windows "Animation effects" off, and check that nothing moves.

- [ ] **Step 8: Commit**

```bash
git add ui/src/motion.ts ui/src/motion.test.tsx ui/src/Modal.tsx ui/src/PopMenu.tsx ui/src/RowMenu.tsx ui/src/styles.css
git commit -m "feat(ui): motion tokens, springy entrances and animated exits"
```

---

### Task 4: View Transitions between chats and settings tabs

**Files:**
- Modify: `ui/src/App.tsx` (`selectChat` ~139, `openSettings` ~265, the Settings button ~413, `<SettingsPage onTabChange>` ~484)
- Modify: `ui/src/styles.css`

**Interfaces:**
- Consumes: `transition(update: () => void): void` from Task 3.

- [ ] **Step 1: Wrap the view changes**

In `ui/src/App.tsx` add `import { transition } from "./motion";`, then:

```tsx
  function selectChat(id: number) {
    transition(() => {
      setProblem(null);
      setActiveId(id);
      const home = chats.find((chat) => chat.id === id)?.project_id;
      if (home != null) setProjectId(home);
      setView("chat");
    });
  }
```

```tsx
  function openSettings(tab: SettingsTab) {
    transition(() => {
      setSettingsTab(tab);
      setView("settings");
    });
  }
```

Settings button: `onClick={() => (view === "settings" ? transition(() => setView("chat")) : openSettings("general"))}`. Task 7 changes `"general"` to `"model"`.

`<SettingsPage … onTabChange={(tab) => transition(() => setSettingsTab(tab))} …/>`

- [ ] **Step 2: The transition's look**

Add inside the Motion media query in `styles.css`:

```css
  .main {
    view-transition-name: main;
  }

  ::view-transition-old(main) {
    animation: vt-out var(--dur-base) var(--ease-in) both;
  }

  ::view-transition-new(main) {
    animation: vt-in var(--dur-slow) var(--ease-out) both;
  }
```

Add after the keyframes:

```css
@keyframes vt-out {
  to {
    opacity: 0;
    transform: translateY(-6px);
  }
}

@keyframes vt-in {
  from {
    opacity: 0;
    transform: translateY(6px);
  }
}
```

- [ ] **Step 3: Run the tests**

Run: `npm --prefix ui test`
Expected: PASS. jsdom has no `startViewTransition`, so `transition` runs the update at once and existing App tests are unaffected.

- [ ] **Step 4: Look**

In the preview, switch chats, open Settings and switch its tabs. The main area should cross-fade with a short slide, and the sidebar should not move.

- [ ] **Step 5: Commit**

```bash
git add ui/src/App.tsx ui/src/styles.css
git commit -m "feat(ui): cross-fade the main area between chats and settings tabs"
```

---

### Task 5: Citation preview and the backed sentence

**Files:**
- Create: `ui/src/CitePreview.tsx`
- Create: `ui/src/CitePreview.test.tsx`
- Modify: `ui/src/AnswerText.tsx` (props, `Pieces`, the chip button)
- Modify: `ui/src/ChatView.tsx` (`Answer`, ~896)
- Modify: `ui/src/styles.css`

**Interfaces:**
- Consumes: `sentenceBefore(content, chipIndex)` from `ui/src/selection.ts`; `shownFile`, `sourceLabel` from `ui/src/SourcePanel.tsx`.
- Produces:
  - `AnswerText` props `onCiteHover?: (n: number, index: number, chip: HTMLElement | null) => void` and `highlightClass?: string` (default `"answer-hit"`).
  - `excerpt(text: string, max?: number): string` and `PREVIEW_CHARS = 280`, exported from `CitePreview.tsx`.

- [ ] **Step 1: Write the failing tests** (`ui/src/CitePreview.test.tsx`)

```tsx
import { act } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import AnswerText from "./AnswerText";
import CitePreview, { excerpt, PREVIEW_CHARS } from "./CitePreview";
import { type Mounted, mount } from "./test-utils";

let view: Mounted | undefined;
afterEach(async () => {
  await view?.unmount();
  view = undefined;
});

describe("excerpt", () => {
  it("keeps a short passage whole, with its spaces folded", () => {
    expect(excerpt("Either party\n may end   it.")).toBe("Either party may end it.");
  });

  it("cuts a long passage with an ellipsis", () => {
    const cut = excerpt("word ".repeat(200));
    expect(cut.length).toBeLessThanOrEqual(PREVIEW_CHARS);
    expect(cut.endsWith("…")).toBe(true);
  });
});

describe("CitePreview", () => {
  it("shows the file, its place and the passage", async () => {
    const anchor = document.createElement("button");
    document.body.appendChild(anchor);
    view = await mount(
      <CitePreview file="lease.pdf" label="p. 4" text="Thirty days' notice." anchor={anchor} onEnter={() => {}} onLeave={() => {}} />,
    );
    const box = document.querySelector('[role="tooltip"]');
    expect(box?.querySelector(".cite-preview-file")?.textContent).toBe("lease.pdf");
    expect(box?.querySelector(".cite-preview-label")?.textContent).toBe("p. 4");
    expect(box?.querySelector(".cite-preview-text")?.textContent).toBe("Thirty days' notice.");
    anchor.remove();
  });
});

describe("AnswerText hover", () => {
  it("reports a chip on hover and focus, and null when the pointer leaves", async () => {
    const onCiteHover = vi.fn();
    view = await mount(
      <AnswerText text="Notice is 30 days [1]." sourceCount={1} onCite={() => {}} onCiteHover={onCiteHover} />,
    );
    const chip = view.container.querySelector<HTMLButtonElement>(".cite")!;
    await act(async () => {
      chip.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
    });
    expect(onCiteHover).toHaveBeenLastCalledWith(1, 18, chip);
    await act(async () => {
      chip.dispatchEvent(new MouseEvent("mouseout", { bubbles: true }));
    });
    expect(onCiteHover).toHaveBeenLastCalledWith(1, 18, null);
  });

  it("draws a range with the class it is given", async () => {
    view = await mount(
      <AnswerText
        text="Notice is 30 days [1]."
        sourceCount={1}
        onCite={() => {}}
        highlight={{ start: 0, end: 17 }}
        highlightClass="answer-backed"
      />,
    );
    expect(view.container.querySelector("mark.answer-backed")?.textContent).toBe("Notice is 30 days");
    expect(view.container.querySelector("mark.answer-hit")).toBeNull();
  });
});
```

React maps `onMouseEnter`/`onMouseLeave` to `mouseover`/`mouseout` events, which is why the test dispatches those.

- [ ] **Step 2: Run them to see them fail**

Run: `npm --prefix ui test -- CitePreview`
Expected: FAIL (no `./CitePreview`).

- [ ] **Step 3: Implement `ui/src/CitePreview.tsx`**

```tsx
/** How much of a passage the preview shows. */
export const PREVIEW_CHARS = 280;
const WIDTH = 340; // matches .cite-preview in styles.css
const ROOM_BELOW = 200; // about the tallest preview

/** A passage on one line, cut at `max` characters with an ellipsis. */
export function excerpt(text: string, max = PREVIEW_CHARS): string {
  const flat = text.replace(/\s+/g, " ").trim();
  return flat.length <= max ? flat : `${flat.slice(0, max - 1).trimEnd()}…`;
}

type Props = {
  file: string;
  label: string;
  text: string;
  /** The chip it belongs to: the preview opens below it, or above when there is no room. */
  anchor: HTMLElement;
  onEnter: () => void;
  onLeave: () => void;
};

/** A citation's source at a glance: shown while the pointer or focus is on its chip. */
export default function CitePreview({ file, label, text, anchor, onEnter, onLeave }: Props) {
  const rect = anchor.getBoundingClientRect();
  const below = rect.bottom + ROOM_BELOW < window.innerHeight;
  const style = {
    left: Math.max(8, Math.min(rect.left, window.innerWidth - WIDTH - 8)),
    ...(below ? { top: rect.bottom + 8 } : { bottom: window.innerHeight - rect.top + 8 }),
  };
  return (
    <div className="cite-preview" role="tooltip" style={style} onMouseEnter={onEnter} onMouseLeave={onLeave}>
      <div className="cite-preview-head">
        <span className="cite-preview-file">{file}</span>
        {label && <span className="cite-preview-label">{label}</span>}
      </div>
      <p className="cite-preview-text">{excerpt(text)}</p>
    </div>
  );
}
```

- [ ] **Step 4: Extend `AnswerText.tsx`**

- Add to `Props`:

  ```tsx
    /** A chip gained (`chip`) or lost (null) the pointer or focus. */
    onCiteHover?: (n: number, index: number, chip: HTMLElement | null) => void;
    /** The class of the marked range: "answer-hit" (being checked) or "answer-backed" (previewed). */
    highlightClass?: string;
  ```

- Thread `highlightClass` through to `Pieces`:
  - `TextWithParagraphs` gets a `highlightClass?: string` prop and passes it on;
  - `Pieces` gets `highlightClass = "answer-hit"` and uses `<mark className={highlightClass} …>`;
  - `Formula` uses `${hit ? ` ${highlightClass}` : ""}`, with `highlightClass = "answer-hit"` as its prop default.
- `AnswerText` gets `highlightClass = "answer-hit"` and passes it to `TextWithParagraphs` and `Formula`.
- On the chip `<button>` add:

  ```tsx
            onMouseEnter={(event) => onCiteHover?.(segment.n, segment.start, event.currentTarget)}
            onMouseLeave={() => onCiteHover?.(segment.n, segment.start, null)}
            onFocus={(event) => onCiteHover?.(segment.n, segment.start, event.currentTarget)}
            onBlur={() => onCiteHover?.(segment.n, segment.start, null)}
  ```

- [ ] **Step 5: Run the tests**

Run: `npm --prefix ui test -- CitePreview AnswerText`
Expected: PASS.

- [ ] **Step 6: Wire it into `Answer` in `ChatView.tsx`**

Imports: `CitePreview` from `./CitePreview`, `sentenceBefore` from `./selection` (check that it is not already imported), and `shownFile`, `sourceLabel` from `./SourcePanel` (likewise).

Near the top of the file:

```tsx
/** How long the pointer rests on a chip before its preview opens, and how long the preview lingers. */
const PREVIEW_DELAY_MS = 300;
const PREVIEW_LEAVE_MS = 120;
```

Inside `Answer`, right after `const multi = spansProjects(sources);` and before the not-found `return` (hooks must run every render):

```tsx
  const [preview, setPreview] = useState<{ n: number; index: number; anchor: HTMLElement } | null>(null);
  const hoverTimer = useRef<number | undefined>(undefined);
  function hoverCite(n: number, index: number, chip: HTMLElement | null) {
    window.clearTimeout(hoverTimer.current);
    hoverTimer.current = chip
      ? window.setTimeout(() => setPreview({ n, index, anchor: chip }), PREVIEW_DELAY_MS)
      : window.setTimeout(() => setPreview(null), PREVIEW_LEAVE_MS);
  }
  useEffect(() => () => window.clearTimeout(hoverTimer.current), []);
  useEffect(() => {
    if (!preview) return;
    const escape = (event: KeyboardEvent) => event.key === "Escape" && setPreview(null);
    document.addEventListener("keydown", escape);
    return () => document.removeEventListener("keydown", escape);
  }, [preview]);
  const previewed = preview ? sourceOf(sources, preview.n) : null;
  const backed = preview && previewed ? sentenceBefore(text, preview.index) : null;
```

Change the `<AnswerText …>` in the main return:

```tsx
        highlight={backed ?? highlight}
        highlightClass={backed ? "answer-backed" : undefined}
        onCiteHover={hoverCite}
        onCite={(n, index) => {
          setPreview(null);
          window.clearTimeout(hoverTimer.current);
          /* …the existing body unchanged… */
        }}
```

Render the preview right after `</AnswerText>`'s self-closing tag:

```tsx
      {preview && previewed && (
        <CitePreview
          file={shownFile(previewed, multi, t("source.projectNotes"))}
          label={sourceLabel(previewed)}
          text={previewed.text}
          anchor={preview.anchor}
          onEnter={() => window.clearTimeout(hoverTimer.current)}
          onLeave={() => hoverCite(preview.n, preview.index, null)}
        />
      )}
```

Give the chip `aria-describedby` only while its preview is open. Pass `previewing={preview?.n}` to `AnswerText`, add a `previewing?: number` prop there, and on the chip set `aria-describedby={previewing === segment.n ? "cite-preview" : undefined}`. Add `id="cite-preview"` to the `CitePreview` root.

- [ ] **Step 7: Styles** (append before the Motion section)

```css
.cite-preview {
  position: fixed;
  z-index: 60;
  width: 340px;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--surface);
  box-shadow: var(--shadow-menu);
  pointer-events: auto;
}

.cite-preview-head {
  display: flex;
  gap: 8px;
  margin-bottom: 6px;
  color: var(--muted);
  font-size: 12px;
}

.cite-preview-file {
  overflow: hidden;
  color: var(--text);
  font-weight: 500;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.cite-preview-text {
  margin: 0;
  font-size: 13px;
  line-height: 1.6;
}

mark.answer-backed {
  background: none;
  color: inherit;
  text-decoration: underline 2px var(--primary-soft-hover);
  text-underline-offset: 4px;
}
```

Inside the Motion media query:

```css
  .cite-preview {
    animation: pop var(--dur-base) var(--ease-spring) both;
  }

  mark.answer-backed {
    transition: text-decoration-color var(--dur-base) ease;
  }
```

Because the backed sentence uses `<mark>`, the reveal scroll in `ChatView.tsx` (`mark.answer-hit`) is unaffected: it asks for the `answer-hit` class only.

- [ ] **Step 8: Run all UI tests**

Run: `npm --prefix ui test`
Expected: PASS. The chat tests that click chips still pass, because `onCite` keeps its behavior.

- [ ] **Step 9: Look**

In the preview, hover a chip: after a short pause, check that the passage card appears and the sentence before the chip is underlined. Then check that:
- moving onto the card keeps it open;
- Esc closes it;
- Tab to a chip shows it too;
- clicking opens the source panel as before.

- [ ] **Step 10: Commit**

```bash
git add ui/src/CitePreview.tsx ui/src/CitePreview.test.tsx ui/src/AnswerText.tsx ui/src/ChatView.tsx ui/src/styles.css
git commit -m "feat(ui): preview a citation's passage and underline the sentence it backs"
```

---

### Task 6: Command palette and shortcuts

**Files:**
- Create: `ui/src/palette.ts`, `ui/src/palette.test.ts`, `ui/src/focus.ts`
- Modify: `ui/src/ChatSearch.tsx` (becomes the palette; the file name stays)
- Modify: `ui/src/App.tsx` (the shortcut handler ~300, `<ChatSearch>` ~542, the search button ~362)
- Modify: `ui/src/ChatView.tsx` (Ctrl+L and Ctrl+\)
- Modify: `ui/src/App.test.tsx` (the Ctrl+K test), `ui/src/strings/en.ts`, `ui/src/strings/th.ts`, `ui/src/styles.css`

**Interfaces:**
- Produces:
  - `type PaletteGroup = "chats" | "projects" | "settings" | "actions"`
  - `type PaletteItem = { id: string; group: PaletteGroup; label: string; detail?: string; keys?: string; run: () => void }`
  - `GROUPS: PaletteGroup[]`, `PER_GROUP = 8`
  - `matchScore(query: string, label: string): number | null`
  - `rankItems(query: string, items: PaletteItem[]): PaletteItem[]`
  - `focusComposer(): boolean` in `focus.ts`. Task 8 uses it.

- [ ] **Step 1: Write the failing tests** (`ui/src/palette.test.ts`)

```ts
import { describe, expect, it } from "vitest";
import { matchScore, type PaletteItem, PER_GROUP, rankItems } from "./palette";

const item = (group: PaletteItem["group"], label: string): PaletteItem => ({ id: `${group}:${label}`, group, label, run: () => {} });

describe("matchScore", () => {
  it("matches the query's letters in order, any case", () => {
    expect(matchScore("stl", "Style")).not.toBeNull();
    expect(matchScore("lts", "Style")).toBeNull();
  });

  it("ranks a prefix over a contiguous match over a scattered one", () => {
    const prefix = matchScore("set", "Settings")!;
    const inside = matchScore("set", "Reset view")!;
    const scattered = matchScore("set", "Switch theme")!;
    expect(prefix).toBeLessThan(inside);
    expect(inside).toBeLessThan(scattered);
  });

  it("matches Thai text", () => {
    expect(matchScore("ตั้ง", "การตั้งค่า")).not.toBeNull();
  });

  it("matches everything with an empty query", () => {
    expect(matchScore("  ", "Anything")).toBe(0);
  });
});

describe("rankItems", () => {
  it("keeps the group order, best first, at most 8 a group", () => {
    const items = [
      item("actions", "New chat"),
      ...Array.from({ length: 10 }, (_, i) => item("projects", `Project ${i}`)),
      item("settings", "AI model"),
    ];
    const ranked = rankItems("", items);
    expect(ranked.filter((i) => i.group === "projects")).toHaveLength(PER_GROUP);
    expect(ranked.map((i) => i.group)).toEqual([...Array(PER_GROUP).fill("projects"), "settings", "actions"]);
  });

  it("drops what does not match", () => {
    expect(rankItems("model", [item("settings", "AI model"), item("settings", "Style")]).map((i) => i.label)).toEqual(["AI model"]);
  });
});
```

- [ ] **Step 2: Run them to see them fail**

Run: `npm --prefix ui test -- palette`
Expected: FAIL (no `./palette`).

- [ ] **Step 3: Implement `ui/src/palette.ts`**

```ts
export type PaletteGroup = "chats" | "projects" | "settings" | "actions";

export type PaletteItem = {
  id: string;
  group: PaletteGroup;
  label: string;
  /** A second line, e.g. the project of a chat or the text a search matched. */
  detail?: string;
  /** The shortcut that does the same, shown at the end of the row (e.g. "Ctrl+N"). */
  keys?: string;
  run: () => void;
};

/** The order the groups are listed in. */
export const GROUPS: PaletteGroup[] = ["chats", "projects", "settings", "actions"];
export const PER_GROUP = 8;

/**
 * How well `label` matches `query`, lower is better: a prefix, then a contiguous match, then the
 * query's characters in order with gaps. Null when they do not all appear in order.
 */
export function matchScore(query: string, label: string): number | null {
  const q = query.trim().toLocaleLowerCase();
  if (!q) return 0;
  const l = label.toLocaleLowerCase();
  const at = l.indexOf(q);
  if (at === 0) return 0;
  if (at > 0) return 1 + at / 1000;
  let from = 0;
  let gaps = 0;
  for (const ch of q) {
    const i = l.indexOf(ch, from);
    if (i < 0) return null;
    if (from > 0) gaps += i - from;
    from = i + ch.length;
  }
  return 2 + gaps;
}

/** The items that match, group by group in GROUPS order, best first, at most PER_GROUP each. */
export function rankItems(query: string, items: PaletteItem[]): PaletteItem[] {
  return GROUPS.flatMap((group) =>
    items
      .map((item, order) => ({ item, order, score: item.group === group ? matchScore(query, item.label) : null }))
      .filter((row): row is { item: PaletteItem; order: number; score: number } => row.score !== null)
      .sort((a, b) => a.score - b.score || a.order - b.order)
      .slice(0, PER_GROUP)
      .map((row) => row.item),
  );
}
```

And `ui/src/focus.ts`:

```ts
/** Put the cursor in the question box; false when there is none to focus (Settings, first run). */
export function focusComposer(): boolean {
  const box = document.querySelector<HTMLTextAreaElement>(".composer-card textarea");
  if (!box || box.disabled) return false;
  box.focus();
  return true;
}
```

- [ ] **Step 4: Run them**

Run: `npm --prefix ui test -- palette`
Expected: PASS.

- [ ] **Step 5: Strings**

`ui/src/strings/en.ts`. Change these existing keys:

```ts
  "search.open": "Search (Ctrl+K)",
  "search.title": "Search",
  "search.placeholder": "Search chats, projects, settings, and actions…",
```

Add these keys:

```ts
  "palette.chats": "Chats",
  "palette.projects": "Projects",
  "palette.settings": "Settings",
  "palette.actions": "Actions",
  "palette.themeDark": "Switch to dark theme",
  "palette.themeLight": "Switch to light theme",
```

`ui/src/strings/th.ts`. Change these existing keys:

```ts
  "search.open": "ค้นหา (Ctrl+K)",
  "search.title": "ค้นหา",
  "search.placeholder": "ค้นหาแชท โปรเจกต์ การตั้งค่า และคำสั่ง…",
```

Add these keys:

```ts
  "palette.chats": "แชท",
  "palette.projects": "โปรเจกต์",
  "palette.settings": "การตั้งค่า",
  "palette.actions": "คำสั่ง",
  "palette.themeDark": "เปลี่ยนเป็นธีมมืด",
  "palette.themeLight": "เปลี่ยนเป็นธีมสว่าง",
```

- [ ] **Step 6: Turn `ChatSearch` into the palette**

Change its `Props`:

```tsx
type Props = {
  /** Every chat, newest activity first: the recent ones show before anything is typed. */
  chats: Chat[];
  projects: Project[];
  onOpen: (id: number) => void;
  onOpenProject: (id: number) => void;
  onOpenSettings: (tab: SettingsTab) => void;
  /** New chat, New project, Switch theme: built by the app, which can run them. */
  actions: PaletteItem[];
  onClose: () => void;
};
```

Keep the chat search as it is (`found`, `failed`, the debounce, `seq`). Replace `rows`, `open`, `onKeyDown` and the list markup with the code below. `SETTINGS_TABS` is `["model", "general", "style"]`, the Task 7 order.

```tsx
const SETTINGS_TABS: SettingsTab[] = ["model", "general", "style"];

  const chatRows: ChatMatch[] = found ?? chats.slice(0, RECENT).map((chat) => ({ ...chat, match: null }));
  const chatItems: PaletteItem[] = chatRows.slice(0, PER_GROUP).map((chat) => ({
    id: `chat:${chat.id}`,
    group: "chats",
    label: chat.title || t("chatList.untitled"),
    detail: chat.match ?? projects.find((p) => p.id === chat.project_id)?.name,
    run: () => onOpen(chat.id),
  }));
  const others: PaletteItem[] = [
    ...projects.map((project): PaletteItem => ({
      id: `project:${project.id}`,
      group: "projects",
      label: project.name,
      detail: project.folder_path,
      run: () => onOpenProject(project.id),
    })),
    ...SETTINGS_TABS.map((tab): PaletteItem => ({
      id: `settings:${tab}`,
      group: "settings",
      label: t(`settings.tab.${tab}`),
      keys: tab === "model" ? "Ctrl+," : undefined,
      run: () => onOpenSettings(tab),
    })),
    ...actions,
  ];
  // The core already searched the chats (titles and messages); the rest is matched here.
  const rows = [...chatItems, ...rankItems(wanted, others)];
  useEffect(() => setActive(0), [found, wanted]);

  function run(row: PaletteItem | undefined) {
    if (!row) return;
    onClose();
    row.run();
  }

  function onKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const step = event.key === "ArrowDown" ? 1 : -1;
      setActive((i) => (rows.length ? (i + step + rows.length) % rows.length : 0));
    } else if (event.key === "Enter" && !event.nativeEvent.isComposing) {
      event.preventDefault();
      run(rows[active]);
    }
  }

  const optionId = (row: PaletteItem) => `palette-${row.id.replace(/[^\w-]/g, "-")}`;
  const ICONS = { chats: MessageSquare, projects: Folder, settings: SlidersHorizontal, actions: Zap };
```

Imports: `Folder`, `SlidersHorizontal`, `Zap` from `lucide-react`; `GROUPS`, `PER_GROUP`, `type PaletteItem`, `rankItems` from `./palette`; `SettingsTab` from `./types`.

The list. Keep the existing title, field, failed line and foot, and replace the `<ul>`:

```tsx
      {rows.length === 0 ? (
        <p className="chat-search-empty">{t("search.none", { query: wanted })}</p>
      ) : (
        <ul id="chat-search-results" className="chat-search-results" role="listbox" aria-label={t("search.title")}>
          {GROUPS.filter((group) => rows.some((row) => row.group === group)).map((group) => (
            <li key={group} role="presentation">
              <p className="palette-group" aria-hidden="true">
                {group === "chats" && found === null ? t("search.recent") : t(`palette.${group}`)}
              </p>
              <ul role="presentation">
                {rows.map((row, i) => {
                  if (row.group !== group) return null;
                  const Icon = ICONS[row.group];
                  return (
                    <li
                      key={row.id}
                      id={optionId(row)}
                      role="option"
                      aria-selected={i === active}
                      className={i === active ? "active" : undefined}
                      onMouseMove={() => setActive(i)}
                      onClick={() => run(row)}
                    >
                      <Icon size={15} aria-hidden="true" />
                      <span className="chat-search-text">
                        <span className="chat-search-row-head">
                          <span className="chat-search-name">{row.label}</span>
                        </span>
                        {row.detail && <span className="chat-search-match">{row.detail}</span>}
                      </span>
                      {row.keys && <kbd>{row.keys}</kbd>}
                    </li>
                  );
                })}
              </ul>
            </li>
          ))}
        </ul>
      )}
```

Set `aria-activedescendant={rows[active] ? optionId(rows[active]) : undefined}` on the input. Delete the separate "Recent chats" `<p className="chat-search-label">` line. Keep the failed message: `{failed && <p className="chat-search-label">{t("search.failed")}</p>}`.

`chat-search-project` no longer exists: a chat's project is now its `detail` line.

- [ ] **Step 7: The app's side**

In `ui/src/App.tsx`:

```tsx
import { focusComposer } from "./focus";
import type { PaletteItem } from "./palette";
```

Next to the other handlers, build the actions:

```tsx
  const dark = document.documentElement.dataset.theme === "dark";
  const paletteActions: PaletteItem[] = [
    { id: "action:new-chat", group: "actions", label: t("app.newChat"), keys: "Ctrl+N", run: newChat },
    {
      id: "action:new-project",
      group: "actions",
      label: t("app.newProject"),
      run: () => setDialog({ kind: "newProject" }),
    },
    {
      id: "action:theme",
      group: "actions",
      label: dark ? t("palette.themeLight") : t("palette.themeDark"),
      run: () => void update({ theme: dark ? "light" : "dark" }),
    },
  ];
```

`update` comes from `useSettings()`. Check how `App` reads `settings` (it uses `settings.mcp_enabled`) and destructure `update` from the same call.

`<ChatSearch>` gets:

```tsx
          onOpenProject={(id) => {
            setSearching(false);
            transition(() => {
              setProjectId(id);
              setView("chat");
            });
          }}
          onOpenSettings={(tab) => {
            setSearching(false);
            openSettings(tab);
          }}
          actions={paletteActions}
```

The shortcut handler:

```tsx
  // Ctrl+K opens the palette, Ctrl+N starts a chat and Ctrl+, opens Settings, wherever focus is.
  // The physical key decides, so a Thai keyboard layout works too. Ctrl+L and Ctrl+\ belong to
  // the chat (ChatView).
  shortcut.current = (event) => {
    if (!(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey) return;
    if (event.code !== "KeyK" && event.code !== "KeyN" && event.code !== "Comma") return;
    event.preventDefault(); // Ctrl+N would open a new window
    if (dialog || deleting || searching) return;
    if (event.code === "Comma") return openSettings("model"); // also while an answer is written
    if (busy || !projects?.length) return;
    if (event.code === "KeyK") setSearching(true);
    else newChat();
  };
```

The sidebar search button: `disabled={busy}`. It no longer needs chats to exist.

- [ ] **Step 8: Ctrl+L and Ctrl+\ in `ChatView.tsx`**

Import `focusComposer` from `./focus`. After the `cards`, `lastAnswer` and `openSource` definitions, add:

```tsx
  // Ctrl+L puts the cursor in the question box and Ctrl+\ shows or hides the sources, also while
  // an answer is written. Not under a dialog, and not while Settings covers the chat.
  const toggleSources = useRef(() => {});
  toggleSources.current = () => {
    if (cards.length) return setCards([]);
    const source = lastAnswer?.sources[0];
    if (lastAnswer && source) openSource(lastAnswer.id, source);
  };
  useEffect(() => {
    if (!visible) return;
    function onKeyDown(event: KeyboardEvent) {
      if (!(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey) return;
      if (event.code !== "KeyL" && event.code !== "Backslash") return;
      if (document.querySelector('[role="dialog"]')) return;
      event.preventDefault();
      if (event.code === "KeyL") focusComposer();
      else toggleSources.current();
    }
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [visible]);
```

The effect is a hook. Place it above the first `return` of `ChatView`, but after `lastAnswer` is defined. If `lastAnswer` is computed after an early return, move the toggle's reads into the ref body, which runs at key time.

- [ ] **Step 9: Update and extend `App.test.tsx`**

In "searches the chats with Ctrl+K …":
- the title is now `"Search"`;
- `.chat-search-project` is gone. Replace the project assertion with
  `expect(document.querySelector(".chat-search-match")?.textContent).toBe("…the monthly rent is 18,500 baht…")`.

The search result's chat row still opens on Enter: it is the first row, since chats come first.

Add:

```tsx
  it("opens Settings on the AI model tab with Ctrl+, even while nothing else can start", async () => {
    withChats();
    view = await mount(<App />);
    expect((await ctrl("Comma", ",")).defaultPrevented).toBe(true);
    expect(view.container.querySelector('[role="tab"][aria-selected="true"]')?.textContent).toBe("AI model");
  });

  it("finds a setting in the palette and opens it", async () => {
    withChats();
    view = await mount(<App />);
    await ctrl("KeyK", "k");
    const input = document.querySelector<HTMLInputElement>(".chat-search-field input");
    await typeInto(input, "style");
    await press(input, "Enter");
    expect(dialog()).toBeNull();
    expect(view.container.querySelector('[role="tab"][aria-selected="true"]')?.textContent).toBe("Style");
  });
```

Typing "style" also starts the debounced chat search. Add a route to `withChats` for this test:

`withChats({ "GET /api/chats/search?q=style": () => json({ chats: [] }) })`.

Before the 150 ms debounce runs, the chat rows are still the recent ones, so "Style" is not the first row yet. Press Enter only after waiting for the search: `await act(async () => { await new Promise((r) => setTimeout(r, 200)); }); await settle();`. Then the settings row is the first one.

- [ ] **Step 10: Styles**

```css
.palette-group {
  margin: 10px 12px 4px;
  color: var(--muted);
  font-size: 11px;
  font-weight: 600;
  letter-spacing: 0.06em;
  text-transform: uppercase;
}

.chat-search-results ul {
  margin: 0;
  padding: 0;
  list-style: none;
}

.chat-search-results kbd {
  margin-left: auto;
  padding: 1px 6px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--muted);
  font-size: 11px;
}
```

- [ ] **Step 11: Run all UI tests**

Run: `npm --prefix ui test`
Expected: PASS.

- [ ] **Step 12: Look**

In the preview:
- Ctrl+K opens grouped results, and typing filters them;
- Enter runs the selected row;
- Ctrl+L focuses the question box;
- Ctrl+\ opens the last answer's first source and closes it again;
- Ctrl+, opens Settings.

Repeat with the Windows Thai keyboard layout active.

- [ ] **Step 13: Commit**

```bash
git add ui/src/palette.ts ui/src/palette.test.ts ui/src/focus.ts ui/src/ChatSearch.tsx ui/src/App.tsx ui/src/ChatView.tsx ui/src/App.test.tsx ui/src/strings/en.ts ui/src/strings/th.ts ui/src/styles.css
git commit -m "feat(ui): Ctrl+K command palette, and Ctrl+L, Ctrl+\\ and Ctrl+, shortcuts"
```

---

### Task 7: Model-first settings with an Advanced section

**Files:**
- Modify: `ui/src/SettingsPage.tsx:8` (tab order), `ui/src/App.tsx:68` and `:413` (default tab)
- Modify: `ui/src/SettingsModel.tsx`, `ui/src/SettingsLocal.tsx` (move the import UI into an exported `ImportModel`)
- Modify: `ui/src/SettingsPage.test.tsx`, `ui/src/strings/en.ts`, `ui/src/strings/th.ts`, `ui/src/styles.css`

**Interfaces:**
- Produces:
  - `export function ImportModel({ refresh }: Pick<ModelsApi, "refresh">)` in `SettingsLocal.tsx`
  - `ADVANCED_KEY = "tamra.settings.advanced"` in `SettingsModel.tsx`

- [ ] **Step 1: Write the failing tests** (append to the `describe` in `ui/src/SettingsPage.test.tsx`)

Read the file's `Harness` and its `render` helper first, and use them to mount `SettingsPage` on the model tab. The `render({ tab: "model" })` call below stands for that helper. Rename it if the file calls it something else.

```tsx
  it("lists AI model as the first tab", async () => {
    await render({ tab: "model" });
    const tabs = [...document.querySelectorAll('[role="tab"]')].map((tab) => tab.textContent);
    expect(tabs).toEqual(["AI model", "General", "Style"]);
  });

  it("keeps the search, ranking, OCR, context and import settings under Advanced, closed at first", async () => {
    localStorage.removeItem("tamra.settings.advanced");
    await render({ tab: "model" });
    const advanced = document.querySelector<HTMLDetailsElement>("details.settings-advanced")!;
    expect(advanced.open).toBe(false);
    expect(advanced.querySelector("summary")?.textContent).toBe("Advanced");
    expect(advanced.textContent).toContain("Search model");
    expect(advanced.textContent).toContain("Import model file…");
  });

  it("remembers whether Advanced is open", async () => {
    localStorage.setItem("tamra.settings.advanced", "1");
    await render({ tab: "model" });
    const advanced = document.querySelector<HTMLDetailsElement>("details.settings-advanced")!;
    expect(advanced.open).toBe(true);
    await act(async () => {
      advanced.open = false;
      advanced.dispatchEvent(new Event("toggle"));
    });
    expect(localStorage.getItem("tamra.settings.advanced")).toBe("0");
  });
```

- [ ] **Step 2: Run them to see them fail**

Run: `npm --prefix ui test -- SettingsPage`
Expected: the three new tests FAIL.

- [ ] **Step 3: Tab order and default**

- `ui/src/SettingsPage.tsx:8`: `const TABS: SettingsTab[] = ["model", "general", "style"];`. Update its doc comment to "three tabs (AI model, General, Style)".
- `ui/src/App.tsx:68`: `useState<SettingsTab>("model")`.
- The sidebar Settings button: `openSettings("model")`. The MCP badge keeps `"general"`.

- [ ] **Step 4: Move the import UI out of `SettingsLocal`**

In `ui/src/SettingsLocal.tsx`, create `export function ImportModel({ refresh }: Pick<ModelsApi, "refresh">)` and move into it:
- the `typing`, `path`, `importing`, `note` states;
- `importPath`, `chooseFile`, `submitPath`;
- the JSX from `<div className="import-row">` through the `{note && …}` paragraph, wrapped in a fragment.

It needs `useT()` and the same imports. `SettingsLocal` no longer renders that JSX.

- [ ] **Step 5: The Advanced section in `SettingsModel.tsx`**

```tsx
export const ADVANCED_KEY = "tamra.settings.advanced";

function advancedWasOpen(): boolean {
  try {
    return localStorage.getItem(ADVANCED_KEY) === "1";
  } catch {
    return false; // storage unavailable
  }
}
```

In the component: `const [advanced, setAdvanced] = useState(advancedWasOpen);`. The returned JSX becomes:

```tsx
    <>
      <Section title={t("settings.aiMode")}>{/* the mode cards, unchanged */}</Section>
      {settings.mode === "api" ? <SettingsCloud /> : <SettingsLocal {...modelsApi} />}
      <details
        className="settings-advanced"
        open={advanced}
        onToggle={(event) => {
          const open = event.currentTarget.open;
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
```

Strings: `"settings.advanced": "Advanced"` in en, `"settings.advanced": "ขั้นสูง"` in th.

- [ ] **Step 6: Card look for sections, and the Advanced summary**

```css
.settings-section {
  margin-top: 16px;
  padding: 16px 18px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--surface);
}

.settings-advanced {
  margin-top: 16px;
}

.settings-advanced > summary {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 2px;
  color: var(--muted);
  font-weight: 600;
  cursor: pointer;
  list-style: none;
}

.settings-advanced > summary::before {
  content: "›";
  display: inline-block;
  font-size: 16px;
  transition: transform var(--dur-fast) var(--ease-out);
}

.settings-advanced[open] > summary::before {
  transform: rotate(90deg);
}
```

Check the existing `.settings-section` rule first: `grep -n "^\.settings-section" ui/src/styles.css`. Merge into it rather than adding a second rule.

- [ ] **Step 7: Run the tests and fix the ones that assumed the old order**

Run: `npm --prefix ui test`

Fix the failing tests to match the new behavior and change nothing else in them:
- tests that expected "General" as the first or default tab;
- tests that looked for the search model rows or the import button. Open Advanced first by setting `localStorage.setItem("tamra.settings.advanced", "1")` before mounting.

Expected: all PASS.

- [ ] **Step 8: Look, then commit**

In the preview, Settings opens on AI model, with Local/Cloud then the model list. Advanced opens and stays open after a reload.

```bash
git add ui/src/SettingsPage.tsx ui/src/App.tsx ui/src/SettingsModel.tsx ui/src/SettingsLocal.tsx ui/src/SettingsPage.test.tsx ui/src/strings/en.ts ui/src/strings/th.ts ui/src/styles.css
git commit -m "feat(ui): settings open on the AI model, with rarer options under Advanced"
```

---

### Task 8: First-run guide

**Files:**
- Create: `ui/src/firstRun.ts`, `ui/src/firstRun.test.ts`
- Modify: `ui/src/Welcome.tsx`, `ui/src/App.tsx` (~460, plus an `onboarding` state)
- Modify: `ui/src/App.test.tsx` (the first-run test), `ui/src/strings/en.ts`, `ui/src/strings/th.ts`, `ui/src/styles.css`

**Interfaces:**
- Consumes:
  - `useModels`, `activeLocal`, `isDownloading`, `percent` from `ui/src/models.ts`
  - `formatSize` from `ui/src/SettingsLocal.tsx`
  - `focusComposer` from Task 6
- Produces:
  - `type FirstRunStep = "folder" | "model" | "indexing" | "ready"`
  - `firstRunStep(project, models, settings): FirstRunStep`
  - `modelReady(models, settings): boolean`
  - `nextDownload(models): ModelStatus | null`

- [ ] **Step 1: Write the failing tests** (`ui/src/firstRun.test.ts`)

```ts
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

  it("does not decide the model step before the models are known", () => {
    expect(firstRunStep(project, null, local)).toBe("ready");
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
});
```

- [ ] **Step 2: Run them to see them fail**

Run: `npm --prefix ui test -- firstRun`
Expected: FAIL (no `./firstRun`).

- [ ] **Step 3: Implement `ui/src/firstRun.ts`**

```ts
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

/** What to download next: the search model first, then the recommended AI model; null if none. */
export function nextDownload(models: ModelsInfo): ModelStatus | null {
  if (!models.embedding.installed) return models.embedding;
  const { entry, imported } = activeLocal(models);
  if (imported || entry?.installed) return null;
  const pick = recommended(models);
  return pick && !pick.installed ? pick : null;
}

/** Where the first-run guide is. Without the models list yet, the model step is not shown. */
export function firstRunStep(project: Project | null, models: ModelsInfo | null, settings: ModeAndKey): FirstRunStep {
  if (!project) return "folder";
  if (models && !modelReady(models, settings)) return "model";
  const { pending, indexing } = project.index.counts;
  return pending + indexing > 0 || project.index.current !== null ? "indexing" : "ready";
}
```

- [ ] **Step 4: Run them**

Run: `npm --prefix ui test -- firstRun`
Expected: PASS.

- [ ] **Step 5: Strings**

`en.ts`:

```ts
  "welcome.step.folder": "Folder",
  "welcome.step.model": "Model",
  "welcome.step.index": "Indexing",
  "welcome.modelTitle": "Download the AI model",
  "welcome.modelText": "Tamra answers on this computer. The model that fits it best is {name} ({size}).",
  "welcome.searchFirst": "The search model ({size}) comes first.",
  "welcome.download": "Download",
  "welcome.downloading": "Downloading {name} · {percent}%",
  "welcome.useCloud": "Use a cloud API instead",
  "welcome.indexTitle": "Reading your documents",
  "welcome.indexText": "{indexed} of {total} files ready",
  "welcome.readyTitle": "Your documents are ready",
  "welcome.askFirst": "Ask your first question",
```

`th.ts`:

```ts
  "welcome.step.folder": "โฟลเดอร์",
  "welcome.step.model": "โมเดล",
  "welcome.step.index": "จัดทำดัชนี",
  "welcome.modelTitle": "ดาวน์โหลดโมเดล AI",
  "welcome.modelText": "Tamra ตอบคำถามบนเครื่องนี้ โมเดลที่เหมาะกับเครื่องนี้ที่สุดคือ {name} ({size})",
  "welcome.searchFirst": "จะดาวน์โหลดโมเดลค้นหา ({size}) ก่อน",
  "welcome.download": "ดาวน์โหลด",
  "welcome.downloading": "กำลังดาวน์โหลด {name} · {percent}%",
  "welcome.useCloud": "ใช้ Cloud API แทน",
  "welcome.indexTitle": "กำลังอ่านเอกสารของคุณ",
  "welcome.indexText": "พร้อมแล้ว {indexed} จาก {total} ไฟล์",
  "welcome.readyTitle": "เอกสารของคุณพร้อมแล้ว",
  "welcome.askFirst": "ถามคำถามแรก",
```

- [ ] **Step 6: Rewrite `ui/src/Welcome.tsx`**

```tsx
import { AlignLeft, Check, Folder, Lock } from "lucide-react";
import { useEffect, useState } from "react";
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
  /** The guide is over: the chat takes its place and the question box gets the cursor. */
  onDone: () => void;
};

/** First run: choose a folder, get the model, watch the indexing, then ask. */
export default function Welcome({ project, onChoose, onOpenSettings, onDone }: Props) {
  const t = useT();
  return (
    <div className="hero">
      <img className="hero-tile" src={logo} alt="" />
      <h1>{t("welcome.title")}</h1>
      <p className="hero-sub">{t("welcome.subtitle")}</p>
      {project ? (
        <Setup project={project} onOpenSettings={onOpenSettings} onDone={onDone} />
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

/** The three steps as dots on a line; `at` is the current one (0-based). */
function Rail({ at }: { at: number }) {
  const t = useT();
  return (
    <ol className="first-run-rail">
      {STEPS.map((step, i) => (
        <li key={step} className={i < at ? "done" : i === at ? "current" : undefined} aria-current={i === at ? "step" : undefined}>
          {t(`welcome.step.${step}`)}
        </li>
      ))}
    </ol>
  );
}

function Setup({ project, onOpenSettings, onDone }: Omit<Props, "onChoose"> & { project: Project }) {
  const t = useT();
  const { settings } = useSettings();
  const { models, refresh } = useModels(settings);
  const [error, setError] = useState<string | null>(null);
  const step: FirstRunStep = firstRunStep(project, models, settings);
  const downloading = models ? [models.embedding, ...models.local].find(isDownloading) ?? null : null;
  const next = models ? nextDownload(models) : null;

  // Progress once a second while a model downloads; then the next one starts on its own.
  useEffect(() => {
    if (!downloading) return;
    const timer = window.setInterval(() => void refresh(), POLL_MS);
    return () => window.clearInterval(timer);
  }, [downloading, refresh]);
  const [started, setStarted] = useState(false);
  useEffect(() => {
    if (started && !downloading && next) void download();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- only when a download ends
  }, [started, downloading?.id, next?.id]);

  async function download() {
    if (!next) return;
    setError(null);
    setStarted(true);
    try {
      await api("POST", `/api/models/${next.id}/download`);
    } catch (e) {
      setError((e as Error).message);
    }
    await refresh();
  }

  if (step === "model" && models) {
    const pick = recommended(models);
    return (
      <div className="add-card">
        <Rail at={1} />
        <h2>{t("welcome.modelTitle")}</h2>
        {pick && <p>{t("welcome.modelText", { name: pick.name, size: formatSize(pick.size, t) })}</p>}
        {!models.embedding.installed && (
          <p className="first-run-note">{t("welcome.searchFirst", { size: formatSize(models.embedding.size, t) })}</p>
        )}
        {downloading ? (
          <div className="progress" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent(downloading)}>
            <div className="progress-fill" style={{ width: `${percent(downloading)}%` }} />
          </div>
        ) : (
          <button type="button" className="btn primary" onClick={() => void download()} disabled={!next}>
            {t("welcome.download")}
          </button>
        )}
        {downloading && (
          <p className="first-run-note" role="status">
            {t("welcome.downloading", { name: downloading.name, percent: percent(downloading) })}
          </p>
        )}
        {error && (
          <p className="field-error" role="alert">
            {error}
          </p>
        )}
        <button type="button" className="link-button" onClick={() => onOpenSettings("model")}>
          {t("welcome.useCloud")}
        </button>
      </div>
    );
  }

  const { indexed, pending, indexing, failed, skipped } = project.index.counts;
  const total = indexed + pending + indexing + failed + skipped;
  return (
    <div className="add-card">
      <Rail at={step === "ready" ? 3 : 2} />
      <h2>{step === "ready" ? t("welcome.readyTitle") : t("welcome.indexTitle")}</h2>
      {total > 0 && (
        <div className="progress" role="progressbar" aria-valuemin={0} aria-valuemax={total} aria-valuenow={indexed}>
          <div className="progress-fill" style={{ width: `${(indexed / total) * 100}%` }} />
        </div>
      )}
      {total > 0 && <p className="first-run-note">{t("welcome.indexText", { indexed, total })}</p>}
      <button type="button" className="btn primary" onClick={onDone} disabled={step !== "ready"}>
        {t("welcome.askFirst")}
      </button>
    </div>
  );
}
```

Before using `link-button`, confirm the class exists: `grep -n "^\.link-button" ui/src/styles.css`. If it does not, use the class the app already uses for text-style buttons (for example `btn`), and do not add a new style.

- [ ] **Step 7: Keep the guide up in `App.tsx` until it is done**

```tsx
  // The first-run guide stays until "Ask your first question", even after the project exists.
  const [onboarding, setOnboarding] = useState(false);
  useEffect(() => {
    if (projects?.length === 0) setOnboarding(true);
  }, [projects]);
```

Replace the Welcome branch:

```tsx
          ) : projects.length === 0 || onboarding ? (
            <Welcome
              project={projects[0] ?? null}
              onChoose={() => setDialog({ kind: "newProject" })}
              onOpenSettings={openSettings}
              onDone={() => {
                transition(() => setOnboarding(false));
                requestAnimationFrame(() => focusComposer());
              }}
            />
          ) : (
```

The project list refreshes while indexing runs (`projectsApi`), so `project.index.counts` stays live. Check `ui/src/projects.ts` for its polling. If it only polls while indexing is busy, that is enough.

- [ ] **Step 8: Styles**

```css
.first-run-rail {
  display: flex;
  gap: 18px;
  justify-content: center;
  margin: 0 0 14px;
  padding: 0;
  color: var(--muted);
  font-size: 12px;
  list-style: none;
}

.first-run-rail li {
  display: flex;
  align-items: center;
  gap: 6px;
}

.first-run-rail li::before {
  content: "";
  width: 8px;
  height: 8px;
  border: 1.5px solid var(--border-strong);
  border-radius: 50%;
}

.first-run-rail li.done::before {
  border-color: var(--primary);
  background: var(--primary);
}

.first-run-rail li.current {
  color: var(--primary-ink);
  font-weight: 600;
}

.first-run-rail li.current::before {
  border-color: var(--primary);
}

.first-run-note {
  color: var(--muted);
  font-size: 13px;
}
```

- [ ] **Step 9: Update and extend `App.test.tsx`**

The existing "welcomes a first run and asks for a project" test still passes: no project means no models request.

Add:

```tsx
  it("keeps the guide after the project is made, until the first question is asked", async () => {
    const empty = { ...contracts, index: { ...idle, counts: { pending: 0, indexing: 0, indexed: 2, failed: 0, skipped: 0 } } };
    let list: (typeof contracts)[] = [];
    mockFetch({
      "GET /api/projects": () => json({ projects: list }),
      "GET /api/chats": () => json({ chats: [] }),
      "GET /api/highlights": () => json({ highlights: [] }),
      "GET /api/models": () => json(modelsInfo()),
    });
    view = await mount(<App />);
    expect(view.container.textContent).toContain("Add your first project");
    list = [empty];
    // A refresh of the project list, as after "Create project" (use the helper the dialog calls).
    await act(async () => {
      window.dispatchEvent(new Event("focus"));
    });
    await settle();
    expect(view.container.textContent).toContain("Your documents are ready");
    await click(buttonByText(view.container, "Ask your first question"));
    expect(view.container.querySelector(".composer-card textarea")).not.toBeNull();
  });
```

Import `modelsInfo` from `./test-models` and `buttonByText` from `./test-utils` if they are not imported yet. If the project list does not refresh on window focus, follow the existing "creates a project" flow in `App.test.tsx` instead: open the New project dialog, submit it with a `POST /api/projects` route, then refetch. Copy the routes that test uses.

- [ ] **Step 10: Run all UI tests**

Run: `npm --prefix ui test`
Expected: PASS.

- [ ] **Step 11: Look at a real first run**

Point `TAMRA_DATA_DIR` at a fresh folder (the `tamra-core-splash` launch config does this). Start it with the UI and walk through the guide: Choose a folder → the model step. If `.models` already has the models, the step is skipped → indexing with progress → ready → "Ask your first question" puts the cursor in the composer.

- [ ] **Step 12: Commit**

```bash
git add ui/src/firstRun.ts ui/src/firstRun.test.ts ui/src/Welcome.tsx ui/src/App.tsx ui/src/App.test.tsx ui/src/strings/en.ts ui/src/strings/th.ts ui/src/styles.css
git commit -m "feat(ui): a three-step first run: folder, model, indexing"
```

---

### Task 9: Full check and the packaged app

**Files:**
- Modify: `docs/superpowers/specs/2026-12-07-rust-redesign-ui-design.md`, only if something was built differently from what it says.

- [ ] **Step 1: All tests and lint**

```powershell
uv run pytest
uv run ruff check
npm --prefix ui test
npm --prefix ui run build
```

Expected: all pass, and the build emits `ui/dist` with the Plex Mono `.woff2` files under `ui/dist/assets`.

- [ ] **Step 2: Browser check, both themes, both motion settings**

With `tamra-core-dev` and `tamra-ui-dev` running, walk each screen in light and dark. Then repeat with reduced motion emulated (DevTools → Rendering → `prefers-reduced-motion: reduce`). Cover:
- the first run;
- a chat with an answer, with chip preview and source panel;
- Ctrl+K;
- Settings (all three tabs and Advanced);
- a dialog and a row menu, opening and closing.

With reduced motion on, nothing moves and nothing is left behind.

- [ ] **Step 3: The packaged app**

```powershell
./scripts/build.ps1
uv run python scripts/exe_smoke.py
```

Expected: the smoke check passes. Open `dist\Tamra\Tamra.exe` once and confirm the fonts load. The CSP allows fonts only from `'self'`, which the bundled files satisfy.

- [ ] **Step 4: Commit any spec touch-ups**

```bash
git add docs/superpowers/specs/2026-12-07-rust-redesign-ui-design.md
git commit -m "docs(spec): match the UI redesign spec to what was built"
```
