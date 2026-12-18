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
import { Badge, KindTag } from "@/components/Badges";
import { EvaSelect, type SelectOption } from "@/components/EvaSelect";
import { Pagination } from "@/components/Pagination";
import { SearchInput } from "@/components/SearchInput";
import { SortableHeader } from "@/components/SortableHeader";
import { EmptyState, ErrorPanel, LoadingPanel } from "@/components/States";
import {
  getChannelDetail,
  getChannels,
  type AnalyticsFilterParams,
  type ChannelRow,
} from "@/lib/api";
import { channelGlyph, filtersKey, formatNumber } from "@/lib/format";
import { useDebouncedValue } from "@/lib/hooks";
import { nextSort, selectSort, type ColumnSort } from "@/lib/sort";
import { DetailDailyChart, DetailEmojis, DetailMetrics, DetailUsers } from "./shared";

const PAGE_SIZES = [25, 50, 100, 200];

const SORT_OPTIONS: SelectOption[] = [
  { value: "total_actions", label: "Total emotes" },
  { value: "emoji", label: "Emoji occurrences" },
  { value: "reactions", label: "Reactions" },
  { value: "stickers", label: "Stickers" },
  { value: "unique_members", label: "Unique members" },
  { value: "messages", label: "Messages sent" },
  { value: "name", label: "Name" },
];

