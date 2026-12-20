import { useEffect, useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { ThemeSwitch } from "@/components/ThemeSwitch";
import { loginUrl } from "@/lib/api";

const LOGIN_ERRORS: Record<string, string> = {
  access_denied: "Discord authorization was cancelled or denied. Try again when you're ready.",
  invalid_state:
    "That sign-in attempt expired or was already used. Start the sign-in again from this page.",
  oauth_failed: "Discord sign-in failed while talking to Discord. Try again in a moment.",
  missing_scope:
    "Discord didn't grant the required identify and servers permissions. Approve them to continue.",
  server_config:
    "The server's Discord OAuth configuration is incomplete. Ask the administrator to check the backend settings.",
};

const GENERIC_LOGIN_ERROR = "Discord sign-in couldn't be completed. Please try again.";

export function LoginPage() {
  const [searchParams] = useSearchParams();
  const navigate = useNavigate();
  const [loginError] = useState<string | null>(() => {
    const code = searchParams.get("error");
    if (!code) return null;
    return LOGIN_ERRORS[code] ?? GENERIC_LOGIN_ERROR;
  });

  // Strip the ?error= code from the address bar after capturing it.
  useEffect(() => {
    if (searchParams.has("error")) {
      navigate("/login", { replace: true });
    }
  }, [searchParams, navigate]);

  return (
    <div className="dea-app dea-login-app">
      <header className="dea-header dea-login-header">
        <div className="dea-brand">
          <p className="dea-kicker">EMOTE ANALYSIS SYSTEM // 絵文字解析</p>
          <p className="dea-title">DISCORD EMOTE ANALYZER</p>
        </div>
        <div className="dea-header-controls">
          <ThemeSwitch />
        </div>
      </header>

      <main className="dea-login-main">
        <section className="dea-login-card" aria-labelledby="dea-login-title">
          <div className="dea-login-stripe" aria-hidden="true" />
          <p className="dea-login-kicker">SECURE ACCESS // 認証</p>
          <h1 className="dea-login-title" id="dea-login-title">
            SIGN IN WITH DISCORD
          </h1>
          <p className="dea-login-desc">
            Use your Discord account to explore emoji, reaction and sticker usage from completed
            server scans. Members get read-only analytics for snapshots of servers they are
            currently in that include their captured messages or reactions; administrators can
            also configure and run scans.
          </p>

          {loginError ? (
            <div className="eu-alert dea-login-error" data-variant="emergency" role="alert">
              <div className="eu-alert-rail" aria-hidden="true" />
              <div className="eu-alert-body">
                <div className="eu-alert-head">
                  <span className="eu-alert-jp" lang="ja">
                    認証失敗
                  </span>
                  <span className="eu-alert-title">SIGN-IN ERROR</span>
                </div>
                <p className="eu-alert-desc">{loginError}</p>
              </div>
            </div>
          ) : null}

          <button
            type="button"
            className="eu-btn dea-login-btn"
            data-variant="primary"
            onClick={() => window.location.assign(loginUrl())}
          >
            SIGN IN WITH DISCORD
          </button>

          <ul className="dea-login-points">
            <li>
              <strong>Read-only (members)</strong> — view completed snapshots of servers you are
              currently in that include your captured messages or reactions.
            </li>
            <li>
              <strong>Administrators</strong> — start scans, choose channels and date ranges, and
              manage the scan queue.
            </li>
            <li>
              Sign-in only reads your Discord profile and server list to decide what you can see.
              Nothing is posted on your behalf.
            </li>
          </ul>
        </section>
      </main>

      <footer className="dea-footer">
        <span>
          <strong className="dea-footer-mark">DISCORD EMOTE ANALYZER</strong> // SECURE ACCESS
        </span>
      </footer>
    </div>
  );
}
