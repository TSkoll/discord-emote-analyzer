import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import { EVA_THEMES, type EvaTheme } from "@/components/evangelion/theme";

/** localStorage key for the selected EVA-UI theme (kept from the foundation). */
export const THEME_STORAGE_KEY = "dea-theme";

const THEME_COLORS: Record<EvaTheme, string> = {
  original: "#060405",
  modern: "#09090b",
  mono: "#0a0a0a",
};

export function isEvaTheme(value: string): value is EvaTheme {
  return EVA_THEMES.some((theme) => theme.id === value);
}

function readStoredTheme(): EvaTheme {
  try {
    const stored = window.localStorage.getItem(THEME_STORAGE_KEY);
    if (stored && isEvaTheme(stored)) return stored;
  } catch {
    // localStorage can be unavailable (privacy mode, blocked storage).
  }
  return "original";
}

interface ThemeContextValue {
  theme: EvaTheme;
  setTheme: (theme: EvaTheme) => void;
}

const ThemeContext = createContext<ThemeContextValue | null>(null);

export function ThemeProvider({ children }: { children: ReactNode }) {
  const [theme, setThemeState] = useState<EvaTheme>(readStoredTheme);

  useEffect(() => {
    try {
      window.localStorage.setItem(THEME_STORAGE_KEY, theme);
    } catch {
      // Persisting the theme is best-effort; in-memory state still works.
    }
    const meta = document.querySelector('meta[name="theme-color"]');
    meta?.setAttribute("content", THEME_COLORS[theme]);
  }, [theme]);

  const setTheme = useCallback((next: EvaTheme) => setThemeState(next), []);
  const value = useMemo(() => ({ theme, setTheme }), [theme, setTheme]);

  return <ThemeContext.Provider value={value}>{children}</ThemeContext.Provider>;
}

export function useTheme(): ThemeContextValue {
  const ctx = useContext(ThemeContext);
  if (!ctx) throw new Error("useTheme must be used inside ThemeProvider");
  return ctx;
}
