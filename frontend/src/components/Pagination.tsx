import { formatNumber } from "@/lib/format";
import { EvaSelect } from "./EvaSelect";

export interface PaginationProps {
  /** 1-based current page. */
  page: number;
  pageSize: number;
  total: number;
  onPageChange: (page: number) => void;
  onPageSizeChange?: (pageSize: number) => void;
  pageSizeOptions?: number[];
  itemLabel?: string;
}

/** Prev/next pagination with optional page-size selector, styled with EVA-UI. */
export function Pagination({
  page,
  pageSize,
  total,
  onPageChange,
  onPageSizeChange,
  pageSizeOptions = [10, 25, 50, 100],
  itemLabel = "rows",
}: PaginationProps) {
  const pageCount = Math.max(1, Math.ceil(total / pageSize));
  const current = Math.min(Math.max(1, page), pageCount);
  const start = total === 0 ? 0 : (current - 1) * pageSize + 1;
  const end = Math.min(total, current * pageSize);

  return (
    <nav className="dea-pagination" aria-label="Pagination">
      <p className="dea-pagination-info" aria-live="polite">
        {total === 0 ? (
          `No ${itemLabel}`
        ) : (
          <>
            Showing <strong>{formatNumber(start)}</strong>–<strong>{formatNumber(end)}</strong> of{" "}
            <strong>{formatNumber(total)}</strong> {itemLabel}
          </>
        )}
      </p>
      <div className="dea-pagination-controls">
        {onPageSizeChange ? (
          <label className="dea-pagination-size">
            <span className="dea-control-label">ROWS</span>
            <EvaSelect
              value={String(pageSize)}
              onChange={(value) => {
                const next = Number(value);
                if (Number.isFinite(next) && next > 0) onPageSizeChange(next);
              }}
              options={pageSizeOptions.map((n) => ({ value: String(n), label: String(n) }))}
              ariaLabel="Rows per page"
              className="dea-select-narrow"
            />
          </label>
        ) : null}
        <div className="dea-pagination-buttons">
          <button
            type="button"
            className="eu-btn dea-btn-sm"
            onClick={() => onPageChange(current - 1)}
            disabled={current <= 1}
            aria-label="Previous page"
          >
            PREV
          </button>
          <span className="dea-pagination-page">
            PAGE {formatNumber(current)} / {formatNumber(pageCount)}
          </span>
          <button
            type="button"
            className="eu-btn dea-btn-sm"
            onClick={() => onPageChange(current + 1)}
            disabled={current >= pageCount}
            aria-label="Next page"
          >
            NEXT
          </button>
        </div>
      </div>
    </nav>
  );
}
