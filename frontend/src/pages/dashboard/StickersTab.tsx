import { useEffect, useId, useMemo, useState } from "react";
import { keepPreviousData, useQuery } from "@tanstack/react-query";
import {
  Dialog,
  DialogBackdrop,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogTitle,
} from "@ui-sdk/react/dialog";
import { Badge, SourceBadge } from "@/components/Badges";
import { EvaSelect, type SelectOption } from "@/components/EvaSelect";
import { Pagination } from "@/components/Pagination";
import { SearchInput } from "@/components/SearchInput";
import { SortableHeader } from "@/components/SortableHeader";
import { EmptyState, ErrorPanel, LoadingPanel } from "@/components/States";
import { StickerCell } from "@/components/StickerCell";
import {
  getInventoryStickerDetail,
  getStickerDetail,
  getStickers,
  type AnalyticsFilterParams,
  type InventoryStickerRow,
  type StickerRow,
} from "@/lib/api";
import {
  filtersKey,
  formatNumber,
  formatPercent,
  stickerFormatLabel,
} from "@/lib/format";
import { useDebouncedValue } from "@/lib/hooks";
import { nextSort, selectSort, type ColumnSort } from "@/lib/sort";
import {
  DetailChannels,
  DetailDailyChart,
  DetailMetrics,
  DetailUsers,
} from "./shared";

const PAGE_SIZES = [10, 25, 50, 100];

const SORT_OPTIONS: SelectOption[] = [
  { value: "count", label: "Sends" },
  { value: "messages", label: "Messages" },
  { value: "unique_users", label: "Unique users" },
  { value: "share", label: "Share" },
  { value: "source", label: "Source" },
  { value: "name", label: "Name" },
];

export function StickerDetailDialog({
  snapshotId,
  filters,
  filterKey,
  row,
  inventory = false,
  onClose,
}: {
  snapshotId: string;
  filters: AnalyticsFilterParams;
  filterKey: string;
  row: StickerRow | InventoryStickerRow | null;
  /** Inventory detail ignores emoji source and reads guild-owned inventory rows. */
  inventory?: boolean;
  onClose: () => void;
}) {
  const open = row !== null;
  const detailQuery = useQuery({
    queryKey: [
      "snapshot",
      snapshotId,
      inventory ? "inventory-stickers" : "stickers",
      "detail",
      row?.sticker_id ?? "",
      filterKey,
    ],
    queryFn: () =>
      inventory
        ? getInventoryStickerDetail(snapshotId, {
            stickerId: row?.sticker_id ?? "",
            filters,
          })
        : getStickerDetail(snapshotId, {
            stickerId: row?.sticker_id ?? "",
            filters,
          }),
    enabled: open,
    staleTime: 30_000,
  });

  const detail = detailQuery.data;
  const source = row && "source" in row ? row.source : "guild";
  const used = row && "used" in row ? row.used : null;

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next) onClose();
      }}
    >
      <DialogBackdrop className="eu-dialog-backdrop" />
      <DialogContent className="eu-dialog dea-detail-dialog">
        <div className="eu-dialog-inner">
          <div className="dea-detail-head">
            <div>
              <p className="dea-detail-kicker">STICKER // スタンプ詳細</p>
              <DialogTitle className="eu-dialog-title">
                STICKER DETAIL
              </DialogTitle>
              <DialogDescription className="eu-dialog-desc">
                {inventory
                  ? "Server inventory sticker sends with the active date, channel, author scope and reaction kind filters applied. The emoji source filter does not apply."
                  : "Sticker sends in this snapshot with the active dashboard filters applied."}
              </DialogDescription>
            </div>
            <DialogClose className="eu-btn dea-btn-sm" data-variant="secondary">
              CLOSE
            </DialogClose>
          </div>

          {row ? (
            <div className="dea-detail-identity">
              <StickerCell
                size="lg"
                sticker={{
                  stickerId: row.sticker_id,
                  name: row.name,
                  formatType: row.format_type,
                }}
              />
              <div className="dea-detail-identity-meta">
                <div className="dea-detail-tags">
                  <SourceBadge source={source} />
                  <Badge>{stickerFormatLabel(row.format_type).toUpperCase()}</Badge>
                  {used !== null ? (
                    used ? (
                      <Badge variant="mint">USED</Badge>
                    ) : (
                      <Badge className="dea-badge-unused">UNUSED</Badge>
                    )
                  ) : null}
                  {!inventory && detail ? (
                    detail.sticker.in_guild ? (
                      <Badge variant="mint">IN SERVER</Badge>
                    ) : (
                      <Badge variant="blue">NOT IN SERVER INVENTORY</Badge>
                    )
                  ) : null}
                  {detail?.sticker.available === false ? (
                    <Badge variant="emergency">ASSET UNAVAILABLE</Badge>
                  ) : null}
                </div>
                <span className="dea-detail-key">STICKER ID {row.sticker_id}</span>
                {detail?.sticker.description ? (
                  <span className="dea-detail-desc">{detail.sticker.description}</span>
                ) : null}
              </div>
            </div>
          ) : null}

          {open && detailQuery.isPending ? (
            <LoadingPanel label="Loading sticker details" />
          ) : open && detailQuery.isError ? (
            <ErrorPanel
              title="COULD NOT LOAD STICKER DETAIL"
              error={detailQuery.error}
              onRetry={() => void detailQuery.refetch()}
            />
          ) : detail ? (
            <>
              <DetailMetrics
                items={[
                  { label: "SENDS", value: formatNumber(detail.count), caption: "Sticker sends in scope" },
                  { label: "MESSAGES", value: formatNumber(detail.messages) },
                  { label: "UNIQUE USERS", value: formatNumber(detail.unique_users) },
                  { label: "SHARE", value: formatPercent(detail.share), caption: "Of all sticker sends" },
                ]}
              />
              <DetailDailyChart
                points={detail.timeseries}
                title="DAILY STICKER SENDS"
                description="Sticker sends per UTC day."
              />
              <div className="dea-detail-columns">
                <DetailUsers users={detail.top_users} label="SENDS" />
                <DetailChannels channels={detail.channels} label="SENDS" />
              </div>
              <div className="eu-dialog-actions">
                <DialogClose className="eu-btn" data-variant="secondary">
                  CLOSE
                </DialogClose>
              </div>
            </>
          ) : null}
        </div>
      </DialogContent>
    </Dialog>
  );
}

