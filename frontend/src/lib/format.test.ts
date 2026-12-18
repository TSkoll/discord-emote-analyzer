import { describe, expect, it } from "vitest";
import {
  DEFAULT_FILTERS,
  avatarUrl,
  countActiveFilters,
  dateRangeError,
  emojiImageUrl,
  filtersKey,
  formatCompactNumber,
  formatDateTime,
  formatNumber,
  formatPercent,
  guildIconUrl,
  parseLocalDateEnd,
  parseLocalDateStart,
  stickerImageUrl,
  toApiFilters,
  utcBucketLabel,
  type DashboardFilters,
} from "./format";

describe("number formatting", () => {
  it("formats grouped numbers and handles null/NaN", () => {
    expect(formatNumber(1234567)).toBe("1,234,567");
    expect(formatNumber(0)).toBe("0");
    expect(formatNumber(null)).toBe("0");
    expect(formatNumber(undefined)).toBe("0");
    expect(formatNumber(Number.NaN)).toBe("0");
  });

  it("formats compact numbers for chart axes", () => {
    expect(formatCompactNumber(1500)).toBe("1.5K");
    expect(formatCompactNumber(42)).toBe("42");
    expect(formatCompactNumber(null)).toBe("0");
  });

  it("formats 0..1 shares as percentages", () => {
    expect(formatPercent(1)).toBe("100%");
    expect(formatPercent(0.1234)).toBe("12.3%");
    expect(formatPercent(0)).toBe("0%");
    expect(formatPercent(-0.2)).toBe("0%");
    expect(formatPercent(null)).toBe("0%");
    expect(formatPercent(0.0004)).toBe("<0.1%");
  });
});

describe("local date inputs", () => {
  it("parses dates as local start-of-day and end-of-day", () => {
    expect(parseLocalDateStart("2026-03-15")).toBe(new Date(2026, 2, 15, 0, 0, 0, 0).getTime());
    expect(parseLocalDateEnd("2026-03-15")).toBe(new Date(2026, 2, 15, 23, 59, 59, 999).getTime());
  });

  it("rejects empty, malformed and impossible dates", () => {
    expect(parseLocalDateStart("")).toBeNull();
    expect(parseLocalDateStart("2026-02-30")).toBeNull();
    expect(parseLocalDateStart("2026-13-01")).toBeNull();
    expect(parseLocalDateEnd("15/03/2026")).toBeNull();
    expect(parseLocalDateEnd("2026-00-10")).toBeNull();
  });

  it("handles leap days", () => {
    expect(parseLocalDateStart("2028-02-29")).toBe(new Date(2028, 1, 29, 0, 0, 0, 0).getTime());
    expect(parseLocalDateStart("2026-02-29")).toBeNull();
  });
});

describe("dashboard filters", () => {
  const filter = (patch: Partial<DashboardFilters>): DashboardFilters => ({
    ...DEFAULT_FILTERS,
    ...patch,
  });

  it("has no API params for default filters", () => {
    expect(toApiFilters(DEFAULT_FILTERS)).toEqual({});
    expect(filtersKey(toApiFilters(DEFAULT_FILTERS))).toBe("");
    expect(countActiveFilters(DEFAULT_FILTERS)).toBe(0);
  });

  it("converts dates, channels, source, author scope and reaction kind", () => {
    const api = toApiFilters(
      filter({
        fromDate: "2026-03-01",
        toDate: "2026-03-07",
        channelIds: ["222", "111"],
        emojiSource: "server",
        authorScope: "all",
        reactionKind: "super",
      }),
    );
    expect(api).toEqual({
      from: new Date(2026, 2, 1, 0, 0, 0, 0).getTime(),
      to: new Date(2026, 2, 7, 23, 59, 59, 999).getTime(),
      channels: ["222", "111"],
      emoji_source: "server",
      author_scope: "all",
      reaction_kind: "super",
    });
    expect(filtersKey(api)).toBe(
      `from=${api.from}&to=${api.to}&channels=222%2C111&emoji_source=server&author_scope=all&reaction_kind=super`,
    );
  });

  it("omits default values and empty channel selections", () => {
    expect(toApiFilters(filter({ channelIds: [] }))).toEqual({});
    expect(
      toApiFilters(
        filter({ emojiSource: "all", authorScope: "members", reactionKind: "all" }),
      ),
    ).toEqual({});
    expect(toApiFilters(filter({ fromDate: "2026-03-01" }))).toEqual({
      from: new Date(2026, 2, 1, 0, 0, 0, 0).getTime(),
    });
  });

  it("converts each non-default emoji source", () => {
    expect(toApiFilters(filter({ emojiSource: "server" }))).toEqual({ emoji_source: "server" });
    expect(toApiFilters(filter({ emojiSource: "external" }))).toEqual({ emoji_source: "external" });
    expect(toApiFilters(filter({ emojiSource: "unicode" }))).toEqual({ emoji_source: "unicode" });
  });

  it("omits invalid date strings", () => {
    expect(toApiFilters(filter({ fromDate: "not-a-date", toDate: "2026-03-07" }))).toEqual({
      to: new Date(2026, 2, 7, 23, 59, 59, 999).getTime(),
    });
  });

  it("counts active filter groups", () => {
    expect(
      countActiveFilters(
        filter({
          fromDate: "2026-03-01",
          channelIds: ["1"],
          emojiSource: "unicode",
          authorScope: "all",
          reactionKind: "normal",
        }),
      ),
    ).toBe(5);
    expect(countActiveFilters(filter({ toDate: "2026-03-01" }))).toBe(1);
    expect(countActiveFilters(filter({ channelIds: [] }))).toBe(1);
    expect(countActiveFilters(filter({ emojiSource: "external" }))).toBe(1);
  });

  it("validates the date range", () => {
    expect(dateRangeError(filter({}))).toBeNull();
    expect(dateRangeError(filter({ fromDate: "2026-03-05", toDate: "2026-03-05" }))).toBeNull();
    expect(dateRangeError(filter({ fromDate: "2026-03-01", toDate: "2026-03-31" }))).toBeNull();
    expect(dateRangeError(filter({ fromDate: "2026-03-05", toDate: "2026-03-04" }))).toMatch(
      /on or before/,
    );
    expect(dateRangeError(filter({ fromDate: "2026-02-30" }))).toMatch(/not a valid date/);
    expect(dateRangeError(filter({ toDate: "nope" }))).toMatch(/not a valid date/);
  });
});

