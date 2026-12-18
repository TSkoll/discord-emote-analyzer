import { useId, useMemo, useState, type ReactNode } from "react";
import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { Collapsible, CollapsiblePanel, CollapsibleTrigger } from "@ui-sdk/react/collapsible";
import { SegmentedControl, SegmentedControlItem } from "@ui-sdk/react/segmented-control";
import { Badge, KindTag } from "@/components/Badges";
import { EmojiCell } from "@/components/EmojiCell";
import { EvaAreaChart, type AreaDatum, type AreaSeries } from "@/components/evangelion/area-chart";
import { EvaLineChart } from "@/components/evangelion/line-chart";
import { EvaStatTile } from "@/components/evangelion/sync/stat-tile";
import { StickerCell } from "@/components/StickerCell";
import { UserAvatar } from "@/components/UserAvatar";
import { EmptyState, ErrorPanel, LoadingPanel, errorMessage } from "@/components/States";
import {
  getChannels,
  getEmojis,
  getMembers,
  getStickers,
  getTimeseries,
  type AnalyticsFilterParams,
  type Granularity,
  type SnapshotSummaryResponse,
} from "@/lib/api";
import {
  UTC_BUCKET_NOTE,
  channelGlyph,
  filtersKey,
  formatCompactNumber,
  formatNumber,
  formatPercent,
  pluralize,
  userDisplayName,
  utcBucketLabel,
} from "@/lib/format";
import type { DashboardTab } from "./tabs";

const AREA_SERIES: AreaSeries[] = [
  { key: "message_emoji", label: "MESSAGE EMOJI", tone: "amber" },
  { key: "reaction", label: "REACTIONS", tone: "blue" },
  { key: "sticker", label: "STICKERS", tone: "mint" },
];

const MESSAGE_CONTEXT_SERIES: AreaSeries[] = [
  { key: "messages", label: "MESSAGES SENT", tone: "blue" },
  { key: "total_emotes", label: "TOTAL EMOTES", tone: "amber" },
];

function TopPanel({
  title,
  titleJp,
  meta,
  onViewAll,
  isPending,
  isError,
  error,
  onRetry,
  isEmpty,
  emptyText,
  wide = false,
  children,
}: {
  title: string;
  titleJp: string;
  meta?: string;
  onViewAll: () => void;
  isPending: boolean;
  isError: boolean;
  error: unknown;
  onRetry: () => void;
  isEmpty: boolean;
  emptyText: string;
  wide?: boolean;
  children: ReactNode;
}) {
  const headingId = useId();
  return (
    <article
      className={wide ? "dea-panel dea-top-panel dea-top-wide" : "dea-panel dea-top-panel"}
      aria-labelledby={headingId}
    >
      <div className="dea-panel-head">
        <div className="dea-top-titles">
          <h3 className="dea-panel-title" id={headingId}>
            {title}
          </h3>
          <span className="dea-panel-meta">
            {titleJp}
            {meta ? ` · ${meta}` : ""}
          </span>
        </div>
        <button
          type="button"
          className="eu-btn dea-btn-sm"
          data-variant="secondary"
          onClick={onViewAll}
          aria-label={`View all ${title.toLowerCase()}`}
        >
          VIEW ALL
        </button>
      </div>
      <div className="dea-top-body">
        {isPending ? (
          <p className="dea-mini-loading" role="status">
            LOADING…
          </p>
        ) : isError ? (
          <p className="dea-mini-error" role="alert">
            {errorMessage(error)}{" "}
            <button type="button" className="dea-link-btn" onClick={onRetry}>
              RETRY
            </button>
          </p>
        ) : isEmpty ? (
          <p className="dea-field-hint">{emptyText}</p>
        ) : (
          children
        )}
      </div>
    </article>
  );
}

