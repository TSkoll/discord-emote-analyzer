import { useId, useMemo, useState } from "react";
import { Checkbox, CheckboxGroup, CheckboxIndicator } from "@ui-sdk/react/checkbox";
import {
  Popover,
  PopoverContent,
  PopoverTitle,
  PopoverTrigger,
} from "@ui-sdk/react/popover";
import { SegmentedControl, SegmentedControlItem } from "@ui-sdk/react/segmented-control";
import { EvaSelect, type SelectOption } from "@/components/EvaSelect";
import { SearchInput } from "@/components/SearchInput";
import type { AvailableFilters, FilterChannel } from "@/lib/api";
import {
  channelKindTag,
  countActiveFilters,
  isDefaultFilters,
  type DashboardFilters,
  type EmojiSourceFilter,
} from "@/lib/format";

const SOURCE_OPTIONS: SelectOption[] = [
  { value: "all", label: "ALL SOURCES" },
  { value: "server", label: "SERVER" },
  { value: "external", label: "EXTERNAL" },
  { value: "unicode", label: "UNICODE" },
];

interface ChannelFilterPopoverProps {
  channels: FilterChannel[];
  selected: string[] | null;
  onApply: (channelIds: string[] | null) => void;
}

function ChannelFilterPopover({ channels, selected, onApply }: ChannelFilterPopoverProps) {
  const allIds = useMemo(() => channels.map((channel) => channel.id), [channels]);
  const appliedIds = useMemo(
    () => (selected === null ? allIds : selected.filter((id) => allIds.includes(id))),
    [selected, allIds],
  );
  const appliedAll = selected === null || (allIds.length > 0 && appliedIds.length === allIds.length);

  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState<string[]>([]);
  const [search, setSearch] = useState("");

  const handleOpenChange = (next: boolean) => {
    if (next) {
      setDraft(appliedIds);
      setSearch("");
    }
    setOpen(next);
  };

  const filtered = useMemo(() => {
    const needle = search.trim().toLowerCase();
    if (!needle) return channels;
    return channels.filter((channel) => {
      const haystack = `${channel.name} ${channel.parent_name ?? ""} ${channel.kind}`.toLowerCase();
      return haystack.includes(needle);
    });
  }, [channels, search]);

  const applyDraft = () => {
    if (draft.length === 0) return;
    const draftSet = new Set(draft);
    const ordered = allIds.filter((id) => draftSet.has(id));
    onApply(ordered.length === allIds.length ? null : ordered);
    setOpen(false);
  };

  const chooseAll = () => {
    onApply(null);
    setOpen(false);
  };

  const disabled = allIds.length === 0;
  const triggerValue = disabled
    ? "NONE AVAILABLE"
    : appliedAll
      ? `ALL (${allIds.length})`
      : `${appliedIds.length} OF ${allIds.length}`;

  return (
    <Popover open={open} onOpenChange={handleOpenChange}>
      <PopoverTrigger
        className="eu-btn dea-filter-trigger"
        data-variant={appliedAll && !disabled ? "secondary" : "primary"}
        disabled={disabled}
        aria-label={`Filter channels: ${triggerValue.toLowerCase()}`}
      >
        <span className="dea-filter-trigger-value">{triggerValue}</span>
        <span className="dea-select-caret" aria-hidden="true">
          ▾
        </span>
      </PopoverTrigger>
      <PopoverContent className="eu-popover dea-channel-pop" sideOffset={8} align="start">
        <PopoverTitle className="eu-pop-title">FILTER CHANNELS</PopoverTitle>
        <p className="dea-pop-desc">
          Pick the channels included in every chart and table. Threads appear as their own entries.
        </p>

        <div className="dea-pop-actions">
          <button type="button" className="dea-link-btn" onClick={chooseAll}>
            ALL CHANNELS
          </button>
          <span className="dea-pop-actions-sep" aria-hidden="true">
            /
          </span>
          <button
            type="button"
            className="dea-link-btn"
            onClick={() => setDraft([])}
            disabled={draft.length === 0}
          >
            CLEAR SELECTION
          </button>
        </div>

        <SearchInput
          value={search}
          onChange={setSearch}
          placeholder="Search channels or categories…"
          ariaLabel="Search channels to filter"
        />

        <div className="dea-pop-list">
          {filtered.length === 0 ? (
            <p className="dea-field-hint">No channels match “{search.trim()}”.</p>
          ) : (
            <CheckboxGroup
              value={draft}
              onValueChange={setDraft}
              className="eu-check-group dea-pop-check-group"
              aria-label="Channels included in filters"
            >
              {filtered.map((channel) => (
                <label key={channel.id} className="eu-check-row dea-pop-check-row">
                  <Checkbox value={channel.id} className="eu-check-box">
                    <CheckboxIndicator className="eu-check-ind" aria-hidden="true">
                      ■
                    </CheckboxIndicator>
                  </Checkbox>
                  <span className="dea-pop-check-label">
                    <span className="dea-pop-check-name">{channel.name}</span>
                    <span className="dea-pop-check-sub">
                      {channel.is_thread
                        ? `Thread in ${channel.parent_name ?? "channel"}`
                        : (channel.parent_name ?? "Uncategorized")}{" "}
                      · {channelKindTag(channel.kind)}
                    </span>
                  </span>
                </label>
              ))}
            </CheckboxGroup>
          )}
        </div>

        {draft.length === 0 ? (
          <p className="dea-inline-error" role="alert">
            Select at least one channel, or choose ALL CHANNELS.
          </p>
        ) : null}

        <div className="dea-pop-foot">
          <span className="dea-field-hint" aria-live="polite">
            {draft.length} of {allIds.length} selected
          </span>
          <div className="dea-btn-row">
            <button
              type="button"
              className="eu-btn dea-btn-sm"
              data-variant="secondary"
              onClick={() => setOpen(false)}
            >
              CANCEL
            </button>
            <button
              type="button"
              className="eu-btn dea-btn-sm"
              data-variant="primary"
              onClick={applyDraft}
              disabled={draft.length === 0}
            >
              APPLY
            </button>
          </div>
        </div>
      </PopoverContent>
    </Popover>
  );
}

