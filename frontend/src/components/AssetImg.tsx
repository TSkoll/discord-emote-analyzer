import { useEffect, useState, type CSSProperties, type ReactNode } from "react";

interface AssetImgProps {
  /** Image URL, or null when no asset exists. */
  src: string | null;
  /** Accessible label; pass "" for a decorative image that sits next to its text label. */
  alt: string;
  className?: string;
  style?: CSSProperties;
  /** Rendered as a placeholder while loading and permanently if loading fails. */
  fallback: ReactNode;
  loading?: "lazy" | "eager";
}

type LoadState = "loading" | "loaded" | "error";

/**
 * Discord asset with a resilient fallback. The fallback is shown while the
 * remote image loads and stays in place if the CDN returns an error (deleted
 * emoji, unavailable sticker, missing avatar, offline client).
 */
export function AssetImg({ src, alt, className, style, fallback, loading = "lazy" }: AssetImgProps) {
  const [state, setState] = useState<LoadState>(src ? "loading" : "error");

  useEffect(() => {
    setState(src ? "loading" : "error");
  }, [src]);

  const decorative = alt === "";
  const loaded = state === "loaded";
  const showFallback = !loaded;
  const showImage = Boolean(src) && state !== "error";

  return (
    <span className={["dea-asset", className].filter(Boolean).join(" ")} style={style}>
      {showFallback ? (
        <span
          className="dea-asset-fallback"
          role={decorative ? undefined : "img"}
          aria-label={decorative ? undefined : alt}
          aria-hidden={decorative ? true : undefined}
        >
          {fallback}
        </span>
      ) : null}
      {showImage ? (
        <img
          src={src ?? undefined}
          alt={loaded ? alt : ""}
          aria-hidden={loaded ? undefined : true}
          className="dea-asset-img"
          loading={loading}
          decoding="async"
          draggable={false}
          referrerPolicy="no-referrer"
          onLoad={() => setState("loaded")}
          onError={() => setState("error")}
          style={{ opacity: loaded ? 1 : 0 }}
        />
      ) : null}
    </span>
  );
}
