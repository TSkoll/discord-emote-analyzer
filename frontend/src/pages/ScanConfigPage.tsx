import { useId, useMemo, useState, type FormEvent } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, useNavigate, useParams } from "react-router-dom";
import { Checkbox, CheckboxGroup, CheckboxIndicator } from "@ui-sdk/react/checkbox";
import { Switch, SwitchThumb } from "@ui-sdk/react/switch";
import { useAuth } from "@/auth/AuthContext";
import { Badge, KindTag } from "@/components/Badges";
import { EvaStatTile } from "@/components/evangelion/sync/stat-tile";
import { AppPage } from "@/components/Page";
import {
  AccessDeniedView,
  ErrorPanel,
  LoadingPanel,
  NotFoundView,
  errorMessage,
} from "@/components/States";
import { GuildIcon } from "@/components/UserAvatar";
import {
  ApiError,
  createScan,
  getGuilds,
  getScanSetup,
  type CreateScanRequest,
  type ScanSetupResponse,
  type SetupChannel,
} from "@/lib/api";
import {
  dateRangeError,
  formatDateTime,
  formatNumber,
  parseLocalDateEnd,
  parseLocalDateStart,
} from "@/lib/format";

interface ChannelGroup {
  name: string;
  channels: SetupChannel[];
}

function groupChannels(channels: SetupChannel[]): ChannelGroup[] {
  const groups = new Map<string, SetupChannel[]>();
  for (const channel of channels) {
    const key = channel.parent_name?.trim() || "Uncategorized";
    const list = groups.get(key);
    if (list) list.push(channel);
    else groups.set(key, [channel]);
  }
  return Array.from(groups.entries()).map(([name, list]) => ({ name, channels: list }));
}

