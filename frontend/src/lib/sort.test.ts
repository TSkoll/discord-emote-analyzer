import { describe, expect, it } from "vitest";
import {
  compareSortValues,
  defaultSortDirection,
  nextSort,
  selectSort,
} from "./sort";

describe("table sorting helpers", () => {
  it("defaults labels ascending and numeric metrics descending", () => {
    expect(defaultSortDirection("name")).toBe("asc");
    expect(defaultSortDirection("source")).toBe("asc");
    expect(defaultSortDirection("status")).toBe("asc");
    expect(defaultSortDirection("count")).toBe("desc");
    expect(defaultSortDirection("messages")).toBe("desc");
    expect(selectSort("name")).toEqual({ key: "name", dir: "asc" });
    expect(selectSort("total_actions")).toEqual({ key: "total_actions", dir: "desc" });
  });

  it("toggles direction when clicking the active column", () => {
    expect(nextSort({ key: "count", dir: "desc" }, "count")).toEqual({
      key: "count",
      dir: "asc",
    });
    expect(nextSort({ key: "count", dir: "asc" }, "count")).toEqual({
      key: "count",
      dir: "desc",
    });
  });

  it("uses the new column's default direction when switching columns", () => {
    expect(nextSort({ key: "count", dir: "asc" }, "name")).toEqual({
      key: "name",
      dir: "asc",
    });
    expect(nextSort({ key: "name", dir: "asc" }, "messages")).toEqual({
      key: "messages",
      dir: "desc",
    });
  });

  it("compares numbers and case-insensitive text in both directions", () => {
    expect(compareSortValues(2, 10, "asc")).toBeLessThan(0);
    expect(compareSortValues(2, 10, "desc")).toBeGreaterThan(0);
    expect(compareSortValues("Alice", "bob", "asc")).toBeLessThan(0);
    expect(compareSortValues("Alice", "bob", "desc")).toBeGreaterThan(0);
    expect(compareSortValues("Same", "same", "desc")).toBe(0);
  });
});
