import { useMemo, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, useParams } from "react-router-dom";
import {
  AlertDialog,
  AlertDialogBackdrop,
  AlertDialogClose,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogTitle,
} from "@ui-sdk/react/alert-dialog";
import { useAuth } from "@/auth/AuthContext";
import { Badge, StatusBadge } from "@/components/Badges";
import { AppPage } from "@/components/Page";
import { EmptyState, ErrorPanel, LoadingPanel, NotFoundView, errorMessage } from "@/components/States";
import { GuildIcon } from "@/components/UserAvatar";
import {
  cancelScan,
  deleteScan,
  getGuilds,
  getScans,
  getSnapshots,
  resumeScan,
  type ScanDetailResponse,
  type ScanListResponse,
  type ScanSummary,
  type SnapshotListItem,
} from "@/lib/api";
import {
  describeDateWindow,
  formatDateTime,
  formatNumber,
  userDisplayName,
} from "@/lib/format";

type ConfirmAction = { type: "cancel" | "delete"; scan: ScanSummary };

function isActiveStatus(status: ScanSummary["status"]): boolean {
  return status === "queued" || status === "running";
}

function SnapshotCard({ snapshot, latest }: { snapshot: SnapshotListItem; latest: boolean }) {
  return (
    <article className="dea-snap-card" aria-labelledby={`dea-snap-${snapshot.id}`}>
      <div className="dea-snap-card-head">
        <div>
          <p className="dea-snap-kicker">SNAPSHOT // 解析結果</p>
          <h3 className="dea-snap-title" id={`dea-snap-${snapshot.id}`}>
            <Link to={`/snapshots/${snapshot.id}`} className="dea-guild-link">
              {formatDateTime(snapshot.completed_at ?? snapshot.cutoff_at)}
            </Link>
          </h3>
        </div>
        {latest ? <Badge variant="mint">LATEST</Badge> : null}
      </div>
      <p className="dea-snap-window">
        {describeDateWindow(snapshot.date_from, snapshot.date_to, snapshot.cutoff_at)}
      </p>
      <dl className="dea-snap-stats">
        <div>
          <dt>Messages</dt>
          <dd>{formatNumber(snapshot.messages_included)}</dd>
        </div>
        <div>
          <dt>Emoji</dt>
          <dd>{formatNumber(snapshot.message_emoji_occurrences)}</dd>
        </div>
        <div>
          <dt>Reactions</dt>
          <dd>{formatNumber(snapshot.reaction_adds)}</dd>
        </div>
        <div>
          <dt>Stickers</dt>
          <dd>{formatNumber(snapshot.stickers_sent)}</dd>
        </div>
      </dl>
      <div className="dea-snap-card-foot">
        <span className="dea-cell-sub">
          {formatNumber(snapshot.channels_done)} / {formatNumber(snapshot.channels_total)} channels
          completed
        </span>
        <Link to={`/snapshots/${snapshot.id}`} className="eu-btn dea-btn-sm" data-variant="primary">
          OPEN DASHBOARD
        </Link>
      </div>
    </article>
  );
}

