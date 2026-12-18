import type { ReactNode } from "react";
import { Link } from "react-router-dom";
import { EvaProgress } from "@/components/evangelion/progress";
import { ApiError } from "@/lib/api";

export function errorMessage(error: unknown): string {
  if (error instanceof ApiError) return error.message;
  if (error instanceof Error && error.message) return error.message;
  return "An unexpected error occurred. Try again.";
}

/** EVA-styled loading panel with an indeterminate progress bar. */
export function LoadingPanel({ label = "Loading data" }: { label?: string }) {
  return (
    <div className="dea-state" role="status" aria-live="polite">
      <div className="dea-state-kicker">STANDBY // 読込中</div>
      <EvaProgress indeterminate label={label.toUpperCase()} box tone="amber" />
    </div>
  );
}

/** Inline or page-level error alert with an optional retry button. */
export function ErrorPanel({
  title = "REQUEST FAILED",
  error,
  message,
  onRetry,
  children,
}: {
  title?: string;
  error?: unknown;
  message?: string;
  onRetry?: () => void;
  children?: ReactNode;
}) {
  const text = message ?? (error != null ? errorMessage(error) : "Something went wrong. Try again.");
  return (
    <div className="eu-alert dea-alert-panel" data-variant="emergency" role="alert">
      <div className="eu-alert-rail" aria-hidden="true" />
      <div className="eu-alert-body">
        <div className="eu-alert-head">
          <span className="eu-alert-jp" lang="ja">
            障害
          </span>
          <span className="eu-alert-title">{title}</span>
        </div>
        <p className="eu-alert-desc">{text}</p>
        {onRetry || children ? (
          <div className="dea-state-actions">
            {children}
            {onRetry ? (
              <button type="button" className="eu-btn dea-btn-sm" data-variant="secondary" onClick={onRetry}>
                RETRY
              </button>
            ) : null}
          </div>
        ) : null}
      </div>
    </div>
  );
}

/** Friendly empty-data panel. */
export function EmptyState({
  title = "NO DATA",
  description,
  action,
}: {
  title?: string;
  description?: ReactNode;
  action?: ReactNode;
}) {
  return (
    <div className="dea-state dea-empty" role="status">
      <div className="dea-state-kicker">NO RECORDS // 該当なし</div>
      <p className="dea-state-title">{title}</p>
      {description ? <p className="dea-state-desc">{description}</p> : null}
      {action ? <div className="dea-state-actions">{action}</div> : null}
    </div>
  );
}

/** Shown when a viewer navigates directly to an admin-only route. */
export function AccessDeniedView({ message }: { message?: string }) {
  return (
    <section className="dea-page-state" aria-labelledby="dea-denied-title">
      <div className="eu-alert dea-alert-panel" role="alert">
        <div className="eu-alert-rail" aria-hidden="true" />
        <div className="eu-alert-body">
          <div className="eu-alert-head">
            <span className="eu-alert-jp" lang="ja">
              権限不足
            </span>
            <span className="eu-alert-title" id="dea-denied-title">
              ACCESS DENIED
            </span>
          </div>
          <p className="eu-alert-desc">
            {message ??
              "This area is restricted to administrators. Your account has read-only access to completed snapshots."}
          </p>
        </div>
      </div>
      <div className="dea-page-state-actions">
        <Link to="/" className="eu-btn" data-variant="primary">
          SERVER LIST
        </Link>
      </div>
    </section>
  );
}

/** Friendly not-found / inaccessible-resource view. */
export function NotFoundView({
  title = "NOT FOUND",
  message,
  code = "404",
  children,
}: {
  title?: string;
  message?: ReactNode;
  code?: string;
  children?: ReactNode;
}) {
  return (
    <section className="dea-page-state" aria-labelledby="dea-notfound-title">
      <div className="eu-alert dea-alert-panel" role="alert">
        <div className="eu-alert-rail" aria-hidden="true" />
        <div className="eu-alert-body">
          <div className="eu-alert-head">
            <span className="eu-alert-jp" lang="ja">
              該当なし
            </span>
            <span className="eu-alert-title" id="dea-notfound-title">
              {code} · {title}
            </span>
          </div>
          <p className="eu-alert-desc">
            {message ??
              "This page doesn't exist, or the resource isn't available to your account. Check the link or head back to the server list."}
          </p>
        </div>
      </div>
      <div className="dea-page-state-actions">
        {children}
        <Link to="/" className="eu-btn" data-variant="primary">
          SERVER LIST
        </Link>
      </div>
    </section>
  );
}