function ScanConfigForm({ guildId, setup }: { guildId: string; setup: ScanSetupResponse }) {
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const fromId = useId();
  const toId = useId();
  const dateErrorId = useId();
  const channelErrorId = useId();

  const allIds = useMemo(() => setup.channels.map((channel) => channel.id), [setup.channels]);
  const groups = useMemo(() => groupChannels(setup.channels), [setup.channels]);
  const threadContainers = useMemo(
    () => setup.channels.filter((channel) => channel.is_thread_container),
    [setup.channels],
  );

  const [selected, setSelected] = useState<string[]>(() => setup.channels.map((c) => c.id));
  const [fromDate, setFromDate] = useState("");
  const [toDate, setToDate] = useState("");
  const [includeThreads, setIncludeThreads] = useState(true);

  const selectedSet = useMemo(() => new Set(selected), [selected]);
  const dateError = dateRangeError({ fromDate, toDate });
  const noChannels = selected.length === 0;

  const selectAll = () => setSelected(allIds);
  const clearAll = () => setSelected([]);
  const toggleGroup = (ids: string[], select: boolean) => {
    const next = new Set(selected);
    for (const id of ids) {
      if (select) next.add(id);
      else next.delete(id);
    }
    // Keep the canonical channel order.
    setSelected(allIds.filter((id) => next.has(id)));
  };

  const guildsQuery = useQuery({ queryKey: ["guilds"], queryFn: getGuilds });
  const activeScanId =
    guildsQuery.data?.guilds.find((guild) => guild.id === guildId)?.active_scan_id ?? null;

  const mutation = useMutation({
    mutationFn: (body: CreateScanRequest) => createScan(guildId, body),
    onSuccess: (detail) => {
      void queryClient.invalidateQueries({ queryKey: ["scans"] });
      void queryClient.invalidateQueries({ queryKey: ["guilds"] });
      navigate(`/scans/${detail.scan.id}`);
    },
    onError: (err) => {
      if (err instanceof ApiError && err.status === 409) {
        void queryClient.invalidateQueries({ queryKey: ["guilds"] });
        void queryClient.invalidateQueries({ queryKey: ["scans"] });
      }
    },
  });

  const handleSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (noChannels || dateError || mutation.isPending) return;

    const fromMs = fromDate ? parseLocalDateStart(fromDate) : null;
    const toMs = toDate ? parseLocalDateEnd(toDate) : null;
    const orderedSelected = allIds.filter((id) => selectedSet.has(id));
    const allSelected = orderedSelected.length === allIds.length;

    const body: CreateScanRequest = {
      date_from: fromMs,
      date_to: toMs,
      include_threads: includeThreads,
      channel_ids: allSelected ? null : orderedSelected,
    };
    mutation.mutate(body);
  };

  const fromMs = fromDate ? parseLocalDateStart(fromDate) : null;
  const toMs = toDate ? parseLocalDateEnd(toDate) : null;
  const error = mutation.error;
  const isConflict = error instanceof ApiError && error.status === 409;
  const isValidation = error instanceof ApiError && (error.status === 422 || error.status === 400);

  let windowSummary = "All available history up to the scan cutoff";
  if (fromMs !== null && toMs !== null) {
    windowSummary = `${formatDateTime(fromMs)} → ${formatDateTime(toMs)}`;
  } else if (fromMs !== null) {
    windowSummary = `From ${formatDateTime(fromMs)} to the scan cutoff`;
  } else if (toMs !== null) {
    windowSummary = `Up to ${formatDateTime(toMs)}`;
  }

  return (
    <form className="dea-scan-form" onSubmit={handleSubmit} noValidate>
      <div className="eu-alert dea-info-alert" role="note">
        <div className="eu-alert-rail" aria-hidden="true" />
        <div className="eu-alert-body">
          <div className="eu-alert-head">
            <span className="eu-alert-jp" lang="ja">
              事前条件
            </span>
            <span className="eu-alert-title">BEFORE YOU SCAN</span>
          </div>
          <p className="eu-alert-desc">
            The bot reads channel history on your behalf. Full reactor attribution (normal vs super
            reactions, exact reaction adds) costs an extra Discord API request for every message that
            has reactions, so large servers and long date ranges take noticeably longer. Make sure
            the bot has the <strong>Message Content</strong> intent enabled and{" "}
            <strong>View Channel</strong> + <strong>Read Message History</strong> permissions on the
            channels you select.
          </p>
        </div>
      </div>

      {setup.warnings.length > 0 ? (
        <div className="eu-alert dea-alert-panel" role="alert">
          <div className="eu-alert-rail" aria-hidden="true" />
          <div className="eu-alert-body">
            <div className="eu-alert-head">
              <span className="eu-alert-jp" lang="ja">
                注意
              </span>
              <span className="eu-alert-title">SETUP WARNINGS</span>
            </div>
            <ul className="dea-warning-list">
              {setup.warnings.map((warning, index) => (
                <li key={index}>{warning}</li>
              ))}
            </ul>
          </div>
        </div>
      ) : null}

      <div className="dea-setup-stats">
        <EvaStatTile
          label="ACCESSIBLE CHANNELS"
          labelJp="対象"
          value={formatNumber(setup.channels.length)}
          unit="channels"
          caption="Message-bearing channels the bot can see"
        />
        <EvaStatTile
          label="SERVER EMOJI"
          labelJp="絵文字"
          value={setup.emoji_count != null ? formatNumber(setup.emoji_count) : "—"}
          unit={setup.emoji_count != null ? "emoji" : undefined}
          caption={setup.emoji_count != null ? "Inventory snapshot" : "Inventory unavailable right now"}
        />
        <EvaStatTile
          label="SERVER STICKERS"
          labelJp="スタンプ"
          value={setup.sticker_count != null ? formatNumber(setup.sticker_count) : "—"}
          unit={setup.sticker_count != null ? "stickers" : undefined}
          caption={
            setup.sticker_count != null ? "Inventory snapshot" : "Inventory unavailable right now"
          }
        />
        <EvaStatTile
          label="THREAD CONTAINERS"
          labelJp="スレッド"
          value={formatNumber(threadContainers.length)}
          unit="containers"
          caption="Forum / media channels that hold threads only"
        />
      </div>

      <section className="dea-panel" aria-labelledby="dea-channels-title">
        <div className="dea-panel-head">
          <div>
            <h2 className="dea-panel-title" id="dea-channels-title">
              01 · CHANNELS TO SCAN
            </h2>
          </div>
          <span className="dea-panel-meta" aria-live="polite">
            {formatNumber(selected.length)} / {formatNumber(allIds.length)} SELECTED
          </span>
        </div>
        <div className="dea-controls-body">
          <div className="dea-channel-toolbar">
            <p className="dea-field-hint">
              All accessible channels are selected by default. Leaving everything selected tells the
              server to scan all accessible channels; selecting a subset sends only those channel
              IDs.
            </p>
            <div className="dea-btn-row">
              <button
                type="button"
                className="eu-btn dea-btn-sm"
                data-variant="secondary"
                onClick={selectAll}
                disabled={selected.length === allIds.length}
              >
                SELECT ALL
              </button>
              <button
                type="button"
                className="eu-btn dea-btn-sm"
                data-variant="secondary"
                onClick={clearAll}
                disabled={selected.length === 0}
              >
                CLEAR
              </button>
            </div>
          </div>

          {allIds.length === 0 ? (
            <p className="dea-inline-error" role="alert">
              No message-bearing channels were returned for this server. Check the bot's channel
              permissions, then reload this page.
            </p>
          ) : (
            <CheckboxGroup
              value={selected}
              onValueChange={(values) => setSelected(values)}
              className="eu-check-group dea-channel-groups"
              aria-label="Channels to scan"
              aria-describedby={noChannels ? channelErrorId : undefined}
            >
              {groups.map((group) => {
                const groupIds = group.channels.map((channel) => channel.id);
                const allGroupSelected = groupIds.every((id) => selectedSet.has(id));
                return (
                  <fieldset className="dea-channel-group" key={group.name}>
                    <legend className="dea-channel-group-name">{group.name}</legend>
                    <div className="dea-channel-group-bar">
                      <span className="dea-channel-group-count">
                        {formatNumber(group.channels.length)}{" "}
                        {group.channels.length === 1 ? "channel" : "channels"}
                      </span>
                      <button
                        type="button"
                        className="dea-link-btn"
                        onClick={() => toggleGroup(groupIds, !allGroupSelected)}
                      >
                        {allGroupSelected ? "CLEAR GROUP" : "SELECT GROUP"}
                      </button>
                    </div>
                    <div className="dea-channel-list">
                      {group.channels.map((channel) => (
                        <label className="eu-check-row dea-channel-row" key={channel.id}>
                          <Checkbox value={channel.id} className="eu-check-box">
                            <CheckboxIndicator className="eu-check-ind" aria-hidden="true">
                              ■
                            </CheckboxIndicator>
                          </Checkbox>
                          <span className="dea-channel-label">
                            <span className="dea-channel-name">{channel.name}</span>
                            <span className="dea-channel-tags">
                              <KindTag kind={channel.kind} />
                              {channel.is_thread_container ? (
                                <Badge variant="blue" title="Only threads created inside this channel are scanned">
                                  THREAD-ONLY CONTAINER
                                </Badge>
                              ) : null}
                            </span>
                          </span>
                          <span className="dea-channel-id">{channel.id}</span>
                        </label>
                      ))}
                    </div>
                  </fieldset>
                );
              })}
            </CheckboxGroup>
          )}

          {threadContainers.length > 0 ? (
            <p className="dea-field-hint">
              Forum and media channels are thread-only containers: the container itself has no
              messages, so its threads are discovered during the scan when{" "}
              <strong>Include threads</strong> is on.
            </p>
          ) : null}

          {noChannels ? (
            <p className="dea-inline-error" id={channelErrorId} role="alert">
              Select at least one channel to scan. Use SELECT ALL to scan every accessible channel.
            </p>
          ) : null}
        </div>
      </section>

      <div className="dea-config-grid">
        <section className="dea-panel" aria-labelledby="dea-date-title">
          <div className="dea-panel-head">
            <h2 className="dea-panel-title" id="dea-date-title">
              02 · DATE WINDOW (OPTIONAL)
            </h2>
            <span className="dea-panel-meta">LOCAL TIME → EPOCH MS</span>
          </div>
          <div className="dea-controls-body">
            <div className="dea-date-grid">
              <div className="eu-field">
                <label className="eu-field-label" htmlFor={fromId}>
                  FROM
                </label>
                <input
                  id={fromId}
                  type="date"
                  className="eu-input"
                  value={fromDate}
                  onChange={(event) => setFromDate(event.target.value)}
                  aria-invalid={dateError ? true : undefined}
                  aria-describedby={dateError ? dateErrorId : undefined}
                />
                <span className="dea-field-hint">Starts at 00:00:00.000 local time</span>
              </div>
              <div className="eu-field">
                <label className="eu-field-label" htmlFor={toId}>
                  TO
                </label>
                <input
                  id={toId}
                  type="date"
                  className="eu-input"
                  value={toDate}
                  onChange={(event) => setToDate(event.target.value)}
                  aria-invalid={dateError ? true : undefined}
                  aria-describedby={dateError ? dateErrorId : undefined}
                />
                <span className="dea-field-hint">Ends at 23:59:59.999 local time</span>
              </div>
            </div>
            <p className="dea-field-hint">
              Leave both empty to scan all available history up to the cutoff. Dates are converted
              from your local timezone to epoch milliseconds, inclusive at both ends.
            </p>
            {dateError ? (
              <p className="dea-inline-error" id={dateErrorId} role="alert">
                {dateError}
              </p>
            ) : null}
          </div>
        </section>

        <section className="dea-panel" aria-labelledby="dea-options-title">
          <div className="dea-panel-head">
            <h2 className="dea-panel-title" id="dea-options-title">
              03 · THREADS &amp; SCOPE
            </h2>
          </div>
          <div className="dea-controls-body">
            <label className="eu-switch-row dea-switch-row">
              <span className="dea-switch-text">
                <span className="dea-switch-title" id="dea-threads-label">
                  INCLUDE THREADS
                </span>
                <span className="dea-switch-desc">
                  Discover and scan threads under accessible channels, including forum and media
                  containers. Turn off to skip threads entirely.
                </span>
              </span>
              <Switch
                className="eu-switch"
                checked={includeThreads}
                onCheckedChange={(checked) => setIncludeThreads(checked)}
              >
                <SwitchThumb className="eu-switch-thumb" />
              </Switch>
            </label>

            <dl className="dea-summary-list">
              <div>
                <dt>Channels</dt>
                <dd>
                  {allIds.length === 0
                    ? "None available"
                    : selected.length === allIds.length
                      ? `All ${formatNumber(allIds.length)} accessible channels`
                      : `${formatNumber(selected.length)} of ${formatNumber(allIds.length)} selected`}
                </dd>
              </div>
              <div>
                <dt>Date window</dt>
                <dd>{windowSummary}</dd>
              </div>
              <div>
                <dt>Threads</dt>
                <dd>{includeThreads ? "Included" : "Excluded"}</dd>
              </div>
            </dl>
          </div>
        </section>
      </div>

      {error ? (
        <div className="eu-alert dea-alert-panel" data-variant="emergency" role="alert">
          <div className="eu-alert-rail" aria-hidden="true" />
          <div className="eu-alert-body">
            <div className="eu-alert-head">
              <span className="eu-alert-jp" lang="ja">
                起動失敗
              </span>
              <span className="eu-alert-title">
                {isConflict
                  ? "ANOTHER SCAN IS ALREADY RUNNING"
                  : isValidation
                    ? "CHECK YOUR SCAN SETTINGS"
                    : "SCAN COULD NOT BE STARTED"}
              </span>
            </div>
            <p className="eu-alert-desc">{errorMessage(error)}</p>
            {isConflict ? (
              <div className="dea-state-actions">
                {activeScanId ? (
                  <Link to={`/scans/${activeScanId}`} className="eu-btn dea-btn-sm" data-variant="primary">
                    VIEW ACTIVE SCAN
                  </Link>
                ) : null}
                <button
                  type="button"
                  className="eu-btn dea-btn-sm"
                  data-variant="secondary"
                  onClick={() => {
                    void guildsQuery.refetch();
                  }}
                >
                  REFRESH STATUS
                </button>
                <Link to={`/guilds/${guildId}`} className="eu-btn dea-btn-sm" data-variant="secondary">
                  SCAN HISTORY
                </Link>
              </div>
            ) : null}
          </div>
        </div>
      ) : null}

      <div className="dea-form-actions">
        <button
          type="submit"
          className="eu-btn"
          data-variant="primary"
          disabled={mutation.isPending || noChannels || Boolean(dateError) || allIds.length === 0}
        >
          {mutation.isPending ? "STARTING SCAN…" : "START SCAN"}
        </button>
        <Link to={`/guilds/${guildId}`} className="eu-btn" data-variant="secondary">
          CANCEL
        </Link>
        <span className="dea-field-hint">
          You'll be taken to the live progress page as soon as the scan is queued.
        </span>
      </div>
    </form>
  );
}

