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
    const scattered = matchScore("set", "Sort the table")!;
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
