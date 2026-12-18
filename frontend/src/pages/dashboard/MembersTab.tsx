import { useEffect, useId, useMemo, useState } from "react";
import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { Badge } from "@/components/Badges";
import { EvaSelect, type SelectOption } from "@/components/EvaSelect";
import { Pagination } from "@/components/Pagination";
import { SearchInput } from "@/components/SearchInput";
import { SortableHeader } from "@/components/SortableHeader";
import { EmptyState, ErrorPanel, LoadingPanel } from "@/components/States";
import { UserAvatar } from "@/components/UserAvatar";
import { getMembers, type AnalyticsFilterParams } from "@/lib/api";
import { filtersKey, formatNumber, userDisplayName } from "@/lib/format";
import { useDebouncedValue } from "@/lib/hooks";
import { nextSort, selectSort, type ColumnSort } from "@/lib/sort";

const PAGE_SIZES = [10, 25, 50, 100];

const SORT_OPTIONS: SelectOption[] = [
  { value: "total_actions", label: "Total emotes" },
  { value: "emoji", label: "Emoji occurrences" },
  { value: "reactions", label: "Reactions given" },
  { value: "stickers", label: "Stickers sent" },
  { value: "messages", label: "Messages sent" },
  { value: "name", label: "Name" },
];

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
  const noteId = useId();

  useEffect(() => {
    setOffset(0);
  }, [debouncedSearch, sort.key, sort.dir, limit, filterKey]);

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
    </div>
  );
}
