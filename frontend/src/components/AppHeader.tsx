import { useState } from "react";
import { Link } from "react-router-dom";
import { useAuth } from "@/auth/AuthContext";
import { ApiError } from "@/lib/api";
import { profileName } from "@/lib/format";
import { Badge } from "./Badges";
import { ThemeSwitch } from "./ThemeSwitch";
import { UserAvatar } from "./UserAvatar";

/** App-wide header: brand link, signed-in user, role indicator, theme switch, logout. */
export function AppHeader() {
  const { me, isAdmin, logout } = useAuth();
  const [loggingOut, setLoggingOut] = useState(false);
  const [logoutError, setLogoutError] = useState<string | null>(null);

  if (!me) return null;

  const handleLogout = async () => {
    setLoggingOut(true);
    setLogoutError(null);
    try {
      await logout();
    } catch (err) {
      setLogoutError(
        err instanceof ApiError ? err.message : "Could not sign out right now. Please try again.",
      );
      setLoggingOut(false);
    }
  };

  return (
    <>
      <header className="dea-header">
        <Link
          to="/"
          className="dea-brand dea-brand-link"
          aria-label="Discord Emote Analyzer — server list"
        >
          <span className="dea-kicker">EMOTE ANALYSIS SYSTEM // 絵文字解析</span>
          <span className="dea-title">DISCORD EMOTE ANALYZER</span>
        </Link>

        <div className="dea-header-controls">
          <div className="dea-user-chip">
            <UserAvatar user={me.user} size={32} />
            <span className="dea-user-meta">
              <span className="dea-user-name">{profileName(me.user)}</span>
              <span className="dea-user-handle">@{me.user.username}</span>
            </span>
            <Badge variant={isAdmin ? "mint" : "blue"}>{isAdmin ? "ADMIN" : "READ-ONLY"}</Badge>
          </div>
          <ThemeSwitch />
          <button
            type="button"
            className="eu-btn dea-btn-sm"
            data-variant="secondary"
            onClick={() => void handleLogout()}
            disabled={loggingOut}
          >
            {loggingOut ? "SIGNING OUT…" : "LOG OUT"}
          </button>
        </div>
      </header>
      {logoutError ? (
        <p className="dea-inline-error" role="alert">
          {logoutError}
        </p>
      ) : null}
    </>
  );
}
