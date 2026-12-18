import type { ReactNode } from "react";
import { AppHeader } from "./AppHeader";

/** Standard authenticated page frame: full-width column, header, main, footer. */
export function AppPage({ children }: { children: ReactNode }) {
  return (
    <div className="dea-app">
      <AppHeader />
      <main className="dea-main">{children}</main>
      <footer className="dea-footer">
        <span>
          <strong className="dea-footer-mark">DISCORD EMOTE ANALYZER</strong> // SNAPSHOT ANALYTICS
        </span>
      </footer>
    </div>
  );
}