export function StickersTab({
  snapshotId,
  filters,
}: {
  snapshotId: string;
  filters: AnalyticsFilterParams;
}) {
  const filterKey = useMemo(() => filtersKey(filters), [filters]);
  const [search, setSearch] = useState("");
  const debouncedSearch = useDebouncedValue(search.trim(), 300);
  const [sort, setSort] = useState<ColumnSort>({ key: "count", dir: "desc" });
  const [limit, setLimit] = useState(25);
  const [offset, setOffset] = useState(0);
  const [detailRow, setDetailRow] = useState<StickerRow | null>(null);
  const noteId = useId();

  useEffect(() => {
    setOffset(0);
  }, [debouncedSearch, sort.key, sort.dir, limit, filterKey]);

  useEffect(() => {
    setDetailRow(null);
  }, [filterKey]);

  const query = useQuery({
    queryKey: [
      "snapshot",
      snapshotId,
      "stickers",
      {
        q: debouncedSearch,
        sort: sort.key,
        sortDir: sort.dir,
        limit,
        offset,
        filters: filterKey,
      },
    ],
    queryFn: () =>
      getStickers(snapshotId, {
        q: debouncedSearch || undefined,
        sort: sort.key,
        sortDir: sort.dir,
        limit,
        offset,
        filters,
      }),
    placeholderData: keepPreviousData,
  });

  const handleSort = (key: string) => setSort((current) => nextSort(current, key));

  const data = query.data;
  const total = data?.total ?? 0;

  return (
    <div className="dea-tab-body">
      <p className="dea-tab-note" id={noteId}>
        Stickers sent inside messages, with server stickers and external stickers shown separately.
        Share is calculated against all sticker sends in the filtered scope, before search.
      </p>

      <div className="dea-table-controls">
        <div className="dea-control dea-control-grow">
          <span className="eu-field-label" aria-hidden="true">
            SEARCH
          </span>
          <SearchInput
            value={search}
            onChange={setSearch}
            placeholder="Search stickers by name…"
            ariaLabel="Search stickers"
          />
        </div>
        <div className="dea-control">
          <span className="eu-field-label" aria-hidden="true">
            SORT BY
          </span>
          <EvaSelect
            value={sort.key}
            onChange={(key) => setSort(selectSort(key))}
            options={SORT_OPTIONS}
            ariaLabel="Sort stickers"
            className="dea-select-medium"
          />
        </div>
        {data ? (
          <span className="dea-results-count" aria-live="polite">
            {formatNumber(data.total)} {data.total === 1 ? "sticker" : "stickers"}
            {debouncedSearch ? " match" : ""} · {formatNumber(data.scope_count)} sends in scope
          </span>
        ) : null}
      </div>

      {query.isPending ? (
        <LoadingPanel label="Loading stickers" />
      ) : query.isError ? (
        <ErrorPanel
          title="COULD NOT LOAD STICKERS"
          error={query.error}
          onRetry={() => void query.refetch()}
        />
      ) : !data || data.items.length === 0 ? (
        <EmptyState
          title="NO STICKERS FOUND"
          description={
            debouncedSearch
              ? `No stickers match “${debouncedSearch}” in this filter scope. Try a different search or reset filters.`
              : "No sticker sends were captured for the current filters. Stickers inside stickers-only messages are counted when the bot can read them."
          }
        />
      ) : (
        <>
          <div className="eu-table-wrap" aria-describedby={noteId}>
            <table className="eu-table dea-table dea-table-wide">
              <thead>
                <tr>
                  <th scope="col">#</th>
                  <SortableHeader
                    label="Sticker"
                    sortKey="name"
                    sort={sort.key}
                    dir={sort.dir}
                    onSort={handleSort}
                  />
                  <SortableHeader
                    label="Source"
                    sortKey="source"
                    sort={sort.key}
                    dir={sort.dir}
                    onSort={handleSort}
                  />
                  <SortableHeader
                    label="Sends"
                    sortKey="count"
                    sort={sort.key}
                    dir={sort.dir}
                    onSort={handleSort}
                  />
                  <SortableHeader
                    label="Messages"
                    sortKey="messages"
                    sort={sort.key}
                    dir={sort.dir}
                    onSort={handleSort}
                  />
                  <SortableHeader
                    label="Unique users"
                    sortKey="unique_users"
                    sort={sort.key}
                    dir={sort.dir}
                    onSort={handleSort}
                  />
                  <SortableHeader
                    label="Share"
                    sortKey="share"
                    sort={sort.key}
                    dir={sort.dir}
                    onSort={handleSort}
                  />
                  <th scope="col">
                    <span className="dea-sr-only">Details</span>
                  </th>
                </tr>
              </thead>
              <tbody>
                {data.items.map((row, index) => (
                  <tr key={row.sticker_id}>
                    <td className="eu-td-mono dea-rank">{formatNumber(offset + index + 1)}</td>
                    <td>
                      <StickerCell
                        sticker={{
                          stickerId: row.sticker_id,
                          name: row.name,
                          formatType: row.format_type,
                        }}
                      />
                    </td>
                    <td>
                      <SourceBadge source={row.source} />
                    </td>
                    <td className="eu-td-mono dea-num dea-num-strong">{formatNumber(row.count)}</td>
                    <td className="eu-td-mono dea-num">{formatNumber(row.messages)}</td>
                    <td className="eu-td-mono dea-num">{formatNumber(row.unique_users)}</td>
                    <td className="eu-td-mono dea-num">{formatPercent(row.share)}</td>
                    <td className="dea-actions-cell">
                      <button
                        type="button"
                        className="eu-btn dea-btn-sm"
                        data-variant="secondary"
                        onClick={() => setDetailRow(row)}
                        aria-label={`Details for ${row.name} sticker`}
                      >
                        DETAILS
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>

          <Pagination
            page={Math.floor(offset / limit) + 1}
            pageSize={limit}
            total={total}
            onPageChange={(page) => setOffset((page - 1) * limit)}
            onPageSizeChange={(size) => {
              setLimit(size);
              setOffset(0);
            }}
            pageSizeOptions={PAGE_SIZES}
            itemLabel="stickers"
          />
        </>
      )}

      <StickerDetailDialog
        snapshotId={snapshotId}
        filters={filters}
        filterKey={filterKey}
        row={detailRow}
        onClose={() => setDetailRow(null)}
      />
    </div>
  );
}
