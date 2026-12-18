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
import { EmojiCell } from "@/components/EmojiCell";
import { EvaSelect, type SelectOption } from "@/components/EvaSelect";
import { Pagination } from "@/components/Pagination";
import { SearchInput } from "@/components/SearchInput";
import { SortableHeader } from "@/components/SortableHeader";
import {
  EmptyState,
  ErrorPanel,
  LoadingPanel,
} from "@/components/States";
import {
  getEmojiDetail,
  getEmojis,
  type AnalyticsFilterParams,
  type EmojiRow,
  type EmojiUsageKind,
} from "@/lib/api";
import {
  filtersKey as makeFiltersKey,
  formatNumber,
  formatPercent,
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

function sortOptions(kind: EmojiUsageKind): SelectOption[] {
  const base: SelectOption[] = [
    { value: "count", label: kind === "reactions" ? "Reaction adds" : "Count" },
  ];
  if (kind === "reactions") {
    base.push(
      { value: "normal", label: "Normal reactions" },
      { value: "burst", label: "Super reactions" },
    );
  }
  base.push(
    { value: "messages", label: "Messages" },
    { value: "unique_users", label: "Unique users" },
    { value: "share", label: "Share" },
    { value: "source", label: "Source" },
    { value: "name", label: "Name" },
  );
  return base;
}

function EmojiDetailDialog({
  snapshotId,
  filters,
  filterKey,
  kind,
  row,
  onClose,
}: {
  snapshotId: string;
  filters: AnalyticsFilterParams;
  filterKey: string;
  kind: EmojiUsageKind;
  row: EmojiRow | null;
  onClose: () => void;
}) {
  const open = row !== null;
  const detailQuery = useQuery({
    queryKey: [
      "snapshot",
      snapshotId,
      "emojis",
      kind,
      "detail",
      row?.emoji_key ?? "",
      filterKey,
    ],
    queryFn: () =>
      getEmojiDetail(snapshotId, {
        emojiKey: row?.emoji_key ?? "",
        kind,
        filters,
      }),
    enabled: open,
    staleTime: 30_000,
  });

  const detail = detailQuery.data;
  const countLabel = kind === "reactions" ? "ADDS" : "USES";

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
              <p className="dea-detail-kicker">
                {kind === "messages" ? "MESSAGE EMOJI // 絵文字詳細" : "REACTION EMOJI // 反応詳細"}
              </p>
              <DialogTitle className="eu-dialog-title">
                {kind === "messages" ? "MESSAGE EMOJI DETAIL" : "REACTION EMOJI DETAIL"}
              </DialogTitle>
              <DialogDescription className="eu-dialog-desc">
                Usage breakdown in this snapshot with the active dashboard filters applied.
              </DialogDescription>
            </div>
            <DialogClose className="eu-btn dea-btn-sm" data-variant="secondary">
              CLOSE
            </DialogClose>
          </div>

          {row ? (
            <div className="dea-detail-identity">
              <EmojiCell
                size="lg"
                emoji={{
                  emojiKey: row.emoji_key,
                  kind: row.kind,
                  customEmojiId: row.custom_emoji_id,
                  name: row.name,
                  display: row.display,
                  animated: row.animated,
                }}
              />
              <div className="dea-detail-identity-meta">
                <div className="dea-detail-tags">
                  <SourceBadge source={row.source} />
                  {row.animated ? <Badge>ANIMATED</Badge> : null}
                  {detail ? (
                    detail.emoji.in_guild ? (
                      <Badge variant="mint">IN SERVER</Badge>
                    ) : (
                      <Badge variant="blue">NOT IN SERVER INVENTORY</Badge>
                    )
                  ) : null}
                  {detail?.emoji.available === false ? (
                    <Badge variant="emergency">ASSET UNAVAILABLE</Badge>
                  ) : null}
                </div>
                <span className="dea-detail-key">
                  KEY {row.emoji_key}
                  {row.custom_emoji_id ? ` · CUSTOM EMOJI ID ${row.custom_emoji_id}` : ""}
                </span>
              </div>
            </div>
          ) : null}

          {open && detailQuery.isPending ? (
            <LoadingPanel label="Loading emoji details" />
          ) : open && detailQuery.isError ? (
            <ErrorPanel
              title="COULD NOT LOAD EMOJI DETAIL"
              error={detailQuery.error}
              onRetry={() => void detailQuery.refetch()}
            />
          ) : detail ? (
            <>
              <DetailMetrics
                items={[
                  {
                    label: kind === "reactions" ? "REACTION ADDS" : "OCCURRENCES",
                    value: formatNumber(detail.count),
                    caption: kind === "reactions" ? "All reaction types in scope" : "Across messages",
                  },
                  ...(kind === "reactions"
                    ? [
                        {
                          label: "NORMAL",
                          value: formatNumber(detail.normal_count ?? 0),
                          caption: "Standard reactions",
                        },
                        {
                          label: "SUPER",
                          value: formatNumber(detail.burst_count ?? 0),
                          caption: "Burst reactions",
                        },
                      ]
                    : []),
                  { label: "MESSAGES", value: formatNumber(detail.messages) },
                  { label: "UNIQUE USERS", value: formatNumber(detail.unique_users) },
                  {
                    label: "SHARE",
                    value: formatPercent(detail.share),
                    caption: "Of filtered scope total",
                  },
                ]}
              />

              <DetailDailyChart
                points={detail.timeseries}
                title={kind === "reactions" ? "DAILY REACTION ADDS" : "DAILY MESSAGE EMOJI"}
                description={
                  kind === "reactions"
                    ? "Reaction adds bucketed by the reacted-to message's UTC date (Discord exposes no reaction timestamps)."
                    : "Message emoji occurrences per UTC day."
                }
              />

              <div className="dea-detail-columns">
                <DetailUsers users={detail.top_users} label={countLabel} />
                <DetailChannels channels={detail.channels} label={countLabel} />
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

/**
 * Shared leaderboard for Message Emojis (`kind="messages"`) and Reactions
 * (`kind="reactions"`). Includes search, sort, pagination and a detail dialog.
 */
export function EmojiLeaderboardTab({
  snapshotId,
  filters,
  kind,
}: {
  snapshotId: string;
  filters: AnalyticsFilterParams;
  kind: EmojiUsageKind;
}) {
  const filterKey = useMemo(() => makeFiltersKey(filters), [filters]);
  const [search, setSearch] = useState("");
  const debouncedSearch = useDebouncedValue(search.trim(), 300);
  const [sort, setSort] = useState<ColumnSort>({ key: "count", dir: "desc" });
  const [limit, setLimit] = useState(25);
  const [offset, setOffset] = useState(0);
  const [detailRow, setDetailRow] = useState<EmojiRow | null>(null);
  const tableNoteId = useId();

  // Jump back to the first page and close any detail dialog when the query changes.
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
      "emojis",
      kind,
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
      getEmojis(snapshotId, {
        kind,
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
  const isReactions = kind === "reactions";
  const total = data?.total ?? 0;

  return (
    <div className="dea-tab-body">
      {isReactions ? (
        <p className="dea-tab-note" id={tableNoteId}>
          Reaction adds include normal and super (burst) reactions. Reaction timing is bucketed by
          the reacted-to message's date — Discord's REST API does not expose reaction timestamps.
          Use the reaction kind filter above to narrow reactions everywhere.
        </p>
      ) : (
        <p className="dea-tab-note" id={tableNoteId}>
          Emoji occurrences counted inside messages: custom server/external emoji and Unicode
          glyphs. Share is calculated against all occurrences in the filtered scope, before search.
        </p>
      )}

      <div className="dea-table-controls">
        <div className="dea-control dea-control-grow">
          <span className="eu-field-label" aria-hidden="true">
            SEARCH
          </span>
          <SearchInput
            value={search}
            onChange={setSearch}
            placeholder={isReactions ? "Search reaction emojis by name…" : "Search message emojis by name…"}
            ariaLabel="Search emojis"
          />
        </div>
        <div className="dea-control">
          <span className="eu-field-label" aria-hidden="true">
            SORT BY
          </span>
          <EvaSelect
            value={sort.key}
            onChange={(key) => setSort(selectSort(key))}
            options={sortOptions(kind)}
            ariaLabel="Sort emojis"
            className="dea-select-medium"
          />
        </div>
        {data ? (
          <span className="dea-results-count" aria-live="polite">
            {formatNumber(data.total)} {data.total === 1 ? "emoji" : "emojis"}
            {debouncedSearch ? " match" : ""} · {formatNumber(data.scope_count)}{" "}
            {isReactions ? "reaction adds" : "occurrences"} in scope
          </span>
        ) : null}
      </div>

      {query.isPending ? (
        <LoadingPanel label="Loading emojis" />
      ) : query.isError ? (
        <ErrorPanel
          title="COULD NOT LOAD EMOJIS"
          error={query.error}
          onRetry={() => void query.refetch()}
        />
      ) : !data || data.items.length === 0 ? (
        <EmptyState
          title="NO EMOJIS FOUND"
          description={
            debouncedSearch
              ? `No ${isReactions ? "reaction" : "message"} emojis match “${debouncedSearch}” in this filter scope. Try a different search or reset filters.`
              : `No ${isReactions ? "reaction adds" : "message emoji occurrences"} were captured for the current filters. Adjust the date range, channels or author scope.`
          }
        />
      ) : (
        <>
          <div className="eu-table-wrap" aria-describedby={tableNoteId}>
            <table className="eu-table dea-table dea-table-wide">
              <thead>
                <tr>
                  <th scope="col">#</th>
                  <SortableHeader
                    label="Emoji"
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
                    label={isReactions ? "Adds" : "Count"}
                    sortKey="count"
                    sort={sort.key}
                    dir={sort.dir}
                    onSort={handleSort}
                  />
                  {isReactions ? (
                    <>
                      <SortableHeader
                        label="Normal"
                        sortKey="normal"
                        sort={sort.key}
                        dir={sort.dir}
                        onSort={handleSort}
                      />
                      <SortableHeader
                        label="Super"
                        sortKey="burst"
                        sort={sort.key}
                        dir={sort.dir}
                        onSort={handleSort}
                      />
                    </>
                  ) : null}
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
                  <tr key={row.emoji_key}>
                    <td className="eu-td-mono dea-rank">{formatNumber(offset + index + 1)}</td>
                    <td>
                      <EmojiCell
                        emoji={{
                          emojiKey: row.emoji_key,
                          kind: row.kind,
                          customEmojiId: row.custom_emoji_id,
                          name: row.name,
                          display: row.display,
                          animated: row.animated,
                        }}
                      />
                    </td>
                    <td>
                      <SourceBadge source={row.source} />
                    </td>
                    <td className="eu-td-mono dea-num dea-num-strong">{formatNumber(row.count)}</td>
                    {isReactions ? (
                      <>
                        <td className="eu-td-mono dea-num">{formatNumber(row.normal_count ?? 0)}</td>
                        <td className="eu-td-mono dea-num">{formatNumber(row.burst_count ?? 0)}</td>
                      </>
                    ) : null}
                    <td className="eu-td-mono dea-num">{formatNumber(row.messages)}</td>
                    <td className="eu-td-mono dea-num">{formatNumber(row.unique_users)}</td>
                    <td className="eu-td-mono dea-num">{formatPercent(row.share)}</td>
                    <td className="dea-actions-cell">
                      <button
                        type="button"
                        className="eu-btn dea-btn-sm"
                        data-variant="secondary"
                        onClick={() => setDetailRow(row)}
                        aria-label={`Details for ${row.name ? `:${row.name}:` : row.display}`}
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
            itemLabel="emojis"
          />
        </>
      )}

      <EmojiDetailDialog
        snapshotId={snapshotId}
        filters={filters}
        filterKey={filterKey}
        kind={kind}
        row={detailRow}
        onClose={() => setDetailRow(null)}
      />
    </div>
  );
}

export function MessageEmojisTab(props: {
  snapshotId: string;
  filters: AnalyticsFilterParams;
}) {
  return <EmojiLeaderboardTab {...props} kind="messages" />;
}

export function ReactionsTab(props: {
  snapshotId: string;
  filters: AnalyticsFilterParams;
}) {
  return <EmojiLeaderboardTab {...props} kind="reactions" />;
}
