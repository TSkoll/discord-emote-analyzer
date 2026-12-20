import { lazy, Suspense, useCallback, useMemo, useState, type ReactNode } from "react";
import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { Link, useNavigate, useParams, useSearchParams } from "react-router-dom";
import { Tabs, TabsList, TabsPanel, TabsTab } from "@ui-sdk/react/tabs";
import { useAuth } from "@/auth/AuthContext";
import { Badge } from "@/components/Badges";
import { EvaSelect, type SelectOption } from "@/components/EvaSelect";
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
  getSnapshotSummary,
  getSnapshots,
  type SnapshotSummaryResponse,
} from "@/lib/api";
import {
  DEFAULT_FILTERS,
  dateRangeError,
  describeDateWindow,
  filtersKey,
  formatDateTime,
  toApiFilters,
  type DashboardFilters,
} from "@/lib/format";
import { FiltersBar } from "./FiltersBar";
import { DASHBOARD_TABS, isDashboardTab, type DashboardTab } from "./tabs";

// Tabs load on demand; only the selected panel's chunk is fetched. EmojiTabs
// exports both Message Emojis and Reactions so they share one chunk.
const OverviewTab = lazy(() =>
  import("./OverviewTab").then((module) => ({ default: module.OverviewTab })),
);
const MyStatsTab = lazy(() =>
  import("./MyStatsTab").then((module) => ({ default: module.MyStatsTab })),
);
const MessageEmojisTab = lazy(() =>
  import("./EmojiTabs").then((module) => ({ default: module.MessageEmojisTab })),
);
const ReactionsTab = lazy(() =>
  import("./EmojiTabs").then((module) => ({ default: module.ReactionsTab })),
);
const StickersTab = lazy(() =>
  import("./StickersTab").then((module) => ({ default: module.StickersTab })),
);
const MembersTab = lazy(() =>
  import("./MembersTab").then((module) => ({ default: module.MembersTab })),
);
const ChannelsTab = lazy(() =>
  import("./ChannelsTab").then((module) => ({ default: module.ChannelsTab })),
);
const InventoryTab = lazy(() =>
  import("./InventoryTab").then((module) => ({ default: module.InventoryTab })),
);

function TabSuspense({ label, children }: { label: string; children: ReactNode }) {
  return <Suspense fallback={<LoadingPanel label={`Loading ${label}`} />}>{children}</Suspense>;
}

function TabGate({
  ready,
  dateError,
  children,
}: {
  ready: boolean;
  dateError: string | null;
  children: ReactNode;
}) {
  if (ready) return <>{children}</>;
  return (
    <div className="dea-state" role="status">
      <div className="dea-state-kicker">FILTER CHECK // 条件確認</div>
      <p className="dea-state-title">CHECK THE DATE RANGE</p>
      <p className="dea-state-desc">
        {dateError ?? "The date range is invalid."} Fix or clear the dates in the filter bar to
        load analytics for this tab.
      </p>
    </div>
  );
}

