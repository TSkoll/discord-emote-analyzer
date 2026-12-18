import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  type ReactNode,
} from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  ApiError,
  getMe,
  logout as apiLogout,
  setCsrfToken,
  setUnauthorizedHandler,
  type MeResponse,
} from "@/lib/api";

/** Query key for the current session (`MeResponse | null`, null = signed out). */
export const AUTH_QUERY_KEY = ["auth", "me"] as const;

interface AuthContextValue {
  /** Current session, or null when unauthenticated. */
  me: MeResponse | null;
  isAdmin: boolean;
  /** True only during the initial `/api/auth/me` bootstrap. */
  isBootstrapping: boolean;
  /** Error from a failed (non-401) `/api/auth/me` request. */
  bootError: Error | null;
  retryBootstrap: () => void;
  logout: () => Promise<void>;
}

const AuthContext = createContext<AuthContextValue | null>(null);

async function fetchMe(): Promise<MeResponse | null> {
  try {
    return await getMe();
  } catch (err) {
    if (err instanceof ApiError && err.status === 401) return null;
    throw err;
  }
}

export function AuthProvider({ children }: { children: ReactNode }) {
  const queryClient = useQueryClient();

  const query = useQuery<MeResponse | null, Error>({
    queryKey: AUTH_QUERY_KEY,
    queryFn: fetchMe,
    retry: false,
    staleTime: 30_000,
    gcTime: Infinity,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
  });

  const me = query.data ?? null;

  // Keep the API client's CSRF token in sync with the session.
  useEffect(() => {
    setCsrfToken(me?.csrf_token ?? null);
  }, [me?.csrf_token]);

  // Any 401 from a non-auth/bootstrap request means the session is gone:
  // drop auth state so the login screen replaces the protected UI.
  useEffect(() => {
    setUnauthorizedHandler(() => {
      setCsrfToken(null);
      queryClient.setQueryData<MeResponse | null>(AUTH_QUERY_KEY, null);
    });
    return () => setUnauthorizedHandler(null);
  }, [queryClient]);

  const retryBootstrap = useCallback(() => {
    void query.refetch();
  }, [query.refetch]);

  const logout = useCallback(async () => {
    try {
      await apiLogout();
    } catch (err) {
      // A 401 means the session is already gone; treat logout as successful.
      if (!(err instanceof ApiError && err.status === 401)) throw err;
    }
    setCsrfToken(null);
    // Drop auth data first so the UI swaps to the login screen, then evict every
    // cached analytics query except the auth entry itself.
    queryClient.setQueryData<MeResponse | null>(AUTH_QUERY_KEY, null);
    void queryClient.cancelQueries({
      predicate: (query) => query.queryKey[0] !== "auth",
    });
    queryClient.removeQueries({
      predicate: (query) => query.queryKey[0] !== "auth",
    });
  }, [queryClient]);

  const value = useMemo<AuthContextValue>(
    () => ({
      me,
      isAdmin: me?.is_admin ?? false,
      isBootstrapping: query.isPending,
      bootError: query.error ?? null,
      retryBootstrap,
      logout,
    }),
    [me, query.isPending, query.error, retryBootstrap, logout],
  );

  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
}

export function useAuth(): AuthContextValue {
  const ctx = useContext(AuthContext);
  if (!ctx) throw new Error("useAuth must be used inside AuthProvider");
  return ctx;
}
