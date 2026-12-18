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
import { Badge } from "@/components/Badges";
import { EvaSelect, type SelectOption } from "@/components/EvaSelect";
import { Pagination } from "@/components/Pagination";
import { SearchInput } from "@/components/SearchInput";
import { SortableHeader } from "@/components/SortableHeader";
import { EmptyState, ErrorPanel, LoadingPanel } from "@/components/States";
import { UserAvatar } from "@/components/UserAvatar";
import {
  getMemberDetail,
  getMembers,
  type AnalyticsFilterParams,
  type MemberRow,
} from "@/lib/api";
import { filtersKey, formatNumber, userDisplayName } from "@/lib/format";
import { useDebouncedValue } from "@/lib/hooks";
import { nextSort, selectSort, type ColumnSort } from "@/lib/sort";
import { DetailChannels, DetailDailyChart, DetailEmojis, DetailMetrics } from "./shared";

const PAGE_SIZES = [10, 25, 50, 100];

const SORT_OPTIONS: SelectOption[] = [
  { value: "total_actions", label: "Total emotes" },
  { value: "emoji", label: "Emoji occurrences" },
  { value: "reactions", label: "Reactions given" },
  { value: "stickers", label: "Stickers sent" },
  { value: "messages", label: "Messages sent" },
  { value: "name", label: "Name" },
];

function MemberDetailDialog({
  snapshotId,
  filters,
  filterKey,
  row,
  onClose,
}: {
  snapshotId: string;
  filters: AnalyticsFilterParams;
  filterKey: string;
  row: MemberRow | null;
  onClose: () => void;
}) {
  const open = row !== null;
  const detailQuery = useQuery({
    queryKey: ["snapshot", snapshotId, "members", "detail", row?.user.id ?? "", filterKey],
    queryFn: () => getMemberDetail(snapshotId, { userId: row?.user.id ?? "", filters }),
    enabled: open,
    staleTime: 30_000,
  });

  const detail = detailQuery.data;
  const display = row ? userDisplayName(row.user) : "";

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
              <p className="dea-detail-kicker">MEMBER // メンバー詳細</p>
              <DialogTitle className="eu-dialog-title">MEMBER DETAIL</DialogTitle>
              <DialogDescription className="eu-dialog-desc">
                Activity breakdown in this snapshot with the active dashboard filters applied.
              </DialogDescription>
            </div>
            <DialogClose className="eu-btn dea-btn-sm" data-variant="secondary">
              CLOSE
            </DialogClose>
          </div>

          {row ? (
            <div className="dea-detail-identity">
              <UserAvatar user={row.user} size={64} />
              <div className="dea-detail-identity-meta">
                <span className="dea-identity-name">{display}</span>
                <div className="dea-detail-tags">
                  {row.user.is_bot ? <Badge variant="blue">BOT</Badge> : null}
                  {row.user.is_webhook ? <Badge>WEBHOOK</Badge> : null}
                </div>
                <span className="dea-detail-key">
                  @{row.user.username} · USER ID {row.user.id}
                </span>
              </div>
            </div>
          ) : null}

          {open && detailQuery.isPending ? (
            <LoadingPanel label="Loading member details" />
          ) : open && detailQuery.isError ? (
            <ErrorPanel
              title="COULD NOT LOAD MEMBER DETAIL"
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
                    caption: "All included messages in filter scope",
                  },
                  {
                    label: "EMOJI OCCURRENCES",
                    value: formatNumber(detail.emoji_occurrences),
                    caption: `${formatNumber(detail.emoji_messages)} messages`,
                  },
                  {
                    label: "REACTIONS GIVEN",
                    value: formatNumber(detail.reaction_adds),
                    caption: `${formatNumber(detail.normal_reactions)} normal · ${formatNumber(
                      detail.super_reactions,
                    )} super`,
                  },
                  {
                    label: "STICKERS SENT",
                    value: formatNumber(detail.sticker_sends),
                  },
                ]}
              />
              <DetailDailyChart
                points={detail.timeseries}
                title="DAILY EMOTE ACTIVITY"
                description="Message emoji + reactions + stickers per UTC day. Reaction timing uses the reacted-to message's date."
                seriesLabel="EMOTES"
              />
              <div className="dea-detail-columns">
                <DetailEmojis emojis={detail.top_emojis} label="EMOTES" />
                <DetailChannels channels={detail.channels} label="EMOTES" />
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

