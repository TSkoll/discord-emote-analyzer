import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, useNavigate, useParams } from "react-router-dom";
import {
  AlertDialog,
  AlertDialogBackdrop,
  AlertDialogClose,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogTitle,
} from "@ui-sdk/react/alert-dialog";
import { useAuth } from "@/auth/AuthContext";
import { Badge, KindTag, StatusBadge } from "@/components/Badges";
import { EvaProgress } from "@/components/evangelion/progress";
import { EvaStatTile } from "@/components/evangelion/sync/stat-tile";
import { AppPage } from "@/components/Page";
import {
  AccessDeniedView,
  EmptyState,
  ErrorPanel,
  LoadingPanel,
  NotFoundView,
  errorMessage,
} from "@/components/States";
import { GuildIcon } from "@/components/UserAvatar";
import {
  ApiError,
  cancelScan,
  deleteScan,
  getScan,
  resumeScan,
  type ScanDetailResponse,
  type ScanSummary,
} from "@/lib/api";
import {
  channelGlyph,
  channelKindLabel,
  describeDateWindow,
  formatDateTime,
  formatNumber,
  userDisplayName,
} from "@/lib/format";

type ConfirmKind = "cancel" | "delete";

function isActive(status: ScanSummary["status"]): boolean {
  return status === "queued" || status === "running";
}

