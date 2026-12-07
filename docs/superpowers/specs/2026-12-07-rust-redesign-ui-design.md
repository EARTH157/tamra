# Rust redesign, part 1: the UI (look, motion, usability)

Date: 2026-12-07. Status: approved in brainstorming, pending spec review.

## Program context

Tamra moves to Rust in two independent projects:

1. **This spec: UI redesign.** A new "Rust" look, expressive motion and four usability
   changes, built on the existing React/TypeScript UI. It ships on today's Python core.
2. **Later spec: Rust core.** The Python package is ported to Rust, inside a Tauri 2 window
   (WebView2) that keeps the React UI. The Rust core serves the same local HTTP API
   (`127.0.0.1`, `X-Tamra-Token`), so everything in this spec carries over unchanged.

Constraint for this spec, so part 2 stays a drop-in: the UI talks to the core only
through the HTTP API in `ui/src/api.ts`. No new pywebview-specific calls.

## Goals

- A distinct, warm "Rust" visual identity: copper/rust accent and a charcoal sidebar.
- Expressive but fast motion that respects reduced motion.
- A first answer without visiting Settings; citations that are quicker to check; keyboard
  navigation everywhere; settings that put the model choice first.

Non-goals: core/API changes, new settings, shared-element morphs, an animated logo, an
in-app motion setting, a component library or animation library.

## Approach

CSS design tokens plus platform APIs, no new runtime dependency besides one font package.
Tokens live in `ui/src/styles.css`. Page-level transitions use the View Transitions API
(supported by WebView2/Chromium). Components keep their structure. New behavior goes into
the component that already owns it.

## 1. Visual system

### Light palette (default)

| Token | Value | Use |
|---|---|---|
| `--bg` | `#fbf7f2` | Reading area |
| `--surface` | `#ffffff` | Cards, composer, dialogs |
| `--text` | `#221c18` | Body text |
| `--border` | `#e8ddd2` | Hairlines |
| `--sidebar` | `#f3ebe3` | The secondary warm surface it is today (source panel, viewer stage, search results) |
| `--rail` | `#2a2522` | Charcoal app sidebar (new) |
| `--rail-text` | `#e9e1d9` | Sidebar text (new) |
| `--rail-muted` | `#b3a79c` | Sidebar secondary text (new) |
| `--rail-ink` | per accent, the accent's light tone (rust `#f2a77e`) | Accent icons and links in the sidebar (new) |

The sidebar re-scopes the shared tokens (`--text`, `--muted`, `--border`, `--surface`,
`--row-hover`, `--primary-ink`) to its rail values, so everything inside it recolors without
per-component rules. The active chat row is `--primary` with `--on-primary` text. Menus,
dialogs and tooltips opened from inside the sidebar reset those tokens to the page values
(kept on `:root` as `--base-*` copies), so they look the same as everywhere else.

The remaining light tokens (`--muted`, `--faint`, `--border-strong`, `--track`,
`--row-hover`, warning and error colors) are re-derived to sit on the warmer background.
Every text pair must meet 4.5:1.

### Accent "rust"

- Fill `#b7410e`, hover `#9a3609`, ink `#9a3609`, soft `#f6e1d5`, soft hover `#efd0bf`.
  White on the fill is about 5.6:1.
- Source highlight `--highlight` `#f9d9b8`, edge `--highlight-edge` `#b7410e`.
- `rust` replaces the `orange` accent everywhere it is listed: `Accent` and the allowed
  values in `src/tamra/settings.py`, `Accent` in `ui/src/types.ts`, `ACCENTS` in
  `ui/src/SettingsStyle.tsx`, and the `settings.accent.*` strings. When settings are
  loaded, a stored `orange` becomes `rust` (in `settings.py`, so the UI never sees `orange`).
- `rust` becomes the default accent (was `green`). A saved accent is kept, and the accent
  picker stays.

### Dark theme

