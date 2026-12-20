import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  ApiError,
  appendFilterParams,
  apiFetch,
  cancelScan,
  createScan,
  deleteScan,
  getChannelDetail,
  getEmojis,
  getInventoryEmojiDetail,
  getInventoryStickerDetail,
  getMe,
  getMemberDetail,
  getMyStats,
  getTimeseries,
  setCsrfToken,
  setUnauthorizedHandler,
} from "./api";

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

describe("appendFilterParams", () => {
  it("adds only non-default filter params", () => {
    const params = appendFilterParams(new URLSearchParams({ kind: "reactions" }), {
      from: 100,
      to: 200,
      channels: ["1", "2"],
      emoji_source: "external",
      author_scope: "all",
      reaction_kind: "super",
    });
    expect(params.get("kind")).toBe("reactions");
    expect(params.get("from")).toBe("100");
    expect(params.get("to")).toBe("200");
    expect(params.get("channels")).toBe("1,2");
    expect(params.get("emoji_source")).toBe("external");
    expect(params.get("author_scope")).toBe("all");
    expect(params.get("reaction_kind")).toBe("super");
  });

  it("omits default author scope, all reactions, unset source and empty channels", () => {
    const params = appendFilterParams(new URLSearchParams(), {
      author_scope: "members",
      reaction_kind: "all",
      channels: [],
    });
    expect(params.toString()).toBe("");
  });
});