function ChannelDetailDialog({
  snapshotId,
  filters,
  filterKey,
  row,
  onClose,
}: {
  snapshotId: string;
  filters: AnalyticsFilterParams;
  filterKey: string;
  row: ChannelRow | null;
  onClose: () => void;
}) {
  const open = row !== null;
  const detailQuery = useQuery({
    queryKey: ["snapshot", snapshotId, "channels", "detail", row?.channel_id ?? "", filterKey],
    queryFn: () => getChannelDetail(snapshotId, { channelId: row?.channel_id ?? "", filters }),
    enabled: open,
    staleTime: 30_000,
  });

  const detail = detailQuery.data;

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
              <p className="dea-detail-kicker">CHANNEL // チャンネル詳細</p>
              <DialogTitle className="eu-dialog-title">CHANNEL DETAIL</DialogTitle>
              <DialogDescription className="eu-dialog-desc">
                Channel activity in this snapshot with the active dashboard filters applied.
              </DialogDescription>
            </div>
            <DialogClose className="eu-btn dea-btn-sm" data-variant="secondary">
              CLOSE
            </DialogClose>
          </div>

          {row ? (
            <div className="dea-detail-identity">
              <span className="dea-detail-channel-glyph" aria-hidden="true">
                {channelGlyph(row.kind)}
              </span>
              <div className="dea-detail-identity-meta">
                <span className="dea-identity-name">{row.name}</span>
                <div className="dea-detail-tags">
                  <KindTag kind={row.kind} />
                  {row.is_thread ? <Badge variant="blue">THREAD</Badge> : null}
                </div>
                <span className="dea-detail-key">
                  {row.is_thread
                    ? `Thread in ${row.parent_name ?? "channel"}`
                    : (row.parent_name ?? "No category")}{" "}
                  · CHANNEL ID {row.channel_id}
                </span>
              </div>
            </div>
          ) : null}

          {open && detailQuery.isPending ? (
            <LoadingPanel label="Loading channel details" />
          ) : open && detailQuery.isError ? (
            <ErrorPanel
              title="COULD NOT LOAD CHANNEL DETAIL"
              error={detailQuery.error}
              onRetry={() => void detailQuery.refetch()}
            />
          ) : detail ? (
            <>
              <DetailMetrics
                items={[
                  {
                    label: "TOTAL EMOTES",
                    value: formatNumber(detail.total_actions),
                    caption: "Message emoji + reactions + stickers",
                  },
                  {
                    label: "MESSAGES SENT",
                    value: formatNumber(detail.messages_sent),
                    caption: "Included messages in this channel",
                  },
                  {
                    label: "EMOJI OCCURRENCES",
                    value: formatNumber(detail.emoji_occurrences),
                  },
                  {
                    label: "REACTIONS",
                    value: formatNumber(detail.reaction_adds),
                  },
                  {
                    label: "STICKERS",
                    value: formatNumber(detail.sticker_sends),
                  },
                  {
                    label: "UNIQUE MEMBERS",
                    value: formatNumber(detail.unique_members),
                    caption: "Members with emote activity here",
                  },
                ]}
              />
              <DetailDailyChart
                points={detail.timeseries}
                title="DAILY EMOTE ACTIVITY"
                description="Message emoji + reactions + stickers in this channel per UTC day. Reaction timing uses the reacted-to message's date."
                seriesLabel="EMOTES"
              />
              <div className="dea-detail-columns">
                <DetailUsers users={detail.top_users} label="EMOTES" />
                <DetailEmojis emojis={detail.top_emojis} label="EMOTES" />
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

export function ChannelsTab({
  snapshotId,
  filters,
}: {
  snapshotId: string;
  filters: AnalyticsFilterParams;
}) {
  const filterKey = useMemo(() => filtersKey(filters), [filters]);
  const [search, setSearch] = useState("");
  const debouncedSearch = useDebouncedValue(search.trim(), 300);
  const [sort, setSort] = useState<ColumnSort>({ key: "total_actions", dir: "desc" });
  const [limit, setLimit] = useState(50);
  const [offset, setOffset] = useState(0);
  const [detailRow, setDetailRow] = useState<ChannelRow | null>(null);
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
      "channels",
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
      getChannels(snapshotId, {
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
        Only channels that finished processing in this snapshot appear here, including threads when
        they were scanned. Messages sent counts every included message in the channel and is
        unaffected by the emoji source and reaction kind filters. Selecting specific channels in the
        filter bar narrows this table to those channels.
      </p>

      <div className="dea-table-controls">
        <div className="dea-control dea-control-grow">
          <span className="eu-field-label" aria-hidden="true">
            SEARCH
          </span>
          <SearchInput
            value={search}
            onChange={setSearch}
            placeholder="Search channels by name or type…"
            ariaLabel="Search channels"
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
            ariaLabel="Sort channels"
            className="dea-select-medium"
          />
        </div>
        {data ? (
          <span className="dea-results-count" aria-live="polite">
            {formatNumber(data.total)} {data.total === 1 ? "channel" : "channels"}
            {debouncedSearch ? " match" : ""}
          </span>
        ) : null}
      </div>

      {query.isPending ? (
        <LoadingPanel label="Loading channels" />
      ) : query.isError ? (
        <ErrorPanel
          title="COULD NOT LOAD CHANNELS"
          error={query.error}
          onRetry={() => void query.refetch()}
        />
      ) : !data || data.items.length === 0 ? (
        <EmptyState
          title="NO CHANNELS FOUND"
          description={
            debouncedSearch
              ? `No channels match “${debouncedSearch}” in this filter scope. Try a different search or reset filters.`
              : "No completed channels match the current filters. Channel selection in the filter bar may exclude every channel that was scanned."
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
                    label="Channel"
                    sortKey="name"
                    sort={sort.key}
                    dir={sort.dir}
                    onSort={handleSort}
                  />
                  <SortableHeader
                    label="Total emotes"
                    sortKey="total_actions"
                    sort={sort.key}
                    dir={sort.dir}
                    onSort={handleSort}
                  />
                  <SortableHeader
                    label="Messages sent"
                    sortKey="messages"
                    sort={sort.key}
                    dir={sort.dir}
                    onSort={handleSort}
                  />
                  <SortableHeader
                    label="Emoji occurrences"
                    sortKey="emoji"
                    sort={sort.key}
                    dir={sort.dir}
                    onSort={handleSort}
                  />
                  <SortableHeader
                    label="Reactions"
                    sortKey="reactions"
                    sort={sort.key}
                    dir={sort.dir}
                    onSort={handleSort}
                  />
                  <SortableHeader
                    label="Stickers"
                    sortKey="stickers"
                    sort={sort.key}
                    dir={sort.dir}
                    onSort={handleSort}
                  />
                  <SortableHeader
                    label="Unique members"
                    sortKey="unique_members"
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
                  <tr key={row.channel_id}>
                    <td className="eu-td-mono dea-rank">{formatNumber(offset + index + 1)}</td>
                    <td>
                      <div className="dea-channel-name">
                        <span className="dea-channel-glyph" aria-hidden="true">
                          {channelGlyph(row.kind)}
                        </span>
                        <span>{row.name}</span>
                        <KindTag kind={row.kind} />
                        {row.is_thread ? <Badge variant="blue">THREAD</Badge> : null}
                      </div>
                      <div className="dea-cell-sub">
                        {row.is_thread
                          ? `Thread in ${row.parent_name ?? "channel"}`
                          : (row.parent_name ?? "No category")}{" "}
                        · ID {row.channel_id}
                      </div>
                    </td>
                    <td className="eu-td-mono dea-num dea-num-strong">
                      {formatNumber(row.total_actions)}
                    </td>
                    <td className="eu-td-mono dea-num">{formatNumber(row.messages_sent)}</td>
                    <td className="eu-td-mono dea-num">{formatNumber(row.emoji_occurrences)}</td>
                    <td className="eu-td-mono dea-num">{formatNumber(row.reaction_adds)}</td>
                    <td className="eu-td-mono dea-num">{formatNumber(row.sticker_sends)}</td>
                    <td className="eu-td-mono dea-num">
                      {formatNumber(row.unique_members)}
                      <span className="dea-cell-sub dea-cell-block">
                        {row.unique_members > 0
                          ? `${(row.total_actions / row.unique_members).toFixed(1)} emotes / member`
                          : "No emotes"}
                      </span>
                    </td>
                    <td className="dea-actions-cell">
                      <button
                        type="button"
                        className="eu-btn dea-btn-sm"
                        data-variant="secondary"
                        onClick={() => setDetailRow(row)}
                        aria-label={`Details for ${row.name}`}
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
            itemLabel="channels"
          />
        </>
      )}

      <ChannelDetailDialog
        snapshotId={snapshotId}
        filters={filters}
        filterKey={filterKey}
        row={detailRow}
        onClose={() => setDetailRow(null)}
      />
    </div>
  );
}