describe("UTC bucket labels", () => {
  it("labels day, week and month buckets in UTC", () => {
    const day = Date.UTC(2026, 2, 4, 0, 0, 0);
    expect(utcBucketLabel(day, "day")).toBe("Mar 4");
    expect(utcBucketLabel(day, "day", true)).toBe("Mar 4, 2026 (UTC)");

    const monday = Date.UTC(2026, 2, 2, 0, 0, 0);
    expect(utcBucketLabel(monday, "week")).toBe("Wk Mar 2");
    expect(utcBucketLabel(monday, "week", true)).toBe("Week of Mar 2, 2026 (UTC)");

    const month = Date.UTC(2026, 2, 1, 0, 0, 0);
    expect(utcBucketLabel(month, "month")).toBe("Mar 2026");
    expect(utcBucketLabel(month, "month", true)).toBe("March 2026");
  });

  it("uses UTC, not local time, for late-evening UTC timestamps", () => {
    const lateUtc = Date.UTC(2026, 2, 4, 23, 30, 0);
    expect(utcBucketLabel(lateUtc, "day")).toBe("Mar 4");
    expect(utcBucketLabel(Number.NaN, "day")).toBe("—");
  });
});

describe("discord asset URLs", () => {
  it("builds custom emoji URLs with animation flag", () => {
    expect(emojiImageUrl("123456", false)).toBe(
      "https://cdn.discordapp.com/emojis/123456.webp?size=64",
    );
    expect(emojiImageUrl("123456", true)).toBe(
      "https://cdn.discordapp.com/emojis/123456.webp?size=64&animated=true",
    );
  });

  it("builds sticker URLs by format and returns null for Lottie", () => {
    expect(stickerImageUrl("9001", 1)).toBe(
      "https://media.discordapp.net/stickers/9001.png?size=80",
    );
    expect(stickerImageUrl("9001", 2)).toBe(
      "https://media.discordapp.net/stickers/9001.png?size=80",
    );
    expect(stickerImageUrl("9001", 3)).toBeNull();
    expect(stickerImageUrl("9001", 4)).toBe(
      "https://media.discordapp.net/stickers/9001.gif?size=80",
    );
  });

  it("builds avatar URLs from hashes and default indices from snowflakes", () => {
    expect(avatarUrl("555", "abc")).toBe(
      "https://cdn.discordapp.com/avatars/555/abc.webp?size=64",
    );
    expect(avatarUrl("1", null)).toBe("https://cdn.discordapp.com/embed/avatars/0.png");
    // 1n << 22n === 4194304n -> index 1
    expect(avatarUrl("4194304", null)).toBe("https://cdn.discordapp.com/embed/avatars/1.png");
    // Large snowflake stays a string in BigInt math.
    expect(avatarUrl("175928847299117063", null)).toMatch(
      /^https:\/\/cdn\.discordapp\.com\/embed\/avatars\/[0-5]\.png$/,
    );
    expect(avatarUrl("not-a-snowflake", null)).toBeNull();
  });

  it("builds guild icon URLs only when a hash exists", () => {
    expect(guildIconUrl("42", "hash")).toBe(
      "https://cdn.discordapp.com/icons/42/hash.webp?size=64",
    );
    expect(guildIconUrl("42", null)).toBeNull();
  });

  it("formats timestamps and handles null", () => {
    expect(formatDateTime(null)).toBe("—");
    expect(formatDateTime(undefined)).toBe("—");
    expect(formatDateTime(Number.NaN)).toBe("—");
    expect(formatDateTime(Date.UTC(2026, 0, 1))).not.toBe("—");
  });
});