export function GuildHomePage() {
  const { guildId = "" } = useParams();
  const { isAdmin } = useAuth();
  const queryClient = useQueryClient();
  const [confirm, setConfirm] = useState<ConfirmAction | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);

  const guildsQuery = useQuery({ queryKey: ["guilds"], queryFn: getGuilds });

  const guild = guildsQuery.data?.guilds.find((item) => item.id === guildId) ?? null;
  const canUseGuild = Boolean(guild);

  const scansQuery = useQuery({
    queryKey: ["scans"],
    queryFn: getScans,
    enabled: isAdmin && canUseGuild,
    refetchInterval: (query) =>
      query.state.data?.scans.some((scan) => isActiveStatus(scan.status)) ? 3_000 : false,
  });

  const snapshotsQuery = useQuery({
    queryKey: ["snapshots"],
    queryFn: getSnapshots,
    enabled: canUseGuild,
    refetchInterval: (query) =>
      query.state.data?.snapshots.length !== undefined &&
      isAdmin &&
      scansQuery.data?.scans.some((scan) => isActiveStatus(scan.status))
        ? 10_000
        : false,
  });

  const guildScans = useMemo(
    () => (scansQuery.data?.scans ?? []).filter((scan) => scan.guild_id === guildId),
    [scansQuery.data, guildId],
  );
  const guildSnapshots = useMemo(
    () => (snapshotsQuery.data?.snapshots ?? []).filter((snap) => snap.guild_id === guildId),
    [snapshotsQuery.data, guildId],
  );

  const invalidateAll = () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: ["scans"] }),
      queryClient.invalidateQueries({ queryKey: ["snapshots"] }),
      queryClient.invalidateQueries({ queryKey: ["guilds"] }),
    ]);

  const applyScanUpdate = (detail: ScanDetailResponse) => {
    queryClient.setQueryData<ScanListResponse>(["scans"], (old) =>
      old ? { scans: old.scans.map((scan) => (scan.id === detail.scan.id ? detail.scan : scan)) } : old,
    );
  };

  const cancelMutation = useMutation({
    mutationFn: (scanId: string) => cancelScan(scanId),
    onSuccess: (detail) => {
      setActionError(null);
      applyScanUpdate(detail);
      void invalidateAll();
    },
    onError: (err) => {
      setActionError(errorMessage(err));
      void invalidateAll();
    },
  });

  const resumeMutation = useMutation({
    mutationFn: (scanId: string) => resumeScan(scanId),
    onSuccess: (detail) => {
      setActionError(null);
      applyScanUpdate(detail);
      void invalidateAll();
    },
    onError: (err) => {
      setActionError(errorMessage(err));
      void invalidateAll();
    },
  });

  const deleteMutation = useMutation({
    mutationFn: (scanId: string) => deleteScan(scanId),
    onSuccess: (_data, scanId) => {
      setActionError(null);
      queryClient.setQueryData<ScanListResponse>(["scans"], (old) =>
        old ? { scans: old.scans.filter((scan) => scan.id !== scanId) } : old,
      );
      void invalidateAll();
    },
    onError: (err) => {
      setActionError(errorMessage(err));
      void invalidateAll();
    },
  });

  const busyScanId = cancelMutation.isPending
    ? cancelMutation.variables
    : resumeMutation.isPending
      ? resumeMutation.variables
      : deleteMutation.isPending
        ? deleteMutation.variables
        : null;

  if (guildsQuery.isPending) {
    return (
      <AppPage>
        <LoadingPanel label="Loading server" />
      </AppPage>
    );
  }

  if (guildsQuery.isError) {
    return (
      <AppPage>
        <ErrorPanel
          title="COULD NOT LOAD SERVER"
          error={guildsQuery.error}
          onRetry={() => void guildsQuery.refetch()}
        />
      </AppPage>
    );
  }

  if (!guild) {
    return (
      <AppPage>
        <NotFoundView
          code="404"
          title="SERVER NOT AVAILABLE"
          message="This server doesn't exist, the analyzer bot isn't installed there, or your Discord account can't access it. It may have been removed from your server list."
        />
      </AppPage>
    );
  }

  const activeScanId = isAdmin ? guild.active_scan_id : null;
  const activeScan = activeScanId
    ? (guildScans.find((scan) => scan.id === activeScanId) ?? null)
    : null;
  const anyActiveScan = guildScans.some((scan) => isActiveStatus(scan.status));

  const runConfirmed = () => {
    if (!confirm) return;
    const { type, scan } = confirm;
    setConfirm(null);
    setActionError(null);
    if (type === "cancel") cancelMutation.mutate(scan.id);
    else deleteMutation.mutate(scan.id);
  };

  return (
    <AppPage>
      <nav className="dea-breadcrumb" aria-label="Breadcrumb">
        <Link to="/" className="dea-breadcrumb-link">
          ← SERVER LIST
        </Link>
      </nav>

      <section className="dea-guild-hero" aria-labelledby="dea-guild-title">
        <div className="dea-guild-hero-main">
          <GuildIcon guildId={guild.id} name={guild.name} icon={guild.icon} size={64} />
          <div>
            <p className="dea-eyebrow">SERVER HOME // サーバー詳細</p>
            <h1 className="dea-page-title" id="dea-guild-title">
              {guild.name}
            </h1>
            <p className="dea-page-desc">
              {isAdmin
                ? "Administrator access. Start a new scan, follow active work, and review every completed snapshot."
                : "Read-only access. Browse completed snapshots for this server that include your captured activity. Scans and configuration are managed by administrators."}
            </p>
            <p className="dea-guild-id">ID {guild.id}</p>
          </div>
        </div>
        <div className="dea-guild-hero-actions">
          <Badge variant={isAdmin ? "mint" : "blue"}>{isAdmin ? "ADMIN" : "READ-ONLY"}</Badge>
          {isAdmin ? (
            <Link to={`/guilds/${guild.id}/scan/new`} className="eu-btn" data-variant="primary">
              START NEW SCAN
            </Link>
          ) : null}
        </div>
      </section>

      {isAdmin && activeScanId ? (
        <div className="eu-alert dea-active-banner" data-variant="nominal" role="status">
          <div className="eu-alert-rail" aria-hidden="true" />
          <div className="eu-alert-body dea-active-body">
            <div>
              <div className="eu-alert-head">
                <span className="eu-alert-jp" lang="ja">
                  走査中
                </span>
                <span className="eu-alert-title">
                  SCAN IN PROGRESS{activeScan ? ` · ${activeScan.status.toUpperCase()}` : ""}
                </span>
              </div>
              <p className="eu-alert-desc">
                A scan is queued or running for this server. Follow live progress, or cancel it from
                the scan page.
              </p>
            </div>
            <Link to={`/scans/${activeScanId}`} className="eu-btn" data-variant="primary">
              VIEW ACTIVE SCAN
            </Link>
          </div>
        </div>
      ) : null}

      <section className="dea-section" aria-labelledby="dea-snapshots-title">
        <div className="dea-section-head">
          <div>
            <h2 className="dea-section-title" id="dea-snapshots-title">
              COMPLETED SNAPSHOTS
            </h2>
            <p className="dea-section-desc">
              Read-only analytics captured by completed scans, newest first.
            </p>
          </div>
          <span className="dea-section-meta">
            {snapshotsQuery.data ? `${formatNumber(guildSnapshots.length)} AVAILABLE` : ""}
          </span>
        </div>

        {snapshotsQuery.isPending ? (
          <LoadingPanel label="Loading snapshots" />
        ) : snapshotsQuery.isError ? (
          <ErrorPanel
            title="COULD NOT LOAD SNAPSHOTS"
            error={snapshotsQuery.error}
            onRetry={() => void snapshotsQuery.refetch()}
          />
        ) : guildSnapshots.length === 0 ? (
          <EmptyState
            title="NO COMPLETED SNAPSHOTS YET"
            description={
              isAdmin
                ? "Once a scan finishes, its read-only snapshot appears here with a dashboard for emoji, reactions, stickers, members and channels."
                : "Read-only members only see completed snapshots that include their own captured messages or reactions. A server administrator needs to run a scan that includes your activity."
            }
            action={
              isAdmin ? (
                <Link to={`/guilds/${guild.id}/scan/new`} className="eu-btn" data-variant="primary">
                  START NEW SCAN
                </Link>
              ) : undefined
            }
          />
        ) : (
          <div className="dea-snap-grid">
            {guildSnapshots.map((snapshot, index) => (
              <SnapshotCard key={snapshot.id} snapshot={snapshot} latest={index === 0} />
            ))}
          </div>
        )}
      </section>

      {isAdmin ? (
        <section className="dea-section" aria-labelledby="dea-history-title">
          <div className="dea-section-head">
            <div>
              <h2 className="dea-section-title" id="dea-history-title">
                SCAN HISTORY
              </h2>
              <p className="dea-section-desc">
                Every scan for this server, including active, failed, cancelled and interrupted runs.
                {anyActiveScan ? " Status refreshes automatically while a scan is active." : ""}
              </p>
            </div>
            <span className="dea-section-meta">
              {scansQuery.data ? `${formatNumber(guildScans.length)} SCANS` : ""}
            </span>
          </div>

          {actionError ? (
            <div className="eu-alert dea-alert-panel" data-variant="emergency" role="alert">
              <div className="eu-alert-rail" aria-hidden="true" />
              <div className="eu-alert-body">
                <div className="eu-alert-head">
                  <span className="eu-alert-jp" lang="ja">
                    操作失敗
                  </span>
                  <span className="eu-alert-title">SCAN ACTION FAILED</span>
                </div>
                <p className="eu-alert-desc">{actionError}</p>
              </div>
            </div>
          ) : null}

          {scansQuery.isPending ? (
            <LoadingPanel label="Loading scan history" />
          ) : scansQuery.isError ? (
            <ErrorPanel
              title="COULD NOT LOAD SCAN HISTORY"
              error={scansQuery.error}
              onRetry={() => void scansQuery.refetch()}
            />
          ) : guildScans.length === 0 ? (
            <EmptyState
              title="NO SCANS YET"
              description="Start a scan to capture message emoji, reactions, stickers and member activity for this server."
              action={
                <Link to={`/guilds/${guild.id}/scan/new`} className="eu-btn" data-variant="primary">
                  START NEW SCAN
                </Link>
              }
            />
          ) : (
            <div className="eu-table-wrap">
              <table className="eu-table dea-table">
                <thead>
                  <tr>
                    <th scope="col">Status</th>
                    <th scope="col">Created</th>
                    <th scope="col">Scope</th>
                    <th scope="col">Progress</th>
                    <th scope="col">Actions</th>
                  </tr>
                </thead>
                <tbody>
                  {guildScans.map((scan) => {
                    const active = isActiveStatus(scan.status);
                    const canResume = scan.status === "interrupted" || scan.status === "cancelled";
                    const p = scan.progress;
                    const processed = Math.max(
                      0,
                      p.channels_total - Math.max(0, p.channels_remaining),
                    );
                    const busy = busyScanId === scan.id;
                    return (
                      <tr key={scan.id}>
                        <td>
                          <StatusBadge status={scan.status} />
                          {scan.error ? <div className="dea-cell-error">{scan.error}</div> : null}
                        </td>
                        <td>
                          <div>{formatDateTime(scan.created_at)}</div>
                          <div className="dea-cell-sub">
                            by {userDisplayName(scan.created_by)}
                            {scan.started_at ? ` · started ${formatDateTime(scan.started_at)}` : ""}
                          </div>
                        </td>
                        <td>
                          <div>{describeDateWindow(scan.date_from, scan.date_to, scan.cutoff_at)}</div>
                          <div className="dea-cell-sub">
                            {scan.include_threads ? "Threads included" : "Threads excluded"} ·{" "}
                            {scan.channel_ids
                              ? `${formatNumber(scan.channel_ids.length)} channels selected`
                              : "All accessible channels"}
                          </div>
                        </td>
                        <td className="eu-td-mono">
                          <div>
                            {p.channels_total > 0
                              ? `${formatNumber(processed)} / ${formatNumber(p.channels_total)} channels`
                              : "—"}
                          </div>
                          <div className="dea-cell-sub">
                            {formatNumber(p.messages_included)} msgs · {formatNumber(p.emoji_occurrences)}{" "}
                            emoji
                          </div>
                        </td>
                        <td>
                          <div className="dea-row-actions">
                            <Link
                              to={`/scans/${scan.id}`}
                              className="eu-btn dea-btn-sm"
                              data-variant="secondary"
                            >
                              {active ? "WATCH LIVE" : "PROGRESS"}
                            </Link>
                            {scan.status === "completed" ? (
                              <Link
                                to={`/snapshots/${scan.id}`}
                                className="eu-btn dea-btn-sm"
                                data-variant="primary"
                              >
                                SNAPSHOT
                              </Link>
                            ) : null}
                            {canResume ? (
                              <button
                                type="button"
                                className="eu-btn dea-btn-sm"
                                data-variant="nominal"
                                onClick={() => {
                                  setActionError(null);
                                  resumeMutation.mutate(scan.id);
                                }}
                                disabled={busy}
                              >
                                {busy && resumeMutation.isPending ? "RESUMING…" : "RESUME"}
                              </button>
                            ) : null}
                            {active ? (
                              <button
                                type="button"
                                className="eu-btn dea-btn-sm"
                                data-variant="emergency"
                                onClick={() => setConfirm({ type: "cancel", scan })}
                                disabled={busy}
                              >
                                CANCEL
                              </button>
                            ) : null}
                            {!active ? (
                              <button
                                type="button"
                                className="eu-btn dea-btn-sm"
                                onClick={() => setConfirm({ type: "delete", scan })}
                                disabled={busy}
                              >
                                DELETE
                              </button>
                            ) : null}
                          </div>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          )}
        </section>
      ) : null}

      <AlertDialog
        open={confirm !== null}
        onOpenChange={(open) => {
          if (!open) setConfirm(null);
        }}
      >
        <AlertDialogBackdrop className="eu-dialog-backdrop" />
        <AlertDialogContent className="eu-dialog" data-variant="emergency">
          <div className="eu-dialog-hazard" aria-hidden="true" />
          <div className="eu-dialog-inner">
            <AlertDialogTitle className="eu-dialog-title">
              {confirm?.type === "delete" ? "DELETE SCAN RECORD?" : "CANCEL THIS SCAN?"}
            </AlertDialogTitle>
            <AlertDialogDescription className="eu-dialog-desc">
              {confirm?.type === "delete"
                ? confirm
                  ? `This permanently removes the ${confirm.scan.status} scan from ${formatDateTime(
                      confirm.scan.created_at,
                    )}. ${
                      confirm.scan.status === "completed"
                        ? "Its snapshot dashboard will no longer be available."
                        : "Its progress log will be lost."
                    } This can't be undone.`
                  : ""
                : confirm
                  ? `This stops the ${confirm.scan.status} scan started ${formatDateTime(
                      confirm.scan.created_at,
                    )}. Channels already processed stay counted, and you can resume the scan later.`
                  : ""}
            </AlertDialogDescription>
            <div className="eu-dialog-actions">
              <AlertDialogClose className="eu-btn" data-variant="secondary">
                KEEP IT
              </AlertDialogClose>
              <AlertDialogClose
                className="eu-btn"
                data-variant="emergency"
                value="confirm"
                onClick={runConfirmed}
              >
                {confirm?.type === "delete" ? "DELETE SCAN" : "CANCEL SCAN"}
              </AlertDialogClose>
            </div>
          </div>
        </AlertDialogContent>
      </AlertDialog>
    </AppPage>
  );
}
