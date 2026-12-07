import { type RefObject, useLayoutEffect } from "react";
import { flushSync } from "react-dom";

/** How long a closing copy may stay if its animation never reports an end. */
const EXIT_FALLBACK_MS = 500;

/** Windows' "Animation effects" off (or any reduced-motion preference). */
export function prefersReducedMotion(): boolean {
  return typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

type WithViewTransition = Document & {
  startViewTransition?: (update: () => void) => { updateCallbackDone: Promise<void> };
};

/**
 * Change what the main area shows through a View Transition (a cross-fade and short slide, see
 * styles.css). Where the API is missing or motion is reduced the change happens at once.
 * Resolves once the change is on the page: the browser runs the update a frame later, so code
 * that needs the new elements (focus) waits for this.
 */
export function transition(update: () => void): Promise<void> {
  const doc = document as WithViewTransition;
  if (typeof doc.startViewTransition !== "function" || prefersReducedMotion()) {
    update();
    return Promise.resolve();
  }
  return doc.startViewTransition(() => flushSync(update)).updateCallbackDone;
}

/**
 * Animate an element out after React has removed it. Dialogs and menus are unmounted by their
 * parents the moment they close, so an inert copy with data-state="closing" takes their place
 * until its CSS animation ends. Dialogs and menus are position: fixed, so <body> is a fine home
 * (it also outlives a parent that unmounts together with the menu).
 */
export function useExitGhost(ref: RefObject<HTMLElement | null>): void {
  useLayoutEffect(() => {
    const node = ref.current;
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
        document.body.appendChild(ghost);
        const remove = () => ghost.remove();
        ghost.addEventListener("animationend", (event) => event.target === ghost && remove());
        window.setTimeout(remove, EXIT_FALLBACK_MS);
      });
    };
  }, [ref]);
}
