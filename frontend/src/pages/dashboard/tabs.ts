export const DASHBOARD_TABS = [
  { id: "overview", label: "OVERVIEW" },
  { id: "my-stats", label: "MY STATS" },
  { id: "message-emojis", label: "MESSAGE EMOJIS" },
  { id: "reactions", label: "REACTIONS" },
  { id: "stickers", label: "STICKERS" },
  { id: "members", label: "MEMBERS" },
  { id: "channels", label: "CHANNELS" },
  { id: "inventory", label: "INVENTORY" },
] as const;

export type DashboardTab = (typeof DASHBOARD_TABS)[number]["id"];

export function isDashboardTab(value: string | null): value is DashboardTab {
  return DASHBOARD_TABS.some((tab) => tab.id === value);
}
