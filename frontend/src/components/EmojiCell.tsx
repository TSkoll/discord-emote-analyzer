import { emojiImageUrl } from "@/lib/format";
import { AssetImg } from "./AssetImg";

export interface EmojiVisual {
  emojiKey?: string;
  kind: "custom" | "unicode" | string;
  customEmojiId?: string | null;
  name?: string | null;
  display: string;
  animated?: boolean;
}

const VISUAL_PX: Record<"sm" | "md" | "lg", number> = { sm: 22, md: 30, lg: 48 };

function cleanUnicodeDisplay(display: string, emojiKey?: string): string {
  const source = display || emojiKey || "";
  if (source.startsWith("unicode:")) return source.slice("unicode:".length);
  return source;
}

/**
 * Emoji visual + name/display/id. Custom emoji load from the Discord CDN with
 * a textual fallback; Unicode emoji render as their glyph.
 */
export function EmojiCell({
  emoji,
  size = "md",
  showMeta = true,
  className,
}: {
  emoji: EmojiVisual;
  size?: "sm" | "md" | "lg";
  showMeta?: boolean;
  className?: string;
}) {
  const isCustom = emoji.kind === "custom" || Boolean(emoji.customEmojiId);
  const px = VISUAL_PX[size];
  const glyph = cleanUnicodeDisplay(emoji.display, emoji.emojiKey);
  const name = emoji.name?.trim() || null;
  const labelName = name
    ? `:${name}:`
    : isCustom
      ? "Custom emoji"
      : glyph || "Unicode emoji";
  const primary = isCustom ? `:${name ?? "emoji"}:` : glyph || "—";
  const subParts: string[] = [];
  if (isCustom && emoji.customEmojiId) subParts.push(`ID ${emoji.customEmojiId}`);
  if (isCustom && emoji.animated) subParts.push("animated");
  if (!isCustom) subParts.push("Unicode glyph");

  const visual = isCustom && emoji.customEmojiId ? (
    <AssetImg
      src={emojiImageUrl(emoji.customEmojiId, Boolean(emoji.animated))}
      alt={showMeta ? "" : labelName}
      className="dea-emoji-img"
      style={{ width: px, height: px }}
      fallback={<span className="dea-emoji-letter">{name ? name.slice(0, 1).toUpperCase() : "?"}</span>}
    />
  ) : (
    <span
      className="dea-emoji-glyph"
      style={{ fontSize: Math.round(px * 0.74) }}
      aria-hidden={showMeta ? true : undefined}
      role={showMeta ? undefined : "img"}
      aria-label={showMeta ? undefined : labelName}
    >
      {isCustom ? "?" : glyph || "?"}
    </span>
  );

  return (
    <span
      className={[
        "dea-emoji",
        `dea-emoji-${size}`,
        showMeta ? "" : "dea-emoji-visual-only",
        className,
      ]
        .filter(Boolean)
        .join(" ")}
    >
      <span className="dea-emoji-visual">{visual}</span>
      {showMeta ? (
        <span className="dea-emoji-meta">
          <span className="dea-emoji-name" title={emoji.emojiKey}>
            {primary}
          </span>
          {subParts.length > 0 ? <span className="dea-emoji-sub">{subParts.join(" · ")}</span> : null}
        </span>
      ) : null}
    </span>
  );
}
