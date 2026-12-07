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
    const start = vi.fn((cb: () => void) => {
      cb();
      return { updateCallbackDone: Promise.resolve(), finished: Promise.resolve() };
    });
    Object.assign(document, { startViewTransition: start });
    const update = vi.fn();
    transition(update);
    expect(start).toHaveBeenCalledOnce();
    expect(update).toHaveBeenCalledOnce();
  });

  it("resolves once the update has been applied, not before", async () => {
    let run: () => void = () => {};
    let done: () => void = () => {};
    const updateCallbackDone = new Promise<void>((resolve) => (done = resolve));
    // The browser runs the update a frame later, after it has captured the old view.
    Object.assign(document, {
      startViewTransition: (cb: () => void) => {
        run = () => {
          cb();
          done();
        };
        return { updateCallbackDone, finished: Promise.resolve() };
      },
    });
    const update = vi.fn();
    const applied = transition(update).then(() => update.mock.calls.length);
    expect(update).not.toHaveBeenCalled();
    run();
    await expect(applied).resolves.toBe(1);
  });

  it("marks the page with data-vt only while a transition runs", async () => {
    let finish: () => void = () => {};
    const finished = new Promise<void>((resolve) => (finish = resolve));
    Object.assign(document, {
      startViewTransition: () => ({ updateCallbackDone: Promise.resolve(), finished }),
    });
    await transition(() => {});
    expect(document.documentElement.dataset.vt).toBe("");
    finish();
    await settle();
    expect(document.documentElement.dataset.vt).toBeUndefined();
  });

  it("makes no exit copy while a transition runs", async () => {
    HTMLElement.prototype.animate = vi.fn() as unknown as typeof HTMLElement.prototype.animate;
    let finish: () => void = () => {};
    const finished = new Promise<void>((resolve) => (finish = resolve));
    Object.assign(document, { startViewTransition: () => ({ updateCallbackDone: Promise.resolve(), finished }) });
    const view = await mount(<Menu />);
    void transition(() => {});
    await view.unmount();
    await settle();
    expect(ghost()).toBeNull();
    finish();
    await settle();
    delete (HTMLElement.prototype as Partial<HTMLElement>).animate;
  });

  it("resolves at once where the update runs directly", async () => {
    const update = vi.fn();
    await transition(update);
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