export interface FiltersBarProps {
  filters: DashboardFilters;
  onChange: (next: DashboardFilters) => void;
  onReset: () => void;
  available: AvailableFilters;
  dateError: string | null;
  isFetching: boolean;
}

/**
 * Global dashboard filter bar: date range, searchable channel multi-select,
 * author scope and reaction kind. All tabs consume the derived API filters.
 */
export function FiltersBar({
  filters,
  onChange,
  onReset,
  available,
  dateError,
  isFetching,
}: FiltersBarProps) {
  const fromId = useId();
  const toId = useId();
  const activeCount = countActiveFilters(filters);

  const totalChannels = available.channels.length;
  const allChannelsSelected =
    filters.channelIds === null ||
    (totalChannels > 0 && filters.channelIds.length === totalChannels);

  const chips: { key: string; label: string; remove: () => void; aria: string }[] = [];
  if (filters.fromDate.trim() || filters.toDate.trim()) {
    chips.push({
      key: "dates",
      label: `DATES: ${filters.fromDate || "START"} → ${filters.toDate || "END"}`,
      remove: () => onChange({ ...filters, fromDate: "", toDate: "" }),
      aria: "Remove date filter",
    });
  }
  if (!allChannelsSelected) {
    chips.push({
      key: "channels",
      label: `CHANNELS: ${filters.channelIds?.length ?? 0} OF ${totalChannels}`,
      remove: () => onChange({ ...filters, channelIds: null }),
      aria: "Remove channel filter",
    });
  }
  if (filters.emojiSource !== "all") {
    chips.push({
      key: "source",
      label: `SOURCE: ${filters.emojiSource.toUpperCase()}`,
      remove: () => onChange({ ...filters, emojiSource: "all" }),
      aria: "Remove emoji source filter",
    });
  }
  if (filters.authorScope === "all") {
    chips.push({
      key: "authors",
      label: "AUTHORS: + BOTS & WEBHOOKS",
      remove: () => onChange({ ...filters, authorScope: "members" }),
      aria: "Remove author scope filter",
    });
  }
  if (filters.reactionKind !== "all") {
    chips.push({
      key: "reactions",
      label: `REACTIONS: ${filters.reactionKind.toUpperCase()}`,
      remove: () => onChange({ ...filters, reactionKind: "all" }),
      aria: "Remove reaction kind filter",
    });
  }

  return (
    <section className="dea-filter-bar" aria-label="Analytics filters">
      <div className="dea-filter-bar-head">
        <div>
          <h2 className="dea-filter-title">FILTERS</h2>
          <p className="dea-filter-sub">Every chart, table and count below respects these filters.</p>
        </div>
        <div className="dea-filter-meta">
          {isFetching ? (
            <span className="dea-updating" role="status">
              UPDATING…
            </span>
          ) : null}
          <span className="dea-filter-count" aria-live="polite">
            {activeCount > 0 ? `${activeCount} ACTIVE` : "DEFAULT SCOPE"}
          </span>
          <button
            type="button"
            className="eu-btn dea-btn-sm"
            data-variant="secondary"
            onClick={onReset}
            disabled={isDefaultFilters(filters) && !dateError}
          >
            RESET FILTERS
          </button>
        </div>
      </div>

      <div className="dea-filter-grid">
        <div className="eu-field dea-filter-field">
          <label className="eu-field-label" htmlFor={fromId}>
            FROM
          </label>
          <input
            id={fromId}
            type="date"
            className="eu-input"
            value={filters.fromDate}
            onChange={(event) => onChange({ ...filters, fromDate: event.target.value })}
            aria-invalid={dateError ? true : undefined}
          />
        </div>
        <div className="eu-field dea-filter-field">
          <label className="eu-field-label" htmlFor={toId}>
            TO
          </label>
          <input
            id={toId}
            type="date"
            className="eu-input"
            value={filters.toDate}
            onChange={(event) => onChange({ ...filters, toDate: event.target.value })}
            aria-invalid={dateError ? true : undefined}
          />
        </div>
        <div className="dea-filter-field">
          <span className="eu-field-label" aria-hidden="true">
            CHANNELS
          </span>
          <ChannelFilterPopover
            channels={available.channels}
            selected={filters.channelIds}
            onApply={(channelIds) => onChange({ ...filters, channelIds })}
          />
        </div>
        <div className="dea-filter-field">
          <span className="eu-field-label" aria-hidden="true">
            SOURCE
          </span>
          <EvaSelect
            value={filters.emojiSource}
            onChange={(value) => {
              if (
                value === "all" ||
                value === "server" ||
                value === "external" ||
                value === "unicode"
              ) {
                onChange({ ...filters, emojiSource: value as EmojiSourceFilter });
              }
            }}
            options={SOURCE_OPTIONS}
            ariaLabel="Filter by emoji and sticker source"
            className="dea-filter-select"
          />
        </div>
        <div className="dea-filter-field">
          <span className="eu-field-label" id="dea-author-scope-label">
            AUTHOR SCOPE
          </span>
          <SegmentedControl
            value={filters.authorScope}
            onValueChange={(value) => {
              if (value === "members" || value === "all") {
                onChange({ ...filters, authorScope: value });
              }
            }}
            className="eu-seg dea-filter-seg"
            aria-labelledby="dea-author-scope-label"
          >
            <SegmentedControlItem value="members" className="eu-seg-item">
              MEMBERS
            </SegmentedControlItem>
            <SegmentedControlItem value="all" className="eu-seg-item">
              + BOTS &amp; WEBHOOKS
            </SegmentedControlItem>
          </SegmentedControl>
        </div>
        <div className="dea-filter-field">
          <span className="eu-field-label" id="dea-reaction-kind-label">
            REACTION KIND
          </span>
          <SegmentedControl
            value={filters.reactionKind}
            onValueChange={(value) => {
              if (value === "all" || value === "normal" || value === "super") {
                onChange({ ...filters, reactionKind: value });
              }
            }}
            className="eu-seg dea-filter-seg"
            aria-labelledby="dea-reaction-kind-label"
          >
            <SegmentedControlItem value="all" className="eu-seg-item">
              ALL
            </SegmentedControlItem>
            <SegmentedControlItem value="normal" className="eu-seg-item">
              NORMAL
            </SegmentedControlItem>
            <SegmentedControlItem value="super" className="eu-seg-item">
              SUPER
            </SegmentedControlItem>
          </SegmentedControl>
        </div>
      </div>

      {dateError ? (
        <p className="dea-inline-error" role="alert">
          {dateError}
        </p>
      ) : null}

      <p className="dea-filter-help">
        SOURCE filters message and reaction emoji by origin (Server, External or Unicode) and
        stickers by Server vs. External; the Inventory tab always lists server-owned assets. MEMBERS
        excludes bots and webhooks. REACTION KIND applies to reaction totals, leaderboards, members,
        channels and inventory reaction counts. Dates use your local timezone, inclusive from
        00:00:00.000 to 23:59:59.999.
      </p>

      <div className="dea-filter-chips" aria-label="Active filters">
        {chips.length === 0 ? (
          <span className="dea-chip dea-chip-static">
            DEFAULT SCOPE · all sources · humans only · all reactions · all channels · all dates
          </span>
        ) : (
          chips.map((chip) => (
            <button
              key={chip.key}
              type="button"
              className="dea-chip"
              onClick={chip.remove}
              aria-label={chip.aria}
            >
              <span>{chip.label}</span>
              <span className="dea-chip-x" aria-hidden="true">
                ×
              </span>
            </button>
          ))
        )}
      </div>
    </section>
  );
}