`--bg` `#151413`, `--rail` and `--sidebar` `#1d1b19` (a step lighter than the page),
`--surface` `#211f1c`, `--border` `#2c2926`, `--text` `#ece6df`, `--muted` `#8f877e`; rust
fill `#b7410e` (the mockup's `#d0602a` fails 4.5:1 under white text), hover `#c24f1d`, ink
`#f2a77e`, soft `#3a2a22`, highlight `#5a4214`. The other accents keep their current dark
values.

### Type

- IBM Plex Sans and IBM Plex Sans Thai stay as the UI and answer fonts.
- Headings use weight 600. Answer text stays 400.
- New: IBM Plex Mono (`@fontsource/ibm-plex-mono`, OFL-1.1, Latin subset, weights 400
  and 500) for file names, page references, citation numbers and keyboard hints.

### Shape and depth

- Radii stay as they are. The composer uses `--radius-lg` and a 1px `--primary` focus ring.
- Shadows keep their shape but use a warm brown base: `rgba(34, 28, 24, …)`.

### Tests

`theme.test.ts` gains the new pairs: `--rail-text`, `--rail-muted` and `--rail-ink` on `--rail`, the rust accent
pairs in both themes, and the highlight against `--text`. Every accent passes 4.5:1.

## 2. Motion system

### Tokens

| Token | Value |
|---|---|
| `--dur-fast` | 120ms (hover, press) |
| `--dur-base` | 220ms (menus, fades) |
| `--dur-slow` | 380ms (panels, pages) |
| `--ease-out` | `cubic-bezier(0.2, 0.8, 0.2, 1)` |
| `--ease-in` | `cubic-bezier(0.4, 0, 1, 1)` |
| `--ease-spring` | a CSS `linear()` curve with about 6% overshoot |

Only `transform` and `opacity` are animated.

### Moments

| Where | Motion |
|---|---|
| Sent question | Rises 10px and fades in, `--ease-spring`, `--dur-slow` |
| Streaming answer | The last block has a short gradient mask at its trailing edge, so new text fades in. Finished blocks do not re-animate. No per-word wrapper elements, so selection and attribution offsets stay exact. |
| Citation chip | Scales 0→1 on `--ease-spring` when it first appears. Lifts 1px on hover. |
| Source panel | Pops in on `--ease-spring` (the existing `source-pop`, retuned). |
| Chat switch, settings tab switch | Cross-fade plus 6px slide (View Transition) |
| Dialogs and menus | Enter with a pop. Exit with a fade and scale through `useExitGhost`. |
| New chats, files, projects in lists | Stagger 30ms, at most 8 items |
| Indexing progress | Width eases to each value. A slow shimmer runs while work is in progress. |
| Buttons | Press scale 0.97, hover tint, `--dur-fast` |

### `useExitGhost`

A hook in a new `ui/src/motion.ts`. Dialogs and menus are unmounted by their parents the
moment they close, so the hook animates a copy instead: when the element unmounts, an inert,
`aria-hidden` clone with `data-state="closing"` is put on `<body>` (dialogs and menus are
`position: fixed`, and the old parent may unmount with them) and removed on `animationend`,
with a 500ms fallback. It
does nothing under reduced motion, and nothing for React StrictMode's simulated unmount
(the node is still connected). Used by `Modal`, `PopMenu` and `RowMenu`. No parent changes.

The same module exports `transition(update)`. It wraps `document.startViewTransition`
and calls `update()` directly when the API is missing or reduced motion is on. It returns a
promise that resolves once the update is on the page (the browser applies it a frame later),
so focus moves wait for it.

### Reduced motion

- All keyframes stay inside `@media (prefers-reduced-motion: no-preference)`.
- With Windows "Animation effects" off, every element renders in its final state.
- View Transitions and `useExitGhost` are skipped, as described above.

## 3. Usability

### 3.1 First run

`Welcome.tsx` becomes a three-step guide in the hero card: **Folder → Model → Indexing**,
with a progress rail.

1. **Folder:** the current folder chooser. It creates the project.
2. **Model:** the model `models/hardware.py` recommends for this computer (from the
   existing models API), with size and a Download button. Progress and verification use
   the existing download API. A "Use a cloud API instead" link opens Settings → AI model.
   The step is skipped when a usable local model, or a configured cloud provider, already
   exists. If the search (embedding) model is missing it downloads first, in this same step.
3. **Indexing:** live progress (files done of total) from the existing index status. When
   done, "Ask your first question" focuses the composer.

In cloud mode the Model step never offers a local chat model: it downloads only a missing
search model and points to Settings → AI model for the key. Downloads start only on a click;
a failed one shows its error and waits for a retry click.

Leaving the guide at any step keeps what was done: the Model and Indexing steps have "Skip
for now", and picking a chat or starting a new one also leaves it. The guide shows again
only while no project exists.

### 3.2 Citations

- **Preview:** hovering or focusing a `[n]` chip shows a popover after 300ms. It holds
  the file name and page (Plex Mono) and the first 280 characters of the passage, from the
  sources already loaded with the message. (Marking the exact quote would need an
  attribution call per hover; the click does that already.) Esc closes it. It stays open
  while the pointer is over it.
- **Backed sentence:** while the preview is open, the sentence ending at that chip gets a
  soft rust underline. The sentence is found with the same citation segments
  `citations.ts` already produces. A "checking" highlight from a click wins over it.
  Scrolling or resizing closes the preview, since it is placed where the chip was.
- **Click / Enter:** opens the source panel as today.
- Chips are reachable with Tab, as now.

### 3.3 Command palette and shortcuts

`ChatSearch.tsx` grows into a palette on Ctrl+K, with grouped results:

- **Chats** (existing search)
- **Projects**
- **Settings** tabs
- **Actions:** New chat, New project, Switch theme

(A Files group was dropped: the core has no route that lists a project's files, and this
spec makes no core changes.)

Matching is case-insensitive subsequence matching, best match first, at most 8 per group.
Chats are the exception: they keep the core's chat search, which also matches what was said
in them, and show the 8 most recent before anything is typed.
Arrow keys move and Enter runs. Each result shows its shortcut, if it has one.

| Shortcut | Action |
|---|---|
| Ctrl+K | Palette (was: chat search) |
| Ctrl+N | New chat (unchanged) |
| Ctrl+L | Focus the composer |
| Ctrl+\ | Toggle the source panel |
| Ctrl+, | Open Settings |

Shortcuts are matched on `event.code`, so other keyboard layouts (Thai) work. None fires
while a dialog is open. Ctrl+K and Ctrl+N also wait while an answer is being written;
Ctrl+L, Ctrl+\ and Ctrl+, work then too.

### 3.4 Settings

- **AI model** becomes the first tab and the default one.
- At the top of AI model: the Local / Cloud choice, then the local model list (or the
  cloud form), as today.
- **Advanced** (collapsed): search model, result ranking, OCR, context window, import
  model file. Its open state is kept in `localStorage`. While the search model is missing it
  stays open, so its Download button is never hidden (that forced state is not saved).
- **General** and **Style** keep their controls, grouped into titled cards.
- No setting is added or removed. No API change.

## Strings

New English and Thai strings go in `ui/src/strings/en.ts` and `th.ts`. Thai copy is
written alongside the English, not machine-translated afterwards.

## Testing

- **Vitest:**
  - `useExitGhost` (ghost with closing state, removed on `animationend`, none under reduced motion or StrictMode)
  - `transition` fallback
  - palette matching and grouping
  - shortcuts by `event.code`, including the guard
  - citation preview open and close, plus sentence lookup
  - first-run step logic (skip rules)
  - Settings default tab and Advanced persistence
  - `orange`→`rust` migration
  - `theme.test.ts` contrast pairs
- **Python:** the `orange`→`rust` accent migration in settings validation.
- **Browser check:** each screen in light and dark, with reduced motion on and off,
  through the preview (`tamra-core-dev` + `tamra-ui-dev`).
- **Packaged app:** `scripts/exe_smoke.py` still passes after `./scripts/build.ps1`.

## Rollout

One branch, landed in this order, each step a working app:

1. Tokens, palette and type
2. Motion system
3. Citations
4. Command palette and shortcuts
5. Settings
6. First run