function ScanProgressContent({ scanId }: { scanId: string }) {
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const [confirm, setConfirm] = useState<ConfirmKind | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);

  const scanQuery = useQuery({
    queryKey: ["scan", scanId],
    queryFn: () => getScan(scanId),
    refetchInterval: (query) => {
      const status = query.state.data?.scan.status;
      return status === "queued" || status === "running" ? 1_000 : false;
    },
  });

  const detail = scanQuery.data;
  const scan = detail?.scan;

  const invalidateLists = () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: ["scans"] }),
      queryClient.invalidateQueries({ queryKey: ["snapshots"] }),
      queryClient.invalidateQueries({ queryKey: ["guilds"] }),
    ]);

  // When a scan reaches a terminal state, refresh lists so guild home & pickers update.
  const terminalStatus = scan && !isActive(scan.status) ? scan.status : null;
  useEffect(() => {
    if (terminalStatus) void invalidateLists();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [terminalStatus, queryClient]);

  const applyDetail = (next: ScanDetailResponse) => {
    queryClient.setQueryData<ScanDetailResponse>(["scan", scanId], next);
  };

  const cancelMutation = useMutation({
    mutationFn: () => cancelScan(scanId),
    onSuccess: (next) => {
      setActionError(null);
      applyDetail(next);
      void invalidateLists();
    },
    onError: (err) => {
      setActionError(errorMessage(err));
      void scanQuery.refetch();
      void invalidateLists();
    },
  });

  const resumeMutation = useMutation({
    mutationFn: () => resumeScan(scanId),
    onSuccess: (next) => {
      setActionError(null);
      applyDetail(next);
      void invalidateLists();
    },
    onError: (err) => {
      setActionError(errorMessage(err));
      void scanQuery.refetch();
      void invalidateLists();
    },
  });

  const deleteMutation = useMutation({
    mutationFn: () => deleteScan(scanId),
    onSuccess: () => {
      setActionError(null);
      queryClient.removeQueries({ queryKey: ["scan", scanId] });
      void invalidateLists();
      navigate(`/guilds/${scan?.guild_id ?? ""}`, { replace: true });
    },
    onError: (err) => {
      setActionError(errorMessage(err));
      void scanQuery.refetch();
      void invalidateLists();
    },
  });

  if (scanQuery.isPending) {
    return <LoadingPanel label="Loading scan progress" />;
  }

  if (scanQuery.isError) {
    const status = scanQuery.error instanceof ApiError ? scanQuery.error.status : null;
    if (status === 404) {
      return (
        <NotFoundView
          code="404"
          title="SCAN NOT FOUND"
          message="This scan doesn't exist or may have been deleted. Head back to the server list to find an active or completed scan."
        />
      );
    }
    if (status === 403) {
      return <AccessDeniedView message={errorMessage(scanQuery.error)} />;
    }
    return (
      <ErrorPanel
        title="COULD NOT LOAD SCAN"
        error={scanQuery.error}
        onRetry={() => void scanQuery.refetch()}
      />
    );
  }

  if (!detail || !scan) {
    return (
      <NotFoundView
        code="404"
        title="SCAN NOT FOUND"
        message="This scan doesn't exist or may have been deleted."
      />
    );
  }

  const p = scan.progress;
  const total = Math.max(0, p.channels_total);
  const remaining = Math.max(0, p.channels_remaining);
  const processed = Math.max(0, Math.min(total, total - remaining));
  const active = isActive(scan.status);
  const canCancel = active;
  const canResume = scan.status === "interrupted" || scan.status === "cancelled";
  const canDelete = !active;
  const completed = scan.status === "completed";

  const busy = cancelMutation.isPending || resumeMutation.isPending || deleteMutation.isPending;
  const progressTone = scan.status === "failed" ? "red" : p.channels_failed > 0 ? "amber" : "mint";

  const runConfirmed = () => {
    if (!confirm) return;
    const kind = confirm;
    setConfirm(null);
    setActionError(null);
    if (kind === "cancel") cancelMutation.mutate();
    else deleteMutation.mutate();
  };

  return (
    <>
      <nav className="dea-breadcrumb" aria-label="Breadcrumb">
        <Link to={`/guilds/${scan.guild_id}`} className="dea-breadcrumb-link">
          ← {scan.guild_name}
        </Link>
      </nav>

      <section className="dea-guild-hero" aria-labelledby="dea-scan-title">
        <div className="dea-guild-hero-main">
          <GuildIcon
            guildId={scan.guild_id}
            name={scan.guild_name}
            icon={scan.guild_icon}
            size={56}
          />
          <div>
            <p className="dea-eyebrow">SCAN PROGRESS // 走査状況</p>
            <h1 className="dea-page-title" id="dea-scan-title">
              SCAN PROGRESS
            </h1>
            <p className="dea-page-desc">
              {scan.guild_name} · started by {userDisplayName(scan.created_by)} on{" "}
              {formatDateTime(scan.created_at)}
            </p>
            <p className="dea-guild-id">SCAN ID {scan.id}</p>
          </div>
        </div>
        <div className="dea-guild-hero-actions">
          <StatusBadge status={scan.status} />
          {completed ? (
            <Link to={`/snapshots/${scan.id}`} className="eu-btn" data-variant="primary">
              VIEW SNAPSHOT DASHBOARD
            </Link>
          ) : null}
          {canResume ? (
            <button
              type="button"
              className="eu-btn"
              data-variant="nominal"
              onClick={() => {
                setActionError(null);
                resumeMutation.mutate();
              }}
              disabled={busy}
            >
              {resumeMutation.isPending ? "RESUMING…" : "RESUME SCAN"}
            </button>
          ) : null}
          {canCancel ? (
            <button
              type="button"
              className="eu-btn"
              data-variant="emergency"
              onClick={() => setConfirm("cancel")}
              disabled={busy}
            >
              CANCEL SCAN
            </button>
          ) : null}
          {canDelete ? (
            <button
              type="button"
              className="eu-btn"
              data-variant="secondary"
              onClick={() => setConfirm("delete")}
              disabled={busy}
            >
              DELETE SCAN
            </button>
          ) : null}
          <Link to={`/guilds/${scan.guild_id}`} className="eu-btn" data-variant="secondary">
            BACK TO SERVER
          </Link>
        </div>
      </section>

      {completed ? (
        <div className="eu-alert dea-complete-banner" data-variant="nominal" role="status">
          <div className="eu-alert-rail" aria-hidden="true" />
          <div className="eu-alert-body dea-active-body">
            <div>
              <div className="eu-alert-head">
                <span className="eu-alert-jp" lang="ja">
                  完了
                </span>
                <span className="eu-alert-title">SCAN COMPLETED · SNAPSHOT READY</span>
              </div>
              <p className="eu-alert-desc">
                This scan finished {formatDateTime(scan.finished_at)} and is now a read-only
                snapshot. Open the dashboard for emoji, reactions, stickers, members and channels.
              </p>
            </div>
            <Link to={`/snapshots/${scan.id}`} className="eu-btn" data-variant="primary">
              OPEN SNAPSHOT DASHBOARD
            </Link>
          </div>
        </div>
      ) : null}

      {scan.status === "failed" ? (
        <div className="eu-alert dea-alert-panel" data-variant="emergency" role="alert">
          <div className="eu-alert-rail" aria-hidden="true" />
          <div className="eu-alert-body">
            <div className="eu-alert-head">
              <span className="eu-alert-jp" lang="ja">
                走査失敗
              </span>
              <span className="eu-alert-title">SCAN FAILED</span>
            </div>
            <p className="eu-alert-desc">
              {scan.error || "The scan stopped because of an unexpected error. Start a new scan from the server page to try again."}
            </p>
          </div>
        </div>
      ) : null}

      {scan.status === "interrupted" ? (
        <div className="eu-alert dea-alert-panel" role="status">
          <div className="eu-alert-rail" aria-hidden="true" />
          <div className="eu-alert-body">
            <div className="eu-alert-head">
              <span className="eu-alert-jp" lang="ja">
                中断
              </span>
              <span className="eu-alert-title">SCAN INTERRUPTED</span>
            </div>
            <p className="eu-alert-desc">
              The scan was interrupted before it finished (for example, the server restarted).
              Channels already processed are kept — resume the scan to continue.
            </p>
          </div>
        </div>
      ) : null}

      {scan.status === "cancelled" ? (
        <div className="eu-alert dea-alert-panel" role="status">
          <div className="eu-alert-rail" aria-hidden="true" />
          <div className="eu-alert-body">
            <div className="eu-alert-head">
              <span className="eu-alert-jp" lang="ja">
                中止
              </span>
              <span className="eu-alert-title">SCAN CANCELLED</span>
            </div>
            <p className="eu-alert-desc">
              This scan was cancelled. Channels already processed are kept; resume the scan to
              continue, or delete it to remove the record.
            </p>
          </div>
        </div>
      ) : null}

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

      <section className="dea-panel" aria-labelledby="dea-progress-title">
        <div className="dea-panel-head">
          <h2 className="dea-panel-title" id="dea-progress-title">
            LIVE PROGRESS
          </h2>
          <span className="dea-panel-meta" aria-live="polite">
            {active ? "AUTO-REFRESHING EVERY 1S" : `FINAL · ${scan.status.toUpperCase()}`}
          </span>
        </div>
        <div className="dea-controls-body">
          <EvaProgress
            value={processed}
            min={0}
            max={Math.max(1, total)}
            label="CHANNELS PROCESSED"
            showValue
            tone={progressTone}
            size="lg"
            formatValue={(value) => `${formatNumber(value)} / ${formatNumber(total)} channels`}
            aria-label={`Scan progress: ${processed} of ${total} channels processed`}
          />
          <p className="dea-field-hint">
            {total === 0
              ? "Waiting for the worker to report the channel list…"
              : `${formatNumber(processed)} terminal channels · ${formatNumber(p.channels_done)} done · ${formatNumber(p.channels_skipped)} skipped · ${formatNumber(p.channels_failed)} failed · ${formatNumber(remaining)} remaining`}
          </p>

          <div className="dea-stat-grid">
            <EvaStatTile
              label="CHANNELS DONE / TOTAL"
              labelJp="走査"
              value={formatNumber(processed)}
              unit={`/ ${formatNumber(total)}`}
              caption={`${formatNumber(p.channels_done)} done · ${formatNumber(remaining)} remaining`}
            />
            <EvaStatTile
              label="SKIPPED / FAILED"
              labelJp="除外"
              value={formatNumber(p.channels_skipped)}
              unit={`/ ${formatNumber(p.channels_failed)} failed`}
              caption="Skipped or failed channels"
              tone={p.channels_failed > 0 ? "alert" : "default"}
            />
            <EvaStatTile
              label="MESSAGES INCLUDED / SCANNED"
              labelJp="本文"
              value={formatNumber(p.messages_included)}
              unit={`/ ${formatNumber(p.messages_scanned)}`}
              caption="Included in snapshot / scanned"
            />
            <EvaStatTile
              label="EMOJI OCCURRENCES"
              labelJp="絵文字"
              value={formatNumber(p.emoji_occurrences)}
              caption="Emoji found in scanned messages"
            />
            <EvaStatTile
              label="REACTION ADDS"
              labelJp="反応"
              value={formatNumber(p.reaction_adds)}
              caption="Normal + super reactions attributed"
            />
            <EvaStatTile
              label="STICKERS SENT"
              labelJp="スタンプ"
              value={formatNumber(p.stickers_sent)}
              caption="Sticker sends in scanned messages"
            />
          </div>
        </div>
      </section>

      <section className="dea-panel" aria-labelledby="dea-channels-progress-title">
        <div className="dea-panel-head">
          <h2 className="dea-panel-title" id="dea-channels-progress-title">
            CHANNEL BREAKDOWN
          </h2>
          <span className="dea-panel-meta">{formatNumber(detail.channels.length)} CHANNELS</span>
        </div>
        <div className="dea-controls-body">
          {detail.channels.length === 0 ? (
            <EmptyState
              title="NO CHANNEL DETAILS YET"
              description={
                active
                  ? "The worker reports channels here as it discovers them. This table refreshes automatically."
                  : "This scan did not record any per-channel entries."
              }
            />
          ) : (
            <div className="eu-table-wrap">
              <table className="eu-table dea-table">
                <thead>
                  <tr>
                    <th scope="col">Status</th>
                    <th scope="col">Channel</th>
                    <th scope="col">Messages</th>
                    <th scope="col">Notes</th>
                  </tr>
                </thead>
                <tbody>
                  {detail.channels.map((channel) => {
                    const note =
                      channel.error ??
                      channel.skip_reason ??
                      (channel.status === "running"
                        ? "Scanning…"
                        : channel.status === "pending"
                          ? "Waiting in queue"
                          : null);
                    return (
                      <tr key={channel.channel_id}>
                        <td>
                          <StatusBadge status={channel.status} />
                        </td>
                        <td>
                          <div className="dea-channel-name">
                            <span className="dea-channel-glyph" aria-hidden="true">
                              {channelGlyph(channel.kind)}
                            </span>
                            <span>{channel.name}</span>
                            <KindTag kind={channel.kind} />
                            {channel.is_thread ? <Badge variant="blue">THREAD</Badge> : null}
                          </div>
                          <div className="dea-cell-sub">
                            {channel.is_thread
                              ? `Thread in ${channel.parent_name ?? "channel"}`
                              : (channel.parent_name ?? channelKindLabel(channel.kind))}{" "}
                            · ID {channel.channel_id}
                          </div>
                        </td>
                        <td className="eu-td-mono">
                          <div>
                            {formatNumber(channel.messages_included)} /{" "}
                            {formatNumber(channel.messages_scanned)}
                          </div>
                          <div className="dea-cell-sub">included / scanned</div>
                        </td>
                        <td>
                          {note ? (
                            <span
                              className={
                                channel.error || channel.status === "failed"
                                  ? "dea-cell-error"
                                  : "dea-cell-sub"
                              }
                            >
                              {note}
                            </span>
                          ) : (
                            "—"
                          )}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          )}
        </div>
      </section>

      {detail.warnings.length > 0 ? (
        <section className="dea-panel" aria-labelledby="dea-warnings-title">
          <div className="dea-panel-head">
            <h2 className="dea-panel-title" id="dea-warnings-title">
              WARNINGS
            </h2>
            <span className="dea-panel-meta">{formatNumber(detail.warnings.length)} ITEMS</span>
          </div>
          <div className="dea-controls-body">
            <ul className="dea-warning-list">
              {detail.warnings.map((warning, index) => (
                <li key={`${warning.code}-${warning.channel_id ?? "global"}-${index}`}>
                  <Badge>{warning.code.toUpperCase()}</Badge>{" "}
                  <span>{warning.message}</span>{" "}
                  <span className="dea-cell-sub">
                    {warning.channel_id ? `· channel ${warning.channel_id} · ` : "· "}
                    {formatDateTime(warning.created_at)}
                  </span>
                </li>
              ))}
            </ul>
          </div>
        </section>
      ) : null}

      <section className="dea-panel" aria-labelledby="dea-scan-details-title">
        <div className="dea-panel-head">
          <h2 className="dea-panel-title" id="dea-scan-details-title">
            SCAN DETAILS
          </h2>
        </div>
        <div className="dea-controls-body">
          <dl className="dea-meta-grid">
            <div>
              <dt>CREATED</dt>
              <dd>{formatDateTime(scan.created_at)}</dd>
            </div>
            <div>
              <dt>STARTED</dt>
              <dd>{formatDateTime(scan.started_at)}</dd>
            </div>
            <div>
              <dt>FINISHED</dt>
              <dd>{formatDateTime(scan.finished_at)}</dd>
            </div>
            <div>
              <dt>CUTOFF</dt>
              <dd>{formatDateTime(scan.cutoff_at)}</dd>
            </div>
            <div>
              <dt>DATE WINDOW</dt>
              <dd>{describeDateWindow(scan.date_from, scan.date_to, scan.cutoff_at)}</dd>
            </div>
            <div>
              <dt>THREADS</dt>
              <dd>{scan.include_threads ? "Included" : "Excluded"}</dd>
            </div>
            <div>
              <dt>CHANNEL SCOPE</dt>
              <dd>
                {scan.channel_ids
                  ? `${formatNumber(scan.channel_ids.length)} selected channel IDs`
                  : "All accessible channels"}
              </dd>
            </div>
            <div>
              <dt>REQUESTED BY</dt>
              <dd>
                {userDisplayName(scan.created_by)} (@{scan.created_by.username})
              </dd>
            </div>
          </dl>
        </div>
      </section>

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
              {confirm === "delete" ? "DELETE THIS SCAN?" : "CANCEL THIS SCAN?"}
            </AlertDialogTitle>
            <AlertDialogDescription className="eu-dialog-desc">
              {confirm === "delete"
                ? completed
                  ? "This permanently removes the completed scan and its read-only snapshot. The dashboard and its analytics will no longer be available. This can't be undone."
                  : "This permanently removes the scan record and its channel log. This can't be undone."
                : "This asks the worker to stop the scan. Channels already processed stay counted, and the scan can be resumed later."}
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
                {confirm === "delete" ? "DELETE SCAN" : "CANCEL SCAN"}
              </AlertDialogClose>
            </div>
          </div>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}

export function ScanProgressPage() {
  const { scanId = "" } = useParams();
  const { isAdmin } = useAuth();

  if (!isAdmin) {
    return (
      <AppPage>
        <AccessDeniedView />
      </AppPage>
    );
  }

  return (
    <AppPage>
      <ScanProgressContent scanId={scanId} />
    </AppPage>
  );
}
