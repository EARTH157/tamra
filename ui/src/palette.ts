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
