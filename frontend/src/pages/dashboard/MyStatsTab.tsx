import { useMemo } from "react";
import { useQuery } from "@tanstack/react-query";
import { Badge } from "@/components/Badges";
import { EvaLineChart } from "@/components/evangelion/line-chart";
import { EvaStatTile } from "@/components/evangelion/sync/stat-tile";
import { ErrorPanel, LoadingPanel } from "@/components/States";
import { UserAvatar } from "@/components/UserAvatar";
import {
  getMyStats,
  type AnalyticsFilterParams,
  type SnapshotSummaryResponse,
} from "@/lib/api";
import {
  filtersKey,
  formatCompactNumber,
  formatNumber,
  formatPercent,
  userDisplayName,
  utcBucketLabel,
} from "@/lib/format";
import { DetailChannels, DetailEmojis } from "./shared";

const MY_SERIES = [
  { key: "messages", label: "MESSAGES SENT", tone: "blue" as const },
  { key: "total_emotes", label: "TOTAL EMOTES", tone: "amber" as const },
];

/**
 * Personal slice of the snapshot for the signed-in Discord account. Uses the
 * same global filters as every other tab and always charts the full snapshot
 * window, with an explicit zero/not-captured notice when there is no activity.
 */
export function MyStatsTab({
  snapshotId,
  filters,
  summary,
}: {
  snapshotId: string;
  filters: AnalyticsFilterParams;
  summary: SnapshotSummaryResponse;
}) {
  const filterKey = useMemo(() => filtersKey(filters), [filters]);
  const query = useQuery({
    queryKey: ["snapshot", snapshotId, "me", filterKey],
    queryFn: () => getMyStats(snapshotId, filters),
  });

  const chartData = useMemo(() => {
    const points = query.data?.timeseries ?? [];
    return points.map((point) => ({
      bucket: point.bucket_start,
      bucketLabel: utcBucketLabel(point.bucket_start, "day"),
      messages: point.messages,
      total_emotes: point.message_emoji + point.reaction + point.sticker,
    }));
  }, [query.data?.timeseries]);

  if (query.isPending) {
    return (
      <div className="dea-tab-body">
        <LoadingPanel label="Loading your snapshot stats" />
      </div>
    );
  }

  if (query.isError) {
    return (
      <div className="dea-tab-body">
        <ErrorPanel
          title="COULD NOT LOAD YOUR STATS"
          error={query.error}
          onRetry={() => void query.refetch()}
        />
      </div>
    );
  }

  const detail = query.data;
  if (!detail) return null;

  const totalActions = detail.total_actions;
  const messagesSent = detail.messages_sent;
  const density = messagesSent > 0 ? totalActions / messagesSent : null;
  const densityLabel = density != null ? density.toFixed(2) : "—";
  const snapshotEmotes = summary.totals.total_actions;
  const snapshotMessages = summary.totals.messages_sent;
  const emotesShare = snapshotEmotes > 0 ? totalActions / snapshotEmotes : null;
  const messagesShare = snapshotMessages > 0 ? messagesSent / snapshotMessages : null;
  const hasActivity = totalActions > 0 || messagesSent > 0;
  const display = userDisplayName(detail.member);

  return (
    <div className="dea-tab-body dea-overview dea-my-stats">
      <section className="dea-my-hero" aria-labelledby="dea-my-stats-name">
        <UserAvatar user={detail.member} size={64} />
        <div className="dea-detail-identity-meta">
          <div>
            <p className="dea-eyebrow dea-my-eyebrow">PERSONAL SNAPSHOT // 個人統計</p>
            <h2 className="dea-my-name" id="dea-my-stats-name">
              {display}
            </h2>
          </div>
          <div className="dea-detail-tags">
            {detail.rank != null ? (
              <Badge variant="mint">
                RANK #{formatNumber(detail.rank)} OF {formatNumber(detail.ranked_members)}
              </Badge>
            ) : null}
            {detail.in_snapshot ? (
              <Badge variant="blue">CAPTURED IN SNAPSHOT</Badge>
            ) : (
              <Badge>NOT CAPTURED IN SNAPSHOT</Badge>
            )}
          </div>
          <span className="dea-detail-key">
            @{detail.member.username} · USER ID {detail.member.id}
          </span>
        </div>
      </section>

      {!hasActivity ? (
        <p className="dea-my-note" role="status">
          {detail.in_snapshot
            ? "No messages or emote activity from your account match the active dashboard filters in this snapshot. Widen the date range or reset filters to see your activity."
            : "Your Discord account was not captured in this snapshot. If you are an admin who is not a member of this server, or your activity falls outside the scanned channels and time window, your stats show zeros."}
        </p>
      ) : null}

      <section aria-label="Your snapshot totals" className="dea-stat-grid dea-kpi-grid">
        <EvaStatTile
          label="MY TOTAL EMOTES"
          labelJp="合計"
          value={formatNumber(totalActions)}
          caption={
            emotesShare != null
              ? `${formatPercent(emotesShare)} of all emotes in this snapshot`
              : "Message emoji + reactions + stickers"
          }
        />
        <EvaStatTile
          label="MY MESSAGES SENT"
          labelJp="発言"
          value={formatNumber(messagesSent)}
          caption={
            messagesShare != null
              ? `${formatPercent(messagesShare)} of all messages in this snapshot`
              : "Included messages from your account"
          }
        />
        <EvaStatTile
          label="MY EMOTES / MESSAGE"
          labelJp="密度"
          value={densityLabel}
          unit="/ msg"
          caption="Your total emotes divided by your messages"
        />
        <EvaStatTile
          label="MY EMOJI"
          labelJp="絵文字"
          value={formatNumber(detail.emoji_occurrences)}
          caption={`${formatNumber(detail.emoji_messages)} messages with emoji`}
        />
        <EvaStatTile
          label="MY REACTIONS"
          labelJp="反応"
          value={formatNumber(detail.reaction_adds)}
          caption={`${formatNumber(detail.normal_reactions)} normal · ${formatNumber(
            detail.super_reactions,
          )} super`}
        />
        <EvaStatTile
          label="MY STICKERS"
          labelJp="スタンプ"
          value={formatNumber(detail.sticker_sends)}
          caption="Stickers on your messages"
        />
        <EvaStatTile
          label="MY RANK"
          labelJp="順位"
          value={detail.rank != null ? `#${formatNumber(detail.rank)}` : "—"}
          caption={
            detail.rank != null
              ? `By total emotes among ${formatNumber(detail.ranked_members)} active members`
              : `No emote actions in scope · ${formatNumber(detail.ranked_members)} active members`
          }
        />
        <EvaStatTile
          label="ACTIVE DAYS"
          labelJp="日数"
          value={formatNumber(detail.active_days)}
          caption="UTC days with your messages or emotes"
        />
      </section>

      <section className="dea-chart-block" aria-labelledby="dea-my-activity-title">
        <div className="dea-chart-toolbar">
          <div>
            <h3 className="dea-section-title" id="dea-my-activity-title">
              MY ACTIVITY OVER TIME
            </h3>
            <p className="dea-section-desc">
              Your messages sent and total emotes (message emoji + reactions + stickers) per UTC
              day across the full snapshot window for the active filters.
            </p>
          </div>
        </div>

        {chartData.length === 0 ? (
          <p className="dea-field-hint">No daily timeline is available for this snapshot.</p>
        ) : (
          <EvaLineChart
            className="dea-chart"
            data={chartData}
            xKey="bucketLabel"
            series={MY_SERIES}
            dots={chartData.length <= 14}
            legend
            height={270}
            title="MY DAILY ACTIVITY"
            titleJp="個人推移"
            description="Messages you sent compared with your total emotes per UTC day across the full snapshot window."
            formatY={formatCompactNumber}
            footer="Your message volume uses date, channel and author scope; emote totals also respond to the emoji source and reaction kind filters. The timeline always spans the full snapshot window."
            footerNote="FULL SNAPSHOT WINDOW · UTC DAYS"
          />
        )}
      </section>

      <div className="dea-detail-columns dea-my-breakdowns">
        <DetailEmojis emojis={detail.top_emojis} label="EMOTES" />
        <DetailChannels channels={detail.channels} label="EMOTES" showMessagesSent />
      </div>
    </div>
  );
}
