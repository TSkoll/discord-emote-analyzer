import { useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Switch, SwitchThumb } from "@ui-sdk/react/switch";
import { Badge } from "@/components/Badges";
import { EmojiCell } from "@/components/EmojiCell";
import { SortableHeader } from "@/components/SortableHeader";
import { EmptyState, ErrorPanel, LoadingPanel } from "@/components/States";
import { StickerCell } from "@/components/StickerCell";
import {
  getInventory,
  type AnalyticsFilterParams,
  type InventoryEmojiRow,
  type InventoryStickerRow,
} from "@/lib/api";
import { filtersKey, formatNumber } from "@/lib/format";
import {
  compareSortValues,
  nextSort,
  type ColumnSort,
} from "@/lib/sort";

function inventoryEmojiKind(row: InventoryEmojiRow): "custom" | "unicode" {
  return row.custom_emoji_id || row.emoji_key.startsWith("custom:") ? "custom" : "unicode";
}

function inventoryEmojiLabel(row: InventoryEmojiRow): string {
  return row.name?.trim() || row.display;
}

function sortInventoryEmojis(
  rows: InventoryEmojiRow[],
  sort: ColumnSort,
): InventoryEmojiRow[] {
  return [...rows].sort((a, b) => {
    let primary: number;
    switch (sort.key) {
      case "name":
        primary = compareSortValues(inventoryEmojiLabel(a), inventoryEmojiLabel(b), sort.dir);
        break;
      case "status":
        primary = compareSortValues(Number(a.used), Number(b.used), sort.dir);
        break;
      case "message_uses":
        primary = compareSortValues(a.message_occurrences, b.message_occurrences, sort.dir);
        break;
      case "reactions":
        primary = compareSortValues(a.reaction_adds, b.reaction_adds, sort.dir);
        break;
      default:
        primary = compareSortValues(a.total_uses, b.total_uses, sort.dir);
        break;
    }
    if (primary !== 0) return primary;
    return (
      compareSortValues(inventoryEmojiLabel(a), inventoryEmojiLabel(b), "asc") ||
      compareSortValues(a.emoji_key, b.emoji_key, "asc")
    );
  });
}

function sortInventoryStickers(
  rows: InventoryStickerRow[],
  sort: ColumnSort,
): InventoryStickerRow[] {
  return [...rows].sort((a, b) => {
    let primary: number;
    switch (sort.key) {
      case "name":
        primary = compareSortValues(a.name, b.name, sort.dir);
        break;
      case "status":
        primary = compareSortValues(Number(a.used), Number(b.used), sort.dir);
        break;
      default:
        primary = compareSortValues(a.sends, b.sends, sort.dir);
        break;
    }
    if (primary !== 0) return primary;
    return (
      compareSortValues(a.name, b.name, "asc") ||
      compareSortValues(a.sticker_id, b.sticker_id, "asc")
    );
  });
}

