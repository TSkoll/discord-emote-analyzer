import type { ReactNode } from "react";
import { channelKindTag } from "@/lib/format";

type BadgeVariant = "amber" | "blue" | "mint" | "emergency" | "red-plate" | "monolith";

export function Badge({
  variant,
  children,
  className,
  title,
}: {
  variant?: BadgeVariant;
  children: ReactNode;
  className?: string;
  title?: string;
}) {
  return (
    <span
      className={["eu-badge", className].filter(Boolean).join(" ")}
      data-variant={variant}
      title={title}
    >
      {children}
    </span>
  );
}

/** Where an emoji/sticker came from: server-owned, external, or Unicode. */
export function SourceBadge({ source }: { source: string }) {
  switch (source) {
    case "guild":
      return <Badge variant="mint">SERVER</Badge>;
    case "external":
      return <Badge variant="blue">EXTERNAL</Badge>;
    case "unicode":
      return <Badge>UNICODE</Badge>;
    case "other":
      return <Badge>OTHER</Badge>;
    default:
      return <Badge>{source.toUpperCase()}</Badge>;
  }
}

const STATUS_META: Record<string, { label: string; variant?: BadgeVariant }> = {
  queued: { label: "QUEUED" },
  running: { label: "RUNNING", variant: "blue" },
  completed: { label: "COMPLETED", variant: "mint" },
  failed: { label: "FAILED", variant: "emergency" },
  cancelled: { label: "CANCELLED" },
  interrupted: { label: "INTERRUPTED" },
  pending: { label: "PENDING" },
  done: { label: "DONE", variant: "mint" },
  skipped: { label: "SKIPPED" },
};

export function StatusBadge({ status }: { status: string }) {
  const meta = STATUS_META[status] ?? { label: status.replace(/_/g, " ").toUpperCase() };
  return (
    <Badge variant={meta.variant} className="dea-status-badge">
      {meta.label}
    </Badge>
  );
}

/** Channel kind tag, e.g. TEXT / FORUM / THREAD. */
export function KindTag({ kind }: { kind: string }) {
  return (
    <span className="dea-kind-tag" title={kind}>
      {channelKindTag(kind)}
    </span>
  );
}
