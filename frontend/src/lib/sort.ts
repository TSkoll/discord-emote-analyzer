import type { SortDirection } from "./api";

/** Active sort column and direction for a table. */
export interface ColumnSort {
  key: string;
  dir: SortDirection;
}

/**
 * Default direction when switching to a new column: labels/categories ascend,
 * numeric metrics descend (largest first).
 */
export function defaultSortDirection(key: string): SortDirection {
  return key === "name" || key === "source" || key === "status" ? "asc" : "desc";
}

/** Sort state for selecting a column from the sort dropdown. */
export function selectSort(key: string): ColumnSort {
  return { key, dir: defaultSortDirection(key) };
}

/**
 * Header click behavior: clicking the active column toggles ascending/descending;
 * clicking a new column selects it with its default direction.
 */
export function nextSort(current: ColumnSort, key: string): ColumnSort {
  if (current.key === key) {
    return { key, dir: current.dir === "asc" ? "desc" : "asc" };
  }
  return selectSort(key);
}

/** Compare two table cell values in the requested direction (text is case-insensitive). */
export function compareSortValues(
  a: number | string,
  b: number | string,
  dir: SortDirection,
): number {
  if (typeof a === "number" && typeof b === "number") {
    return dir === "asc" ? a - b : b - a;
  }
  const left = String(a).toLowerCase();
  const right = String(b).toLowerCase();
  const cmp = left < right ? -1 : left > right ? 1 : 0;
  if (cmp === 0) return 0;
  return dir === "asc" ? cmp : -cmp;
}
