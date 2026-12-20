import { useQuery } from "@tanstack/react-query";
import { Link } from "react-router-dom";
import { Badge } from "@/components/Badges";
import { AppPage } from "@/components/Page";
import { EmptyState, ErrorPanel, LoadingPanel } from "@/components/States";
import { GuildIcon } from "@/components/UserAvatar";
import { useAuth } from "@/auth/AuthContext";
import { getGuilds, type GuildListItem } from "@/lib/api";
import { formatNumber } from "@/lib/format";

function GuildCard({ guild, isAdmin }: { guild: GuildListItem; isAdmin: boolean }) {
  const isGuildAdmin = guild.role === "admin";
  return (
    <article className="dea-guild-card" aria-labelledby={`dea-guild-${guild.id}`}>
      <div className="dea-guild-card-head">
        <GuildIcon guildId={guild.id} name={guild.name} icon={guild.icon} size={52} />
        <div className="dea-guild-card-title">
          <h2 className="dea-guild-name" id={`dea-guild-${guild.id}`}>
            <Link to={`/guilds/${guild.id}`} className="dea-guild-link">
              {guild.name}
            </Link>
          </h2>
          <span className="dea-guild-id">ID {guild.id}</span>
        </div>
        <Badge variant={isGuildAdmin ? "mint" : "blue"}>
          {isGuildAdmin ? "ADMIN" : "READ-ONLY"}
        </Badge>
      </div>

      <dl className="dea-guild-stats">
        <div>
          <dt>COMPLETED SNAPSHOTS</dt>
          <dd>{formatNumber(guild.snapshot_count)}</dd>
        </div>
        <div>
          <dt>SCAN STATUS</dt>
          <dd>
            {isGuildAdmin && guild.active_scan_id ? (
              <span className="dea-inline-status">
                <Badge variant="blue">SCANNING</Badge>
              </span>
            ) : (
              "IDLE"
            )}
          </dd>
        </div>
      </dl>

      <div className="dea-guild-actions">
        <Link to={`/guilds/${guild.id}`} className="eu-btn" data-variant="primary">
          {isGuildAdmin && isAdmin ? "OPEN SERVER" : "VIEW SNAPSHOTS"}
        </Link>
        {guild.latest_snapshot_id ? (
          <Link to={`/snapshots/${guild.latest_snapshot_id}`} className="eu-btn" data-variant="secondary">
            LATEST SNAPSHOT
          </Link>
        ) : null}
        {isGuildAdmin && guild.active_scan_id ? (
          <Link to={`/scans/${guild.active_scan_id}`} className="eu-btn" data-variant="secondary">
            ACTIVE SCAN
          </Link>
        ) : null}
      </div>
    </article>
  );
}

export function GuildsPage() {
  const { isAdmin } = useAuth();
  const guildsQuery = useQuery({
    queryKey: ["guilds"],
    queryFn: getGuilds,
    staleTime: 15_000,
    refetchInterval: (query) =>
      query.state.data?.guilds.some((guild) => guild.active_scan_id) ? 5_000 : false,
  });

  const guilds = guildsQuery.data?.guilds ?? [];

  return (
    <AppPage>
      <section className="dea-page-head">
        <div>
          <p className="dea-eyebrow">SERVER DIRECTORY // サーバー一覧</p>
          <h1 className="dea-page-title">
            {isAdmin ? "SELECT A SERVER TO ANALYZE" : "YOUR SERVERS"}
          </h1>
          <p className="dea-page-desc">
            {isAdmin
              ? "Administrator access. Open a server to start a new scan or review its completed snapshots and scan history."
              : "Read-only access. Open a server to explore completed emote and sticker snapshots that include your captured activity."}
          </p>
        </div>
      </section>

      {guildsQuery.isPending ? (
        <LoadingPanel label="Loading servers" />
      ) : guildsQuery.isError ? (
        <ErrorPanel
          title="COULD NOT LOAD SERVERS"
          error={guildsQuery.error}
          onRetry={() => void guildsQuery.refetch()}
        />
      ) : guilds.length === 0 ? (
        <EmptyState
          title={isAdmin ? "NO SERVERS WITH THE BOT INSTALLED" : "NO SERVERS AVAILABLE YET"}
          description={
            isAdmin
              ? "The analyzer bot isn't installed in any Discord server this account can manage. Install the bot in a server, then reload this page."
              : "Your Discord account isn't a current member of a server with the analyzer bot, or no completed snapshots include your captured activity yet. Ask a server administrator to install the bot or run a scan, then sign in again."
          }
        />
      ) : (
        <section className="dea-guild-grid" aria-label="Accessible servers">
          {guilds.map((guild) => (
            <GuildCard key={guild.id} guild={guild} isAdmin={isAdmin} />
          ))}
        </section>
      )}
    </AppPage>
  );
}