function DashboardContent({ snapshotId }: { snapshotId: string }) {
  const { isAdmin } = useAuth();
  const navigate = useNavigate();
  const [searchParams, setSearchParams] = useSearchParams();
  const [filters, setFilters] = useState<DashboardFilters>(DEFAULT_FILTERS);

  const rawTab = searchParams.get("tab");
  const tab: DashboardTab = isDashboardTab(rawTab) ? rawTab : "overview";

  const setTab = useCallback(
    (next: string | null) => {
      if (!isDashboardTab(next)) return;
      setSearchParams((prev) => {
        const params = new URLSearchParams(prev);
        if (next === "overview") params.delete("tab");
        else params.set("tab", next);
        return params;
      });
    },
    [setSearchParams],
  );

  const dateError = dateRangeError(filters);
  const filtersReady = dateError === null;
  const apiFilters = useMemo(() => toApiFilters(filters), [filters]);

  // Keep the snapshot header + filter metadata loaded even while the date inputs
  // are temporarily invalid: omit the bad dates from the summary request only.
  const summaryFilters = useMemo(
    () =>
      filtersReady ? apiFilters : toApiFilters({ ...filters, fromDate: "", toDate: "" }),
    [filtersReady, apiFilters, filters],
  );
  const summaryKey = useMemo(() => filtersKey(summaryFilters), [summaryFilters]);

  const summaryQuery = useQuery({
    queryKey: ["snapshot", snapshotId, "summary", summaryKey],
    queryFn: () => getSnapshotSummary(snapshotId, summaryFilters),
    placeholderData: keepPreviousData,
  });

  const snapshotsQuery = useQuery({
    queryKey: ["snapshots"],
    queryFn: getSnapshots,
    staleTime: 30_000,
  });

  const summary: SnapshotSummaryResponse | undefined = summaryQuery.data;
  const error = summaryQuery.error;
  const errorStatus = error instanceof ApiError ? error.status : null;

  let body: ReactNode;

  if (summaryQuery.isError && errorStatus === 404) {
    body = (
      <NotFoundView
        code="404"
        title="SNAPSHOT NOT FOUND"
        message="This snapshot doesn't exist, its scan hasn't completed successfully, or your Discord account doesn't have access to that server."
      />
    );
  } else if (summaryQuery.isError && errorStatus === 403) {
    body = <AccessDeniedView message={errorMessage(error)} />;
  } else if (summaryQuery.isError && !summary) {
    body = (
      <ErrorPanel
        title="COULD NOT LOAD SNAPSHOT"
        error={error}
        onRetry={() => void summaryQuery.refetch()}
      />
    );
  } else if (!summary) {
    body = <LoadingPanel label="Loading snapshot dashboard" />;
  } else {
    const { snapshot, available_filters, coverage, totals } = summary;

    // Snapshot selector: other accessible snapshots of this same guild.
    const guildSnapshots = (snapshotsQuery.data?.snapshots ?? []).filter(
      (item) => item.guild_id === snapshot.guild_id,
    );
    const optionItems: { id: string; completed_at: number | null; cutoff_at: number }[] =
      guildSnapshots.map((item) => ({
        id: item.id,
        completed_at: item.completed_at,
        cutoff_at: item.cutoff_at,
      }));
    if (!optionItems.some((item) => item.id === snapshot.id)) {
      optionItems.unshift({
        id: snapshot.id,
        completed_at: snapshot.completed_at,
        cutoff_at: snapshot.cutoff_at,
      });
    }
    const snapshotOptions: SelectOption[] = optionItems.map((item) => ({
      value: item.id,
      label: `${formatDateTime(item.completed_at ?? item.cutoff_at)} · ${item.id.slice(0, 8)}`,
    }));

    const handleSnapshotChange = (nextId: string) => {
      if (nextId === snapshot.id) return;
      navigate(`/snapshots/${nextId}${tab === "overview" ? "" : `?tab=${tab}`}`);
    };

    body = (
      <>
        <nav className="dea-breadcrumb" aria-label="Breadcrumb">
          <Link to={`/guilds/${snapshot.guild_id}`} className="dea-breadcrumb-link">
            ← BACK TO SERVER
          </Link>
          <span className="dea-breadcrumb-sep" aria-hidden="true">
            /
          </span>
          <span className="dea-breadcrumb-current">SNAPSHOT DASHBOARD</span>
        </nav>

        <section className="dea-snap-hero" aria-labelledby="dea-snap-title">
          <div className="dea-snap-hero-main">
            <GuildIcon
              guildId={snapshot.guild_id}
              name={snapshot.guild_name}
              icon={snapshot.guild_icon}
              size={60}
            />
            <div>
              <p className="dea-eyebrow">SNAPSHOT DASHBOARD // 解析結果</p>
              <h1 className="dea-page-title" id="dea-snap-title">
                {snapshot.guild_name}
              </h1>
              <p className="dea-page-desc">
                Completed <strong>{formatDateTime(snapshot.completed_at)}</strong> · Cutoff{" "}
                {formatDateTime(snapshot.cutoff_at)} · Data window:{" "}
                {describeDateWindow(snapshot.date_from, snapshot.date_to, snapshot.cutoff_at)}
              </p>
              <p className="dea-guild-id">
                SNAPSHOT ID {snapshot.id} · THREADS{" "}
                {snapshot.include_threads ? "INCLUDED" : "EXCLUDED"}
              </p>
            </div>
          </div>
          <div className="dea-snap-hero-side">
            <div className="dea-snap-badges">
              <Badge variant="mint">READ-ONLY SNAPSHOT</Badge>
              {isAdmin ? (
                <Badge variant="mint">ADMIN</Badge>
              ) : (
                <Badge variant="blue">READ-ONLY ACCESS</Badge>
              )}
            </div>
            <div className="dea-snap-select">
              <span className="eu-field-label" id="dea-snapshot-select-label">
                SNAPSHOT · {snapshot.guild_name}
              </span>
              <EvaSelect
                value={snapshot.id}
                onChange={handleSnapshotChange}
                options={snapshotOptions}
                ariaLabel="Switch snapshot for this server"
                className="dea-select-wide"
                disabled={snapshotOptions.length <= 1}
              />
            </div>
          </div>
        </section>

        <FiltersBar
          filters={filters}
          onChange={setFilters}
          onReset={() => setFilters(DEFAULT_FILTERS)}
          available={available_filters}
          dateError={dateError}
          isFetching={summaryQuery.isFetching}
        />

        {summaryQuery.isError ? (
          <ErrorPanel
            title="COULD NOT REFRESH SNAPSHOT"
            error={summaryQuery.error}
            onRetry={() => void summaryQuery.refetch()}
          />
        ) : null}

        <Tabs value={tab} onValueChange={setTab} className="eu-tabs dea-tabs">
          <div className="dea-tabs-bar">
            <TabsList className="eu-tablist dea-tablist" aria-label="Snapshot analytics sections">
              {DASHBOARD_TABS.map((item) => (
                <TabsTab key={item.id} value={item.id} className="eu-tab">
                  {item.label}
                </TabsTab>
              ))}
            </TabsList>
          </div>

          <TabsPanel value="overview" className="eu-tabpanel dea-tabpanel">
            <TabGate ready={filtersReady} dateError={dateError}>
              <TabSuspense label="overview">
                <OverviewTab
                  snapshotId={snapshotId}
                  filters={apiFilters}
                  summary={summary}
                  onViewAll={setTab}
                />
              </TabSuspense>
            </TabGate>
          </TabsPanel>
          <TabsPanel value="my-stats" className="eu-tabpanel dea-tabpanel">
            <TabGate ready={filtersReady} dateError={dateError}>
              <TabSuspense label="your stats">
                <MyStatsTab snapshotId={snapshotId} filters={apiFilters} summary={summary} />
              </TabSuspense>
            </TabGate>
          </TabsPanel>
          <TabsPanel value="message-emojis" className="eu-tabpanel dea-tabpanel">
            <TabGate ready={filtersReady} dateError={dateError}>
              <TabSuspense label="message emojis">
                <MessageEmojisTab snapshotId={snapshotId} filters={apiFilters} />
              </TabSuspense>
            </TabGate>
          </TabsPanel>
          <TabsPanel value="reactions" className="eu-tabpanel dea-tabpanel">
            <TabGate ready={filtersReady} dateError={dateError}>
              <TabSuspense label="reactions">
                <ReactionsTab snapshotId={snapshotId} filters={apiFilters} />
              </TabSuspense>
            </TabGate>
          </TabsPanel>
          <TabsPanel value="stickers" className="eu-tabpanel dea-tabpanel">
            <TabGate ready={filtersReady} dateError={dateError}>
              <TabSuspense label="stickers">
                <StickersTab snapshotId={snapshotId} filters={apiFilters} />
              </TabSuspense>
            </TabGate>
          </TabsPanel>
          <TabsPanel value="members" className="eu-tabpanel dea-tabpanel">
            <TabGate ready={filtersReady} dateError={dateError}>
              <TabSuspense label="members">
                <MembersTab snapshotId={snapshotId} filters={apiFilters} />
              </TabSuspense>
            </TabGate>
          </TabsPanel>
          <TabsPanel value="channels" className="eu-tabpanel dea-tabpanel">
            <TabGate ready={filtersReady} dateError={dateError}>
              <TabSuspense label="channels">
                <ChannelsTab snapshotId={snapshotId} filters={apiFilters} />
              </TabSuspense>
            </TabGate>
          </TabsPanel>
          <TabsPanel value="inventory" className="eu-tabpanel dea-tabpanel">
            <TabGate ready={filtersReady} dateError={dateError}>
              <TabSuspense label="inventory">
                <InventoryTab snapshotId={snapshotId} filters={apiFilters} />
              </TabSuspense>
            </TabGate>
          </TabsPanel>
        </Tabs>

        <p className="dea-snapshot-footnote">
          Snapshot totals cover {formatDateTime(snapshot.completed_at)} ·{" "}
          {coverage.messages_included.toLocaleString("en-US")} messages included ·{" "}
          {totals.unique_members.toLocaleString("en-US")} active members in the active filter scope.
        </p>
      </>
    );
  }

  return <>{body}</>;
}

export function DashboardPage() {
  const { snapshotId = "" } = useParams();
  return (
    <AppPage>
      <DashboardContent key={snapshotId} snapshotId={snapshotId} />
    </AppPage>
  );
}
