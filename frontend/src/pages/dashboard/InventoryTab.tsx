import { useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Switch, SwitchThumb } from "@ui-sdk/react/switch";
import { Badge } from "@/components/Badges";
import { EmojiCell } from "@/components/EmojiCell";
import { EmptyState, ErrorPanel, LoadingPanel } from "@/components/States";
import { StickerCell } from "@/components/StickerCell";
import {
  getInventory,
  type AnalyticsFilterParams,
  type InventoryEmojiRow,
} from "@/lib/api";
import { filtersKey, formatNumber } from "@/lib/format";

function inventoryEmojiKind(row: InventoryEmojiRow): "custom" | "unicode" {
  return row.custom_emoji_id || row.emoji_key.startsWith("custom:") ? "custom" : "unicode";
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
                        <th scope="col">Emoji</th>
                        <th scope="col">Status</th>
                        <th scope="col">Message uses</th>
                        <th scope="col">Reaction adds</th>
                        <th scope="col">Total uses</th>
                      </tr>
                    </thead>
                    <tbody>
                      {visibleEmojis.map((row) => (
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
                        <th scope="col">Sticker</th>
                        <th scope="col">Status</th>
                        <th scope="col">Sends</th>
                      </tr>
                    </thead>
                    <tbody>
                      {visibleStickers.map((row) => (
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
