import type { ReactNode } from "react";
import { AppHeader } from "./AppHeader";

/** Standard authenticated page frame: max-width column, header, main, footer. */
export function AppPage({
  children,
  wide = false,
}: {
  children: ReactNode;
  wide?: boolean;
}) {
  return (
    <div className={wide ? "dea-app dea-app-wide" : "dea-app"}>
      <AppHeader />
      <main className="dea-main">{children}</main>
      <footer className="dea-footer">
        <span>
          <strong className="dea-footer-mark">DISCORD EMOTE ANALYZER</strong> // SNAPSHOT ANALYTICS
        </span>
        <span>REACT 19 · VITE · TYPESCRIPT · EVA-UI (MIT)</span>
      </footer>
    </div>
  );
}
