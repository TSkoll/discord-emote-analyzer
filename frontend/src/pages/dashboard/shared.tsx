import type { ReactNode } from "react";
import { Badge } from "@/components/Badges";
import { EmojiCell } from "@/components/EmojiCell";
import { EvaLineChart } from "@/components/evangelion/line-chart";
import { UserAvatar } from "@/components/UserAvatar";
import type {
  CountPoint,
  DetailChannelRow,
  DetailEmojiRow,
  DetailUserRow,
} from "@/lib/api";
import {
  formatCompactNumber,
  formatNumber,
  utcBucketLabel,
  userDisplayName,
} from "@/lib/format";

export function DetailMetrics({
  items,
}: {
  items: { label: string; value: ReactNode; caption?: string }[];
}) {
  return (
    <dl className="dea-detail-metrics">
      {items.map((item) => (
        <div key={item.label}>
          <dt>{item.label}</dt>
          <dd>{item.value}</dd>
          {item.caption ? <span className="dea-detail-metric-caption">{item.caption}</span> : null}
        </div>
      ))}
    </dl>
  );
}

/** Daily usage chart for an emoji or sticker detail dialog (UTC day buckets). */
export function DetailDailyChart({
  points,
  title = "DAILY USES",
  description,
  seriesLabel = "USES",
}: {
  points: CountPoint[];
  title?: string;
  description: string;
  seriesLabel?: string;
}) {
  if (points.length === 0) {
    return (
      <section className="dea-detail-section" aria-label={title}>
        <h3 className="dea-detail-heading">{title}</h3>
        <p className="dea-field-hint">No dated usage in the current filter scope.</p>
      </section>
    );
  }

  const data = points.map((point) => ({
    label: utcBucketLabel(point.bucket_start, "day"),
    uses: point.count,
  }));

  return (
    <section className="dea-detail-section" aria-label={title}>
      <EvaLineChart
        className="dea-detail-chart"
        data={data}
        xKey="label"
        series={[{ key: "uses", label: seriesLabel, tone: "amber" }]}
        height={210}
        title={title}
        titleJp="日別"
        description={description}
        dots={points.length <= 12}
        formatY={formatCompactNumber}
        footerNote="FULL SNAPSHOT WINDOW · UTC DAYS"
      />
    </section>
  );
}

export function DetailUsers({
  users,
  label = "USES",
}: {
  users: DetailUserRow[];
  label?: string;
}) {
  return (
    <section className="dea-detail-section" aria-label="Top users">
      <h3 className="dea-detail-heading">TOP USERS</h3>
      {users.length === 0 ? (
        <p className="dea-field-hint">No user breakdown available in this scope.</p>
      ) : (
        <div className="eu-table-wrap">
          <table className="eu-table dea-table dea-detail-table">
            <thead>
              <tr>
                <th scope="col">#</th>
                <th scope="col">User</th>
                <th scope="col">{label}</th>
              </tr>
            </thead>
            <tbody>
              {users.map((user, index) => {
                const display = userDisplayName(user);
                return (
                  <tr key={user.user_id}>
                    <td className="eu-td-mono dea-rank">{index + 1}</td>
                    <td>
                      <span className="dea-user-inline">
                        <UserAvatar
                          user={{
                            id: user.user_id,
                            username: user.username,
                            global_name: user.global_name,
                            avatar: user.avatar,
                          }}
                          size={26}
                        />
                        <span className="dea-user-inline-meta">
                          <span className="dea-user-inline-name">{display}</span>
                          <span className="dea-cell-sub">@{user.username}</span>
                        </span>
                        {user.is_bot ? <Badge variant="blue">BOT</Badge> : null}
                        {user.is_webhook ? <Badge>WEBHOOK</Badge> : null}
                      </span>
                    </td>
                    <td className="eu-td-mono dea-num">{formatNumber(user.count)}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}

export function DetailEmojis({
  emojis,
  label = "USES",
}: {
  emojis: DetailEmojiRow[];
  label?: string;
}) {
  return (
    <section className="dea-detail-section" aria-label="Top emojis">
      <h3 className="dea-detail-heading">TOP EMOJIS</h3>
      {emojis.length === 0 ? (
        <p className="dea-field-hint">No emoji breakdown available in this scope.</p>
      ) : (
        <div className="eu-table-wrap">
          <table className="eu-table dea-table dea-detail-table">
            <thead>
              <tr>
                <th scope="col">#</th>
                <th scope="col">Emoji</th>
                <th scope="col">{label}</th>
              </tr>
            </thead>
            <tbody>
              {emojis.map((row, index) => (
                <tr key={row.emoji.emoji_key}>
                  <td className="eu-td-mono dea-rank">{index + 1}</td>
                  <td>
                    <EmojiCell
                      emoji={{
                        emojiKey: row.emoji.emoji_key,
                        kind: row.emoji.kind,
                        customEmojiId: row.emoji.custom_emoji_id,
                        name: row.emoji.name,
                        display: row.emoji.display,
                        animated: row.emoji.animated,
                      }}
                      size="sm"
                    />
                  </td>
                  <td className="eu-td-mono dea-num">{formatNumber(row.count)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}

export function DetailChannels({
  channels,
  label = "USES",
  showMessagesSent = false,
}: {
  channels: (DetailChannelRow & { messages_sent?: number })[];
  label?: string;
  /** Adds a Messages sent column (used by the My Stats top channels table). */
  showMessagesSent?: boolean;
}) {
  return (
    <section className="dea-detail-section" aria-label="Top channels">
      <h3 className="dea-detail-heading">TOP CHANNELS</h3>
      {channels.length === 0 ? (
        <p className="dea-field-hint">No channel breakdown available in this scope.</p>
      ) : (
        <div className="eu-table-wrap">
          <table className="eu-table dea-table dea-detail-table">
            <thead>
              <tr>
                <th scope="col">Channel</th>
                <th scope="col">{label}</th>
                {showMessagesSent ? <th scope="col">Messages sent</th> : null}
              </tr>
            </thead>
            <tbody>
              {channels.map((channel) => (
                <tr key={channel.channel_id}>
                  <td>
                    <span className="dea-channel-name">
                      <span className="dea-channel-glyph" aria-hidden="true">
                        #
                      </span>
                      <span>{channel.name}</span>
                    </span>
                    <span className="dea-cell-sub">ID {channel.channel_id}</span>
                  </td>
                  <td className="eu-td-mono dea-num">{formatNumber(channel.count)}</td>
                  {showMessagesSent ? (
                    <td className="eu-td-mono dea-num">
                      {formatNumber(channel.messages_sent ?? 0)}
                    </td>
                  ) : null}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}
