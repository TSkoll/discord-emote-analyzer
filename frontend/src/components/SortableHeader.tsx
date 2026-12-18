import type { SortDirection } from "@/lib/api";

/**
 * Column header with a button that sorts by this column. Clicking the active
 * column flips ascending/descending; clicking a different column switches to
 * it using its default direction. The parent passes the header row's current
 * sort key/direction so every header stays in sync with the sort dropdown.
 */
export function SortableHeader({
  label,
  sortKey,
  sort,
  dir,
  onSort,
}: {
  label: string;
  sortKey: string;
  sort: string;
  dir: SortDirection;
  onSort: (key: string) => void;
}) {
  const active = sort === sortKey;
  return (
    <th
      scope="col"
      aria-sort={active ? (dir === "asc" ? "ascending" : "descending") : "none"}
    >
      <button
        type="button"
        className="dea-sort-btn"
        data-active={active ? "true" : undefined}
        onClick={() => onSort(sortKey)}
        title={`Sort by ${label}`}
      >
        <span>{label}</span>
        <span className="dea-sort-indicator" aria-hidden="true">
          {active ? (dir === "asc" ? "▲" : "▼") : "↕"}
        </span>
      </button>
    </th>
  );
}