export function ScanConfigPage() {
  const { guildId = "" } = useParams();
  const { isAdmin } = useAuth();

  const setupQuery = useQuery({
    queryKey: ["scan-setup", guildId],
    queryFn: () => getScanSetup(guildId),
    enabled: isAdmin && Boolean(guildId),
    staleTime: 30_000,
  });

  if (!isAdmin) {
    return (
      <AppPage>
        <AccessDeniedView />
      </AppPage>
    );
  }

  const errorStatus = setupQuery.error instanceof ApiError ? setupQuery.error.status : null;
  const setup = setupQuery.data;

  return (
    <AppPage>
      <nav className="dea-breadcrumb" aria-label="Breadcrumb">
        <Link to={`/guilds/${guildId}`} className="dea-breadcrumb-link">
          ← BACK TO SERVER
        </Link>
      </nav>

      {setupQuery.isPending ? (
        <>
          <LoadingPanel label="Loading scan setup" />
        </>
      ) : setupQuery.isError ? (
        errorStatus === 403 ? (
          <AccessDeniedView message={errorMessage(setupQuery.error)} />
        ) : errorStatus === 404 ? (
          <NotFoundView
            code="404"
            title="SERVER NOT FOUND"
            message={errorMessage(setupQuery.error)}
          />
        ) : (
          <ErrorPanel
            title="COULD NOT LOAD SCAN SETUP"
            error={setupQuery.error}
            onRetry={() => void setupQuery.refetch()}
          />
        )
      ) : setup ? (
        <>
          <section className="dea-guild-hero dea-config-hero" aria-labelledby="dea-config-title">
            <div className="dea-guild-hero-main">
              <GuildIcon
                guildId={setup.guild.id}
                name={setup.guild.name}
                icon={setup.guild.icon}
                size={56}
              />
              <div>
                <p className="dea-eyebrow">NEW SCAN // 新規走査</p>
                <h1 className="dea-page-title" id="dea-config-title">
                  CONFIGURE SCAN
                </h1>
                <p className="dea-page-desc">
                  {setup.guild.name} · choose channels, an optional date window and thread handling.
                </p>
              </div>
            </div>
          </section>
          <ScanConfigForm key={guildId} guildId={guildId} setup={setup} />
        </>
      ) : null}
    </AppPage>
  );
}