describe("apiFetch", () => {
  beforeEach(() => {
    setCsrfToken(null);
    setUnauthorizedHandler(null);
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("sends credentials and parses successful JSON", async () => {
    const fetchMock = vi.fn(async () => jsonResponse({ ok: true }));
    vi.stubGlobal("fetch", fetchMock);

    await expect(apiFetch<{ ok: boolean }>("/test")).resolves.toEqual({ ok: true });
    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as unknown as [string, RequestInit];
    expect(url).toBe("/api/test");
    expect(init.credentials).toBe("include");
    expect(init.method).toBe("GET");
  });

  it("appends query params and skips empty values", async () => {
    const fetchMock = vi.fn(async () => jsonResponse({}));
    vi.stubGlobal("fetch", fetchMock);

    await apiFetch("/test", { query: { a: 1, b: undefined, c: null, d: "", e: "x y" } });
    const [url] = fetchMock.mock.calls[0] as unknown as [string];
    expect(url).toBe("/api/test?a=1&e=x+y");
  });

  it("returns undefined for 204 responses", async () => {
    vi.stubGlobal("fetch", vi.fn(async () => new Response(null, { status: 204 })));
    await expect(deleteScan("scan-1")).resolves.toBeUndefined();
  });

  it("normalises backend error envelopes into ApiError", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () =>
        jsonResponse({ error: { code: "conflict", message: "Already running." } }, 409),
      ),
    );

    await expect(apiFetch("/thing")).rejects.toMatchObject({
      name: "ApiError",
      status: 409,
      code: "conflict",
      message: "Already running.",
    });
  });

  it("handles non-JSON error bodies safely", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => new Response("<html>bad gateway</html>", { status: 502 })),
    );

    try {
      await apiFetch("/thing");
      throw new Error("should have thrown");
    } catch (err) {
      expect(err).toBeInstanceOf(ApiError);
      const apiError = err as ApiError;
      expect(apiError.status).toBe(502);
      expect(apiError.code).toBe("http_502");
      expect(apiError.message).toMatch(/Discord/);
    }
  });

  it("wraps network failures as a status 0 ApiError", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => {
        throw new TypeError("Failed to fetch");
      }),
    );

    await expect(apiFetch("/thing")).rejects.toMatchObject({
      status: 0,
      code: "network_error",
    });
  });

  it("invokes the unauthorized handler on 401 except for /auth/me", async () => {
    const onUnauthorized = vi.fn();
    setUnauthorizedHandler(onUnauthorized);
    const fetchMock = vi.fn(async () =>
      jsonResponse({ error: { code: "unauthenticated", message: "Sign in." } }, 401),
    );
    vi.stubGlobal("fetch", fetchMock);

    await expect(getMe()).rejects.toMatchObject({ status: 401 });
    expect(onUnauthorized).not.toHaveBeenCalled();

    await expect(apiFetch("/guilds")).rejects.toMatchObject({ status: 401 });
    expect(onUnauthorized).toHaveBeenCalledTimes(1);
  });

  it("adds the CSRF header on mutations and serialises JSON bodies", async () => {
    const fetchMock = vi.fn(async (_url: string, _init?: RequestInit) =>
      jsonResponse({ scan: { id: "scan-9" } }, 201),
    );
    vi.stubGlobal("fetch", fetchMock);
    setCsrfToken("csrf-token-123");

    await createScan("guild-1", { channel_ids: ["10", "20"], include_threads: true });

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as unknown as [string, RequestInit];
    expect(url).toBe("/api/guilds/guild-1/scans");
    expect(init.method).toBe("POST");
    const headers = init.headers as Record<string, string>;
    expect(headers["x-csrf-token"]).toBe("csrf-token-123");
    expect(headers["Content-Type"]).toBe("application/json");
    expect(JSON.parse(String(init.body))).toEqual({
      channel_ids: ["10", "20"],
      include_threads: true,
    });
  });

  it("fetches the CSRF token from /auth/me when a mutation runs before bootstrap", async () => {
    setCsrfToken(null);
    const fetchMock = vi.fn(async (url: string, _init?: RequestInit) => {
      if (url === "/api/auth/me") {
        return jsonResponse({
          user: { id: "1", username: "u", global_name: null, avatar: null },
          is_admin: true,
          csrf_token: "fresh-token",
          session_expires_at: 1,
        });
      }
      return jsonResponse({ scan: { id: "x" } });
    });
    vi.stubGlobal("fetch", fetchMock);

    await cancelScan("scan/with space");

    expect(fetchMock).toHaveBeenCalledTimes(2);
    const [firstUrl] = fetchMock.mock.calls[0] as unknown as [string];
    expect(firstUrl).toBe("/api/auth/me");
    const [secondUrl, secondInit] = fetchMock.mock.calls[1] as unknown as [string, RequestInit];
    expect(secondUrl).toBe("/api/scans/scan%2Fwith%20space/cancel");
    expect((secondInit.headers as Record<string, string>)["x-csrf-token"]).toBe("fresh-token");
  });

  it("builds analytics URLs with encoded ids, filters and extra params", async () => {
    const fetchMock = vi.fn(async (_url: string, _init?: RequestInit) =>
      jsonResponse({ items: [] }),
    );
    vi.stubGlobal("fetch", fetchMock);

    await getTimeseries("snap/1", "week", { from: 5, to: 9, author_scope: "all" });
    await getEmojis("snap/1", {
      kind: "reactions",
      q: "party",
      sort: "burst",
      sortDir: "asc",
      limit: 25,
      offset: 50,
      filters: { channels: ["10"], reaction_kind: "normal" },
    });

    const [timeseriesUrl] = fetchMock.mock.calls[0] as unknown as [string];
    expect(timeseriesUrl).toBe(
      "/api/snapshots/snap%2F1/timeseries?granularity=week&from=5&to=9&author_scope=all",
    );

    const [emojisUrl] = fetchMock.mock.calls[1] as unknown as [string];
    const parsed = new URL(emojisUrl, "http://localhost");
    expect(parsed.pathname).toBe("/api/snapshots/snap%2F1/emojis");
    expect(parsed.searchParams.get("kind")).toBe("reactions");
    expect(parsed.searchParams.get("q")).toBe("party");
    expect(parsed.searchParams.get("sort")).toBe("burst");
    expect(parsed.searchParams.get("sort_dir")).toBe("asc");
    expect(parsed.searchParams.get("limit")).toBe("25");
    expect(parsed.searchParams.get("offset")).toBe("50");
    expect(parsed.searchParams.get("channels")).toBe("10");
    expect(parsed.searchParams.get("reaction_kind")).toBe("normal");
  });

  it("builds detail URLs for members, channels and inventory assets", async () => {
    const fetchMock = vi.fn(async (_url: string, _init?: RequestInit) =>
      jsonResponse({}),
    );
    vi.stubGlobal("fetch", fetchMock);

    await getMemberDetail("snap/1", { userId: "user 1", filters: { channels: ["10"] } });
    await getChannelDetail("snap/1", { channelId: "chan&1" });
    await getInventoryEmojiDetail("snap/1", {
      emojiKey: "custom:123",
      filters: { emoji_source: "unicode" },
    });
    await getInventoryStickerDetail("snap/1", { stickerId: "456" });
    await getMyStats("snap/1", { channels: ["10"], emoji_source: "unicode" });

    const urls = fetchMock.mock.calls.map((call) => call[0] as string);
    expect(urls[0]).toBe(
      "/api/snapshots/snap%2F1/members/detail?user_id=user+1&channels=10",
    );
    expect(urls[1]).toBe(
      "/api/snapshots/snap%2F1/channels/detail?channel_id=chan%261",
    );
    expect(urls[2]).toBe(
      "/api/snapshots/snap%2F1/inventory/emojis/detail?emoji_key=custom%3A123&emoji_source=unicode",
    );
    expect(urls[3]).toBe(
      "/api/snapshots/snap%2F1/inventory/stickers/detail?sticker_id=456",
    );
    expect(urls[4]).toBe(
      "/api/snapshots/snap%2F1/me?channels=10&emoji_source=unicode",
    );
  });
});
