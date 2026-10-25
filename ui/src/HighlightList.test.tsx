import { afterEach, describe, expect, it, vi } from "vitest";
import HighlightList from "./HighlightList";
import { buttonByText, click, type Mounted, mount } from "./test-utils";
import type { SavedHighlight } from "./types";

let view: Mounted | undefined;

afterEach(async () => {
  await view?.unmount();
  view = undefined;
});

const kept: SavedHighlight = {
  id: 1,
  text: "Staff get 6 days [1].",
  chat_id: 5,
  message_id: 2,
  start: 0,
  end: 21,
  chat_title: "Leave",
  created_at: "2026-10-25T10:00:00+00:00",
};
const orphan: SavedHighlight = { ...kept, id: 2, chat_id: null, message_id: null, chat_title: "Rent" };

const q = (selector: string) => view!.container.querySelector(selector);

describe("HighlightList", () => {
  it("shows a highlight without markers, with its chat's title", async () => {
    view = await mount(<HighlightList highlights={[kept]} onOpen={vi.fn()} onDelete={vi.fn()} />);
    expect(q(".highlight-text")?.textContent).toBe("Staff get 6 days.");
    expect(q(".highlight-meta")?.textContent).toContain("Leave");
    expect(q(".highlights-head")?.textContent).toContain("1");
  });

  it("opens a highlight whose chat exists", async () => {
    const onOpen = vi.fn();
    view = await mount(<HighlightList highlights={[kept]} onOpen={onOpen} onDelete={vi.fn()} />);
    await click(q("button.highlight-body"));
    expect(onOpen).toHaveBeenCalledWith(kept);
  });

  it("says when the chat is deleted, and opens nothing", async () => {
    view = await mount(<HighlightList highlights={[orphan]} onOpen={vi.fn()} onDelete={vi.fn()} />);
    expect(q("button.highlight-body")).toBeNull();
    expect(q(".highlight-meta")?.textContent).toContain("Chat deleted");
  });

  it("tells how to save one when there are none", async () => {
    view = await mount(<HighlightList highlights={[]} onOpen={vi.fn()} onDelete={vi.fn()} />);
    expect(view.container.textContent).toContain("Select text in an answer and press Save.");
  });

  it("folds", async () => {
    view = await mount(<HighlightList highlights={[kept]} onOpen={vi.fn()} onDelete={vi.fn()} />);
    await click(q(".highlights-head"));
    expect(q(".highlights-list")).toBeNull();
    expect(q(".highlights-head")?.getAttribute("aria-expanded")).toBe("false");
  });

  it("asks before deleting", async () => {
    const onDelete = vi.fn(async () => {});
    view = await mount(<HighlightList highlights={[kept]} onOpen={vi.fn()} onDelete={onDelete} />);
    await click(q('button[aria-label="Options for this highlight"]'));
    await click(buttonByText(document.body, "Delete"));
    expect(onDelete).not.toHaveBeenCalled();
    await click(buttonByText(document.body, "Delete highlight"));
    expect(onDelete).toHaveBeenCalledWith(kept);
    expect(document.querySelector('[role="dialog"]')).toBeNull();
  });
});
