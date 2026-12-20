import { lazy, Suspense, type ReactNode } from "react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { BrowserRouter, Navigate, Route, Routes } from "react-router-dom";
import { AuthProvider, useAuth } from "@/auth/AuthContext";
import { EvaProgress } from "@/components/evangelion/progress";
import { EvaShell } from "@/components/evangelion/shell";
import { AppPage } from "@/components/Page";
import { ErrorPanel, LoadingPanel } from "@/components/States";
import { ThemeSwitch } from "@/components/ThemeSwitch";
import { ApiError } from "@/lib/api";
import { LoginPage } from "@/pages/LoginPage";
import { ThemeProvider, useTheme } from "@/theme/ThemeContext";
import "@/App.css";

// Route-level code splitting: authenticated pages load on demand instead of
// shipping the scan/dashboard code to every visitor.
const GuildsPage = lazy(() =>
  import("@/pages/GuildsPage").then((module) => ({ default: module.GuildsPage })),
);
const GuildHomePage = lazy(() =>
  import("@/pages/GuildHomePage").then((module) => ({ default: module.GuildHomePage })),
);
const ScanConfigPage = lazy(() =>
  import("@/pages/ScanConfigPage").then((module) => ({ default: module.ScanConfigPage })),
);
const ScanProgressPage = lazy(() =>
  import("@/pages/ScanProgressPage").then((module) => ({ default: module.ScanProgressPage })),
);
const DashboardPage = lazy(() =>
  import("@/pages/dashboard/DashboardPage").then((module) => ({
    default: module.DashboardPage,
  })),
);
const NotFoundPage = lazy(() =>
  import("@/pages/NotFoundPage").then((module) => ({ default: module.NotFoundPage })),
);

function RouteLoadingScreen() {
  return (
    <AppPage>
      <LoadingPanel label="Loading page" />
    </AppPage>
  );
}

/** Don't retry client errors (4xx); retry network failures and 5xx once. */
function shouldRetry(failureCount: number, error: unknown): boolean {
  if (error instanceof ApiError && error.status >= 400 && error.status < 500) return false;
  return failureCount < 1;
}

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      retry: shouldRetry,
      staleTime: 15_000,
      refetchOnWindowFocus: false,
    },
    mutations: {
      retry: false,
    },
  },
});

function BootFrame({ children }: { children: ReactNode }) {
  return (
    <div className="dea-app dea-boot-app">
      <header className="dea-header dea-login-header">
        <div className="dea-brand">
          <p className="dea-kicker">EMOTE ANALYSIS SYSTEM // 絵文字解析</p>
          <p className="dea-title">DISCORD EMOTE ANALYZER</p>
        </div>
        <div className="dea-header-controls">
          <ThemeSwitch />
        </div>
      </header>
      <main className="dea-boot-main">{children}</main>
      <footer className="dea-footer">
        <span>
          <strong className="dea-footer-mark">DISCORD EMOTE ANALYZER</strong> // SYSTEM BOOT
        </span>
      </footer>
    </div>
  );
}

function AuthLoadingScreen() {
  return (
    <BootFrame>
      <div className="dea-state" role="status" aria-live="polite">
        <div className="dea-state-kicker">SYSTEM BOOT // 起動中</div>
        <p className="dea-state-title">CHECKING SESSION</p>
        <p className="dea-state-desc">
          Verifying your Discord session with the analyzer backend…
        </p>
        <EvaProgress indeterminate label="AUTHENTICATING" box tone="amber" />
      </div>
    </BootFrame>
  );
}

function AuthErrorScreen({ error, onRetry }: { error: Error; onRetry: () => void }) {
  return (
    <BootFrame>
      <ErrorPanel title="COULD NOT VERIFY SESSION" error={error} onRetry={onRetry} />
    </BootFrame>
  );
}

/**
 * Route table. The guards here are UX only — the backend enforces every
 * permission on each request. Unauthenticated visitors see the login screen;
 * signed-in viewers hitting admin-only pages get an access-denied view there.
 */
function AppRoutes() {
  const { me, isBootstrapping, bootError, retryBootstrap } = useAuth();

  if (isBootstrapping) return <AuthLoadingScreen />;
  if (bootError) return <AuthErrorScreen error={bootError} onRetry={retryBootstrap} />;
  if (!me) return <LoginPage />;

  return (
    <Suspense fallback={<RouteLoadingScreen />}>
      <Routes>
        <Route path="/" element={<GuildsPage />} />
        <Route path="/login" element={<Navigate to="/" replace />} />
        <Route path="/guilds/:guildId" element={<GuildHomePage />} />
        <Route path="/guilds/:guildId/scan/new" element={<ScanConfigPage />} />
        <Route path="/scans/:scanId" element={<ScanProgressPage />} />
        <Route path="/snapshots/:snapshotId" element={<DashboardPage />} />
        <Route path="*" element={<NotFoundPage />} />
      </Routes>
    </Suspense>
  );
}

function ThemedApp() {
  const { theme } = useTheme();
  return (
    <EvaShell theme={theme}>
      <AuthProvider>
        <BrowserRouter>
          <AppRoutes />
        </BrowserRouter>
      </AuthProvider>
    </EvaShell>
  );
}

export default function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <ThemeProvider>
        <ThemedApp />
      </ThemeProvider>
    </QueryClientProvider>
  );
}
