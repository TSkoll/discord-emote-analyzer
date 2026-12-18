import { initialsOf, stickerFormatLabel, stickerImageUrl } from "@/lib/format";
import { AssetImg } from "./AssetImg";

export interface StickerVisual {
  stickerId: string;
  name: string;
  formatType: number;
}

const VISUAL_PX: Record<"sm" | "md" | "lg", number> = { sm: 28, md: 40, lg: 80 };

function stickerFallback(name: string, formatType: number): string {
  if (formatType === 3) return "LOTTIE";
  return initialsOf(name);
}

/** Sticker preview + name/format/id. Lottie stickers (format 3) use a text fallback. */
export function StickerCell({
  sticker,
  size = "md",
  showMeta = true,
  className,
}: {
  sticker: StickerVisual;
  size?: "sm" | "md" | "lg";
  showMeta?: boolean;
  className?: string;
}) {
  const px = VISUAL_PX[size];
  const src = stickerImageUrl(sticker.stickerId, sticker.formatType);
  const format = stickerFormatLabel(sticker.formatType);
  const label = `${sticker.name} sticker (${format})`;
  const fallback = <span className="dea-sticker-fallback-text">{stickerFallback(sticker.name, sticker.formatType)}</span>;

  return (
    <span
      className={[
        "dea-sticker",
        `dea-sticker-${size}`,
        showMeta ? "" : "dea-sticker-visual-only",
        className,
      ]
        .filter(Boolean)
        .join(" ")}
    >
      <span className="dea-sticker-visual">
        {src ? (
          <AssetImg
            src={src}
            alt={showMeta ? "" : label}
            className="dea-sticker-img"
            style={{ width: px, height: px }}
            fallback={fallback}
          />
        ) : (
          <span
            className="dea-sticker-text"
            role={showMeta ? undefined : "img"}
            aria-label={showMeta ? undefined : label}
            aria-hidden={showMeta ? true : undefined}
            style={{ fontSize: Math.max(8, Math.round(px * 0.24)) }}
          >
            {stickerFallback(sticker.name, sticker.formatType)}
          </span>
        )}
      </span>
      {showMeta ? (
        <span className="dea-sticker-meta">
          <span className="dea-sticker-name" title={sticker.name}>
            {sticker.name}
          </span>
          <span className="dea-sticker-sub">
            ID {sticker.stickerId} · {format}
          </span>
        </span>
      ) : null}
    </span>
  );
}