export function OverviewTab({
  snapshotId,
  filters,
  summary,
  onViewAll,
}: {
  snapshotId: string;
  filters: AnalyticsFilterParams;
  summary: SnapshotSummaryResponse;
  onViewAll: (tab: DashboardTab) => void;
}) {
  const filterKey = useMemo(() => filtersKey(filters), [filters]);
  const [granularity, setGranularity] = useState<Granularity>("day");
  const { totals, coverage, snapshot } = summary;

  const timeseriesQuery = useQuery({
    queryKey: ["snapshot", snapshotId, "timeseries", granularity, filterKey],
    queryFn: () => getTimeseries(snapshotId, granularity, filters),
    placeholderData: keepPreviousData,
  });

  const topMessageEmojis = useQuery({
    queryKey: ["snapshot", snapshotId, "emojis", "messages", "top", filterKey],
    queryFn: () =>
      getEmojis(snapshotId, { kind: "messages", sort: "count", limit: 5, offset: 0, filters }),
    placeholderData: keepPreviousData,
  });

  const topReactionEmojis = useQuery({
    queryKey: ["snapshot", snapshotId, "emojis", "reactions", "top", filterKey],
    queryFn: () =>
      getEmojis(snapshotId, { kind: "reactions", sort: "count", limit: 5, offset: 0, filters }),
    placeholderData: keepPreviousData,
  });

  const topStickers = useQuery({
    queryKey: ["snapshot", snapshotId, "stickers", "top", filterKey],
    queryFn: () => getStickers(snapshotId, { sort: "count", limit: 5, offset: 0, filters }),
    placeholderData: keepPreviousData,
  });

  const topMembers = useQuery({
    queryKey: ["snapshot", snapshotId, "members", "top", filterKey],
    queryFn: () =>
      getMembers(snapshotId, { sort: "total_actions", limit: 5, offset: 0, filters }),
    placeholderData: keepPreviousData,
  });

  const topChannels = useQuery({
    queryKey: ["snapshot", snapshotId, "channels", "top", filterKey],
    queryFn: () =>
      getChannels(snapshotId, { sort: "total_actions", limit: 5, offset: 0, filters }),
    placeholderData: keepPreviousData,
  });

  const chartData = useMemo<AreaDatum[]>(() => {
    const points = timeseriesQuery.data?.points ?? [];
    const rows: AreaDatum[] = points.map((point) => ({
      bucket: point.bucket_start,
      bucketLabel: utcBucketLabel(point.bucket_start, granularity),
      messages: point.messages,
      total_emotes: point.message_emoji + point.reaction + point.sticker,
      message_emoji: point.message_emoji,
      reaction: point.reaction,
      sticker: point.sticker,
    }));
    // EvaAreaChart draws a band between two points; give a lone bucket a zero
    // baseline bucket before it so the area path has a valid start point.
    if (points.length === 1) {
      const only = points[0].bucket_start;
      const previous =
        granularity === "month"
          ? Date.UTC(new Date(only).getUTCFullYear(), new Date(only).getUTCMonth() - 1, 1)
          : only - (granularity === "week" ? 7 : 1) * 86_400_000;
      rows.unshift({
        bucket: previous,
        bucketLabel: utcBucketLabel(previous, granularity),
        messages: 0,
        total_emotes: 0,
        message_emoji: 0,
        reaction: 0,
        sticker: 0,
      });
    }
    return rows;
  }, [timeseriesQuery.data, granularity]);

  const emotesPerMessage =
    totals.messages_sent > 0 ? totals.total_actions / totals.messages_sent : null;
  const emotesPerMessageLabel =
    emotesPerMessage != null ? emotesPerMessage.toFixed(2) : "—";

  const reactionFilterNote =
    filters.reaction_kind && filters.reaction_kind !== "all"
      ? ` · filter: ${filters.reaction_kind} only`
      : "";
  const sourceFilterNote = filters.emoji_source ? ` · source: ${filters.emoji_source}` : "";

  return (
    <div className="dea-tab-body dea-overview">
      <section aria-label="Snapshot totals" className="dea-stat-grid dea-kpi-grid">
        <EvaStatTile
          label="TOTAL EMOTES"
          labelJp="合計"
          value={formatNumber(totals.total_actions)}
          caption={`Message emoji + reactions + stickers${sourceFilterNote}`}
        />
        <EvaStatTile
          label="MESSAGES SENT"
          labelJp="本文"
          value={formatNumber(totals.messages_sent)}
          caption="All included messages in date, channel & author scope"
        />
        <EvaStatTile
          label="EMOTES / MESSAGE"
          labelJp="密度"
          value={emotesPerMessageLabel}
          unit="/ msg"
          caption="Total emotes divided by messages sent"
        />
        <EvaStatTile
          label="MESSAGE EMOJI"
          labelJp="絵文字"
          value={formatNumber(totals.message_emoji_occurrences)}
          caption={`${formatNumber(totals.message_emoji_custom_occurrences)} custom · ${formatNumber(
            totals.message_emoji_unicode_occurrences,
          )} Unicode glyphs`}
        />
        <EvaStatTile
          label="REACTION ADDS"
          labelJp="反応"
          value={formatNumber(totals.reaction_adds)}
          caption={`${formatNumber(totals.reaction_normal_adds)} normal · ${formatNumber(
            totals.reaction_burst_adds,
          )} super${reactionFilterNote}`}
        />
        <EvaStatTile
          label="STICKER SENDS"
          labelJp="スタンプ"
          value={formatNumber(totals.sticker_sends)}
          caption={`${formatNumber(totals.messages_with_stickers)} messages · ${formatNumber(
            totals.sticker_users,
          )} users`}
        />
        <EvaStatTile
          label="UNIQUE EMOJI / STICKERS"
          labelJp="資産"
          value={`${formatNumber(totals.unique_message_emojis)} / ${formatNumber(totals.unique_stickers)}`}
          unit="msg emoji / stickers"
          caption={`${formatNumber(totals.unique_reaction_emojis)} reaction emoji · ${formatNumber(
            totals.emoji_users,
          )} emoji users`}
        />
        <EvaStatTile
          label="ACTIVE MEMBERS"
          labelJp="参加者"
          value={formatNumber(totals.unique_members)}
          caption={`${formatNumber(totals.emoji_users)} emoji · ${formatNumber(
            totals.reaction_users,
          )} reaction users · ${formatNumber(totals.sticker_users)} sticker users`}
        />
      </section>

      <section className="dea-chart-block" aria-labelledby="dea-activity-title">
        <div className="dea-chart-toolbar">
          <div>
            <h3 className="dea-section-title" id="dea-activity-title">
              ACTIVITY OVER TIME
            </h3>
            <p className="dea-section-desc">
              Stacked emote totals (top) and message volume versus total emotes (below) per UTC
              bucket for the active filters. {UTC_BUCKET_NOTE}
            </p>
          </div>
          <div className="dea-chart-granularity">
            <span className="dea-control-label" id="dea-granularity-label">
              BUCKET · UTC
            </span>
            <SegmentedControl
              value={granularity}
              onValueChange={(value) => {
                if (value === "day" || value === "week" || value === "month") {
                  setGranularity(value);
                }
              }}
              className="eu-seg dea-filter-seg"
              aria-labelledby="dea-granularity-label"
            >
              <SegmentedControlItem value="day" className="eu-seg-item">
                DAY
              </SegmentedControlItem>
              <SegmentedControlItem value="week" className="eu-seg-item">
                WEEK
              </SegmentedControlItem>
              <SegmentedControlItem value="month" className="eu-seg-item">
                MONTH
              </SegmentedControlItem>
            </SegmentedControl>
          </div>
        </div>

        {timeseriesQuery.isPending ? (
          <LoadingPanel label="Loading activity chart" />
        ) : timeseriesQuery.isError ? (
          <ErrorPanel
            title="COULD NOT LOAD ACTIVITY"
            error={timeseriesQuery.error}
            onRetry={() => void timeseriesQuery.refetch()}
          />
        ) : chartData.length === 0 ? (
          <EmptyState
            title="NO ACTIVITY IN THIS SCOPE"
            description="No messages, message emoji, reactions or stickers match the active filters and date range. Try widening the dates or resetting filters."
          />
        ) : (
          <>
            <EvaAreaChart
              className="dea-chart"
              data={chartData}
              xKey="bucketLabel"
              series={AREA_SERIES}
              stacked
              axes
              legend
              height={280}
              title="EMOTE ACTIVITY"
              titleJp="使用推移"
              description={`Message emoji, reaction adds and sticker sends · ${granularity} buckets (UTC) · ${
                snapshot.date_from != null || snapshot.date_to != null ? "date-filtered" : "all dates"
              }`}
              formatY={formatCompactNumber}
              footer={`Buckets are aligned to UTC days, weeks (Monday start) and months. Reaction timing uses the reacted-to message's timestamp.${reactionFilterNote ? ` Reaction kind filter: ${filters.reaction_kind}.` : ""}`}
              footerNote={`GRANULARITY: ${granularity.toUpperCase()} · UTC BUCKETS`}
            />
            <EvaLineChart
              className="dea-chart dea-message-context-chart"
              data={chartData}
              xKey="bucketLabel"
              series={MESSAGE_CONTEXT_SERIES}
              dots={chartData.length <= 14}
              legend
              height={220}
              title="MESSAGES VS EMOTES"
              titleJp="本文対比"
              description={`Messages sent compared with total emotes · ${granularity} buckets (UTC) · message counts ignore emoji source and reaction-kind filters`}
              formatY={formatCompactNumber}
              footer={`In the active scope: ${formatNumber(totals.messages_sent)} messages sent · ${formatNumber(
                totals.total_actions,
              )} total emotes · ${emotesPerMessageLabel} per message. Message volume uses only the date, channel and author scope.`}
              footerNote="SAME BUCKETS AS EMOTE ACTIVITY · UTC"
            />
          </>
        )}
      </section>

      <Collapsible
        className="eu-collapsible dea-collapsible"
        defaultOpen={coverage.warnings.length > 0}
      >
        <div className="eu-coll-head">
          <div>
            <div className="eu-coll-jp" lang="ja">
              走査範囲
            </div>
            <div className="eu-coll-title">COVERAGE &amp; DATA QUALITY</div>
          </div>
          <div className="dea-coll-summary">
            <span className="dea-coll-stat">
              {formatNumber(coverage.channels_done)} / {formatNumber(coverage.channels_total)}{" "}
              channels done
            </span>
            {coverage.channels_skipped > 0 ? (
              <Badge>{formatNumber(coverage.channels_skipped)} SKIPPED</Badge>
            ) : null}
            {coverage.channels_failed > 0 ? (
              <Badge variant="emergency">{formatNumber(coverage.channels_failed)} FAILED</Badge>
            ) : null}
            {coverage.warnings.length > 0 ? (
              <Badge variant="blue">{formatNumber(coverage.warnings.length)} WARNINGS</Badge>
            ) : (
              <Badge variant="mint">NO WARNINGS</Badge>
            )}
            <CollapsibleTrigger className="eu-btn dea-btn-sm" data-variant="secondary">
              DETAILS
            </CollapsibleTrigger>
          </div>
        </div>
        <CollapsiblePanel className="eu-coll-panel">
          <dl className="dea-meta-grid">
            <div>
              <dt>CHANNELS COMPLETED</dt>
              <dd>
                {formatNumber(coverage.channels_done)} / {formatNumber(coverage.channels_total)}
              </dd>
            </div>
            <div>
              <dt>CHANNELS SKIPPED</dt>
              <dd>{formatNumber(coverage.channels_skipped)}</dd>
            </div>
            <div>
              <dt>CHANNELS FAILED</dt>
              <dd>{formatNumber(coverage.channels_failed)}</dd>
            </div>
            <div>
              <dt>MESSAGES SCANNED</dt>
              <dd>{formatNumber(coverage.messages_scanned)}</dd>
            </div>
            <div>
              <dt>MESSAGES INCLUDED</dt>
              <dd>{formatNumber(coverage.messages_included)}</dd>
            </div>
            <div>
              <dt>WARNINGS</dt>
              <dd>{formatNumber(coverage.warnings.length)}</dd>
            </div>
          </dl>
          {coverage.warnings.length > 0 ? (
            <ul className="dea-warning-list">
              {coverage.warnings.map((warning, index) => (
                <li key={`${warning.code}-${warning.channel_id ?? "global"}-${index}`}>
                  <Badge>{warning.code.toUpperCase()}</Badge> <span>{warning.message}</span>
                  {warning.channel_id ? (
                    <span className="dea-cell-sub"> · channel {warning.channel_id}</span>
                  ) : null}
                </li>
              ))}
            </ul>
          ) : (
            <p className="dea-field-hint">No warnings were recorded for this snapshot.</p>
          )}
          <p className="dea-field-hint">
            Coverage describes the whole snapshot. Totals, charts and tables in every tab reflect
            the active filters and only include channels that completed.
          </p>
        </CollapsiblePanel>
      </Collapsible>

      <section aria-labelledby="dea-top-title">
        <div className="dea-section-head">
          <div>
            <h2 className="dea-section-title" id="dea-top-title">
              TOP 5 LEADERBOARDS
            </h2>
            <p className="dea-section-desc">
              The highest-activity emoji, stickers, members and channels for the active filters.
              Open any list for the full searchable table.
            </p>
          </div>
          <span className="dea-section-meta">
            {pluralize(coverage.channels_done, "channel")} covered
          </span>
        </div>

        <div className="dea-top-grid">
          <TopPanel
            title="MESSAGE EMOJIS"
            titleJp="絵文字"
            onViewAll={() => onViewAll("message-emojis")}
            isPending={topMessageEmojis.isPending}
            isError={topMessageEmojis.isError}
            error={topMessageEmojis.error}
            onRetry={() => void topMessageEmojis.refetch()}
            isEmpty={(topMessageEmojis.data?.items.length ?? 0) === 0}
            emptyText="No message emoji in this filter scope."
          >
            <div className="eu-table-wrap">
              <table className="eu-table dea-table dea-top-table">
                <thead>
                  <tr>
                    <th scope="col">#</th>
                    <th scope="col">Emoji</th>
                    <th scope="col">Count</th>
                    <th scope="col">Share</th>
                  </tr>
                </thead>
                <tbody>
                  {topMessageEmojis.data?.items.map((row, index) => (
                    <tr key={row.emoji_key}>
                      <td className="eu-td-mono dea-rank">{index + 1}</td>
                      <td>
                        <EmojiCell
                          size="sm"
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
                      <td className="eu-td-mono dea-num dea-num-strong">
                        {formatNumber(row.count)}
                      </td>
                      <td className="eu-td-mono dea-num">{formatPercent(row.share)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </TopPanel>

          <TopPanel
            title="REACTION EMOJIS"
            titleJp="反応"
            meta={
              filters.reaction_kind && filters.reaction_kind !== "all"
                ? `${filters.reaction_kind} only`
                : undefined
            }
            onViewAll={() => onViewAll("reactions")}
            isPending={topReactionEmojis.isPending}
            isError={topReactionEmojis.isError}
            error={topReactionEmojis.error}
            onRetry={() => void topReactionEmojis.refetch()}
            isEmpty={(topReactionEmojis.data?.items.length ?? 0) === 0}
            emptyText="No reaction adds in this filter scope."
          >
            <div className="eu-table-wrap">
              <table className="eu-table dea-table dea-top-table">
                <thead>
                  <tr>
                    <th scope="col">#</th>
                    <th scope="col">Emoji</th>
                    <th scope="col">Adds</th>
                    <th scope="col">Share</th>
                  </tr>
                </thead>
                <tbody>
                  {topReactionEmojis.data?.items.map((row, index) => (
                    <tr key={row.emoji_key}>
                      <td className="eu-td-mono dea-rank">{index + 1}</td>
                      <td>
                        <EmojiCell
                          size="sm"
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
                      <td className="eu-td-mono dea-num dea-num-strong">
                        {formatNumber(row.count)}
                      </td>
                      <td className="eu-td-mono dea-num">{formatPercent(row.share)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </TopPanel>

          <TopPanel
            title="STICKERS"
            titleJp="スタンプ"
            onViewAll={() => onViewAll("stickers")}
            isPending={topStickers.isPending}
            isError={topStickers.isError}
            error={topStickers.error}
            onRetry={() => void topStickers.refetch()}
            isEmpty={(topStickers.data?.items.length ?? 0) === 0}
            emptyText="No sticker sends in this filter scope."
          >
            <div className="eu-table-wrap">
              <table className="eu-table dea-table dea-top-table">
                <thead>
                  <tr>
                    <th scope="col">#</th>
                    <th scope="col">Sticker</th>
                    <th scope="col">Sends</th>
                    <th scope="col">Share</th>
                  </tr>
                </thead>
                <tbody>
                  {topStickers.data?.items.map((row, index) => (
                    <tr key={row.sticker_id}>
                      <td className="eu-td-mono dea-rank">{index + 1}</td>
                      <td>
                        <StickerCell
                          size="sm"
                          sticker={{
                            stickerId: row.sticker_id,
                            name: row.name,
                            formatType: row.format_type,
                          }}
                        />
                      </td>
                      <td className="eu-td-mono dea-num dea-num-strong">
                        {formatNumber(row.count)}
                      </td>
                      <td className="eu-td-mono dea-num">{formatPercent(row.share)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </TopPanel>

          <TopPanel
            title="MEMBERS"
            titleJp="参加者"
            onViewAll={() => onViewAll("members")}
            isPending={topMembers.isPending}
            isError={topMembers.isError}
            error={topMembers.error}
            onRetry={() => void topMembers.refetch()}
            isEmpty={(topMembers.data?.items.length ?? 0) === 0}
            emptyText="No member activity in this filter scope."
          >
            <div className="eu-table-wrap">
              <table className="eu-table dea-table dea-top-table">
                <thead>
                  <tr>
                    <th scope="col">#</th>
                    <th scope="col">Member</th>
                    <th scope="col">Actions</th>
                  </tr>
                </thead>
                <tbody>
                  {topMembers.data?.items.map((row, index) => (
                    <tr key={row.user.id}>
                      <td className="eu-td-mono dea-rank">{index + 1}</td>
                      <td>
                        <span className="dea-user-inline">
                          <UserAvatar user={row.user} size={26} />
                          <span className="dea-user-inline-meta">
                            <span className="dea-user-inline-name">
                              {userDisplayName(row.user)}
                            </span>
                            <span className="dea-cell-sub">@{row.user.username}</span>
                          </span>
                        </span>
                      </td>
                      <td className="eu-td-mono dea-num dea-num-strong">
                        {formatNumber(row.total_actions)}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </TopPanel>

          <TopPanel
            title="CHANNELS"
            titleJp="チャンネル"
            onViewAll={() => onViewAll("channels")}
            isPending={topChannels.isPending}
            isError={topChannels.isError}
            error={topChannels.error}
            onRetry={() => void topChannels.refetch()}
            isEmpty={(topChannels.data?.items.length ?? 0) === 0}
            emptyText="No channel activity in this filter scope."
            wide
          >
            <div className="eu-table-wrap">
              <table className="eu-table dea-table dea-top-table">
                <thead>
                  <tr>
                    <th scope="col">#</th>
                    <th scope="col">Channel</th>
                    <th scope="col">Actions</th>
                    <th scope="col">Emoji</th>
                    <th scope="col">Reactions</th>
                    <th scope="col">Stickers</th>
                  </tr>
                </thead>
                <tbody>
                  {topChannels.data?.items.map((row, index) => (
                    <tr key={row.channel_id}>
                      <td className="eu-td-mono dea-rank">{index + 1}</td>
                      <td>
                        <span className="dea-channel-name">
                          <span className="dea-channel-glyph" aria-hidden="true">
                            {channelGlyph(row.kind)}
                          </span>
                          <span>{row.name}</span>
                          <KindTag kind={row.kind} />
                          {row.is_thread ? <Badge variant="blue">THREAD</Badge> : null}
                        </span>
                        <span className="dea-cell-sub dea-cell-block">
                          {row.is_thread
                            ? `Thread in ${row.parent_name ?? "channel"}`
                            : (row.parent_name ?? "No category")}
                        </span>
                      </td>
                      <td className="eu-td-mono dea-num dea-num-strong">
                        {formatNumber(row.total_actions)}
                      </td>
                      <td className="eu-td-mono dea-num">{formatNumber(row.emoji_occurrences)}</td>
                      <td className="eu-td-mono dea-num">{formatNumber(row.reaction_adds)}</td>
                      <td className="eu-td-mono dea-num">{formatNumber(row.sticker_sends)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </TopPanel>
        </div>
      </section>
    </div>
  );
}