export function InventoryTab({
  snapshotId,
  filters,
}: {
  snapshotId: string;
  filters: AnalyticsFilterParams;
}) {
  const filterKey = useMemo(() => filtersKey(filters), [filters]);
  const [showUnusedOnly, setShowUnusedOnly] = useState(false);
  // Keep the inventory's historical "unused first" default; header clicks can re-sort.
  const [emojiSort, setEmojiSort] = useState<ColumnSort>({ key: "total", dir: "asc" });
  const [stickerSort, setStickerSort] = useState<ColumnSort>({ key: "sends", dir: "asc" });

  const query = useQuery({
    queryKey: ["snapshot", snapshotId, "inventory", filterKey],
    queryFn: () => getInventory(snapshotId, filters),
  });

  const inventory = query.data;
  const emojis = inventory?.emojis ?? [];
  const stickers = inventory?.stickers ?? [];
  const unusedEmojis = emojis.filter((row) => !row.used).length;
  const unusedStickers = stickers.filter((row) => !row.used).length;
  const visibleEmojis = showUnusedOnly ? emojis.filter((row) => !row.used) : emojis;
  const visibleStickers = showUnusedOnly ? stickers.filter((row) => !row.used) : stickers;
  const sortedEmojis = useMemo(
    () => sortInventoryEmojis(visibleEmojis, emojiSort),
    [visibleEmojis, emojiSort],
  );
  const sortedStickers = useMemo(
    () => sortInventoryStickers(visibleStickers, stickerSort),
    [visibleStickers, stickerSort],
  );
  const hasInventory = emojis.length > 0 || stickers.length > 0;
  const hasUnused = unusedEmojis > 0 || unusedStickers > 0;

  return (
    <div className="dea-tab-body">
      <p className="dea-tab-note">
        Server-owned assets only: emoji and stickers that belong to this server's inventory. Usage
        counts respect the active date, channel, author scope and reaction kind filters, and only
        include activity the snapshot covered, so an asset can show as unused simply because it was
        used outside the current filter scope. The emoji source filter does not apply here because
        this list is always server-owned.
      </p>

      <div className="dea-table-controls dea-inventory-toolbar">
        <label className="dea-toggle-inline">
          <Switch
            className="eu-switch"
            checked={showUnusedOnly}
            onCheckedChange={(checked) => setShowUnusedOnly(checked)}
          >
            <SwitchThumb className="eu-switch-thumb" />
          </Switch>
          <span className="eu-check-label">SHOW UNUSED ONLY</span>
        </label>
        {inventory ? (
          <span className="dea-results-count" aria-live="polite">
            {formatNumber(unusedEmojis)} of {formatNumber(emojis.length)} emoji unused ·{" "}
            {formatNumber(unusedStickers)} of {formatNumber(stickers.length)} stickers unused
          </span>
        ) : null}
      </div>

      {query.isPending ? (
        <LoadingPanel label="Loading server inventory" />
      ) : query.isError ? (
        <ErrorPanel
          title="COULD NOT LOAD INVENTORY"
          error={query.error}
          onRetry={() => void query.refetch()}
        />
      ) : !hasInventory ? (
        <EmptyState
          title="NO SERVER INVENTORY AVAILABLE"
          description="No server-owned emoji or stickers were captured for this snapshot. Inventory requires the bot to be able to view the server's emoji and sticker lists — check the coverage warnings on the Overview tab."
        />
      ) : showUnusedOnly && !hasUnused ? (
        <EmptyState
          title="EVERY CAPTURED ASSET HAS BEEN USED"
          description="Within the current filter scope, all captured server emoji and stickers have at least one use. Turn off “Show unused only” to see the full inventory."
          action={
            <button
              type="button"
              className="eu-btn"
              data-variant="secondary"
              onClick={() => setShowUnusedOnly(false)}
            >
              SHOW ALL ASSETS
            </button>
          }
        />
      ) : (
        <>
          <section className="dea-panel" aria-labelledby="dea-inv-emoji-title">
            <div className="dea-panel-head">
              <h2 className="dea-panel-title" id="dea-inv-emoji-title">
                SERVER EMOJI INVENTORY
              </h2>
              <span className="dea-panel-meta">
                {formatNumber(visibleEmojis.length)} SHOWN · {formatNumber(unusedEmojis)} UNUSED
              </span>
            </div>
            <div className="dea-controls-body">
              {visibleEmojis.length === 0 ? (
                <p className="dea-field-hint">
                  No unused server emoji in this scope. All {formatNumber(emojis.length)} captured
                  server emoji have been used.
                </p>
              ) : (
                <div className="eu-table-wrap">
                  <table className="eu-table dea-table dea-table-wide">
                    <thead>
                      <tr>
                        <SortableHeader
                          label="Emoji"
                          sortKey="name"
                          sort={emojiSort.key}
                          dir={emojiSort.dir}
                          onSort={(key) => setEmojiSort((current) => nextSort(current, key))}
                        />
                        <SortableHeader
                          label="Status"
                          sortKey="status"
                          sort={emojiSort.key}
                          dir={emojiSort.dir}
                          onSort={(key) => setEmojiSort((current) => nextSort(current, key))}
                        />
                        <SortableHeader
                          label="Message uses"
                          sortKey="message_uses"
                          sort={emojiSort.key}
                          dir={emojiSort.dir}
                          onSort={(key) => setEmojiSort((current) => nextSort(current, key))}
                        />
                        <SortableHeader
                          label="Reaction adds"
                          sortKey="reactions"
                          sort={emojiSort.key}
                          dir={emojiSort.dir}
                          onSort={(key) => setEmojiSort((current) => nextSort(current, key))}
                        />
                        <SortableHeader
                          label="Total uses"
                          sortKey="total"
                          sort={emojiSort.key}
                          dir={emojiSort.dir}
                          onSort={(key) => setEmojiSort((current) => nextSort(current, key))}
                        />
                      </tr>
                    </thead>
                    <tbody>
                      {sortedEmojis.map((row) => (
                        <tr key={row.emoji_key} className={row.used ? undefined : "dea-row-unused"}>
                          <td>
                            <EmojiCell
                              emoji={{
                                emojiKey: row.emoji_key,
                                kind: inventoryEmojiKind(row),
                                customEmojiId: row.custom_emoji_id,
                                name: row.name,
                                display: row.display,
                                animated: row.animated,
                              }}
                            />
                          </td>
                          <td>
                            {row.used ? (
                              <Badge variant="mint">USED</Badge>
                            ) : (
                              <Badge className="dea-badge-unused">UNUSED</Badge>
                            )}
                            {row.available === false ? (
                              <span className="dea-cell-sub dea-cell-block">
                                Asset unavailable on Discord
                              </span>
                            ) : null}
                          </td>
                          <td className="eu-td-mono dea-num">
                            {formatNumber(row.message_occurrences)}
                          </td>
                          <td className="eu-td-mono dea-num">{formatNumber(row.reaction_adds)}</td>
                          <td className="eu-td-mono dea-num dea-num-strong">
                            {formatNumber(row.total_uses)}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </div>
          </section>

          <section className="dea-panel" aria-labelledby="dea-inv-sticker-title">
            <div className="dea-panel-head">
              <h2 className="dea-panel-title" id="dea-inv-sticker-title">
                SERVER STICKER INVENTORY
              </h2>
              <span className="dea-panel-meta">
                {formatNumber(visibleStickers.length)} SHOWN · {formatNumber(unusedStickers)} UNUSED
              </span>
            </div>
            <div className="dea-controls-body">
              {visibleStickers.length === 0 ? (
                <p className="dea-field-hint">
                  {stickers.length === 0
                    ? "No server stickers were captured in this snapshot."
                    : `No unused server stickers in this scope. All ${formatNumber(stickers.length)} captured stickers have been sent.`}
                </p>
              ) : (
                <div className="eu-table-wrap">
                  <table className="eu-table dea-table dea-table-wide">
                    <thead>
                      <tr>
                        <SortableHeader
                          label="Sticker"
                          sortKey="name"
                          sort={stickerSort.key}
                          dir={stickerSort.dir}
                          onSort={(key) => setStickerSort((current) => nextSort(current, key))}
                        />
                        <SortableHeader
                          label="Status"
                          sortKey="status"
                          sort={stickerSort.key}
                          dir={stickerSort.dir}
                          onSort={(key) => setStickerSort((current) => nextSort(current, key))}
                        />
                        <SortableHeader
                          label="Sends"
                          sortKey="sends"
                          sort={stickerSort.key}
                          dir={stickerSort.dir}
                          onSort={(key) => setStickerSort((current) => nextSort(current, key))}
                        />
                      </tr>
                    </thead>
                    <tbody>
                      {sortedStickers.map((row) => (
                        <tr key={row.sticker_id} className={row.used ? undefined : "dea-row-unused"}>
                          <td>
                            <StickerCell
                              sticker={{
                                stickerId: row.sticker_id,
                                name: row.name,
                                formatType: row.format_type,
                              }}
                            />
                          </td>
                          <td>
                            {row.used ? (
                              <Badge variant="mint">USED</Badge>
                            ) : (
                              <Badge className="dea-badge-unused">UNUSED</Badge>
                            )}
                            {row.available === false ? (
                              <span className="dea-cell-sub dea-cell-block">
                                Asset unavailable on Discord
                              </span>
                            ) : null}
                          </td>
                          <td className="eu-td-mono dea-num dea-num-strong">
                            {formatNumber(row.sends)}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </div>
          </section>
        </>
      )}
    </div>
  );
}