export function MembersTab({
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
  const [limit, setLimit] = useState(25);
  const [offset, setOffset] = useState(0);
  const [detailRow, setDetailRow] = useState<MemberRow | null>(null);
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
      "members",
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
      getMembers(snapshotId, {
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
        Members ranked by total emotes (message emoji occurrences + reaction adds + sticker sends).
        Messages sent shows each member's message volume as context and is unaffected by the emoji
        source and reaction kind filters. Bots and webhooks stay hidden unless Author scope includes
        them. Only members with at least one emote action appear here.
      </p>

      <div className="dea-table-controls">
        <div className="dea-control dea-control-grow">
          <span className="eu-field-label" aria-hidden="true">
            SEARCH
          </span>
          <SearchInput
            value={search}
            onChange={setSearch}
            placeholder="Search members by name, username or ID…"
            ariaLabel="Search members"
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
            ariaLabel="Sort members"
            className="dea-select-medium"
          />
        </div>
        {data ? (
          <span className="dea-results-count" aria-live="polite">
            {formatNumber(data.total)} {data.total === 1 ? "member" : "members"}
            {debouncedSearch ? " match" : ""}
          </span>
        ) : null}
      </div>

      {query.isPending ? (
        <LoadingPanel label="Loading members" />
      ) : query.isError ? (
        <ErrorPanel
          title="COULD NOT LOAD MEMBERS"
          error={query.error}
          onRetry={() => void query.refetch()}
        />
      ) : !data || data.items.length === 0 ? (
        <EmptyState
          title="NO MEMBERS FOUND"
          description={
            debouncedSearch
              ? `No members match “${debouncedSearch}” in this filter scope. Try a different search or reset filters.`
              : "No member activity was captured for the current filters. Widen the date range or include bots and webhooks in author scope."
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
                    label="Member"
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
                    label="Reactions given"
                    sortKey="reactions"
                    sort={sort.key}
                    dir={sort.dir}
                    onSort={handleSort}
                  />
                  <SortableHeader
                    label="Stickers sent"
                    sortKey="stickers"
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
                {data.items.map((row, index) => {
                  const display = userDisplayName(row.user);
                  return (
                    <tr key={row.user.id}>
                      <td className="eu-td-mono dea-rank">{formatNumber(offset + index + 1)}</td>
                      <td>
                        <span className="dea-user-inline">
                          <UserAvatar user={row.user} size={30} />
                          <span className="dea-user-inline-meta">
                            <span className="dea-user-inline-name">{display}</span>
                            <span className="dea-cell-sub">@{row.user.username}</span>
                          </span>
                          {row.user.is_bot ? <Badge variant="blue">BOT</Badge> : null}
                          {row.user.is_webhook ? <Badge>WEBHOOK</Badge> : null}
                        </span>
                      </td>
                      <td className="eu-td-mono dea-num dea-num-strong">
                        {formatNumber(row.total_actions)}
                      </td>
                      <td className="eu-td-mono dea-num">{formatNumber(row.messages_sent)}</td>
                      <td className="eu-td-mono dea-num">
                        {formatNumber(row.emoji_occurrences)}
                        <span className="dea-cell-sub dea-cell-block">
                          {formatNumber(row.emoji_messages)} messages
                        </span>
                      </td>
                      <td className="eu-td-mono dea-num">
                        {formatNumber(row.reaction_adds)}
                        <span className="dea-cell-sub dea-cell-block">
                          {formatNumber(row.normal_reactions)} normal ·{" "}
                          {formatNumber(row.super_reactions)} super
                        </span>
                      </td>
                      <td className="eu-td-mono dea-num">{formatNumber(row.sticker_sends)}</td>
                      <td className="dea-actions-cell">
                        <button
                          type="button"
                          className="eu-btn dea-btn-sm"
                          data-variant="secondary"
                          onClick={() => setDetailRow(row)}
                          aria-label={`Details for ${display}`}
                        >
                          DETAILS
                        </button>
                      </td>
                    </tr>
                  );
                })}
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
            itemLabel="members"
          />
        </>
      )}

      <MemberDetailDialog
        snapshotId={snapshotId}
        filters={filters}
        filterKey={filterKey}
        row={detailRow}
        onClose={() => setDetailRow(null)}
      />
    </div>
  );
}
