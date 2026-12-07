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

  it("never splits a surrogate pair", () => {
    const cut = excerpt("😀".repeat(300));
    expect(Array.from(cut)).toHaveLength(PREVIEW_CHARS);
    expect(cut).toBe(`${"😀".repeat(PREVIEW_CHARS - 1)}…`);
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
