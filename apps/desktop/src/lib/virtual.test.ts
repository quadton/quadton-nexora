import { describe, expect, it } from "vitest";
import { columnsForWidth, computeVirtualGrid } from "./virtual";

describe("columnsForWidth", () => {
  it("fits as many minimum-width columns as possible", () => {
    expect(columnsForWidth(0)).toBe(1);
    expect(columnsForWidth(100)).toBe(1);
    expect(columnsForWidth(414, 196, 18)).toBe(2);
    expect(columnsForWidth(1122, 196, 18)).toBe(5);
    expect(columnsForWidth(1122, 240, 18)).toBe(4);
  });
});

describe("computeVirtualGrid", () => {
  const base = { itemCount: 1000, columns: 5, rowHeight: 380, rowGap: 18, scrollTop: 0, viewportHeight: 600, overscanRows: 2 };

  it("returns an empty window for no items", () => {
    expect(computeVirtualGrid({ ...base, itemCount: 0 })).toEqual({ startRow: 0, endRow: 0, startIndex: 0, endIndex: 0, totalHeight: 0, offsetTop: 0 });
  });

  it("computes total height from rows, not items", () => {
    const result = computeVirtualGrid({ ...base, scrollTop: 0 });
    expect(result.totalHeight).toBe(200 * (380 + 18) - 18);
    expect(result.startRow).toBe(0);
    expect(result.endRow).toBe(5); // ceil(600 / 398) + 1 visible + 2 overscan
    expect(result.startIndex).toBe(0);
    expect(result.endIndex).toBe(25);
    expect(result.offsetTop).toBe(0);
  });

  it("moves the window and offset as the user scrolls", () => {
    const result = computeVirtualGrid({ ...base, scrollTop: 3980, viewportHeight: 796 });
    expect(result.startRow).toBe(8); // floor(3980 / 398) = 10, minus overscan 2
    expect(result.offsetTop).toBe(8 * 398);
    expect(result.startIndex).toBe(40);
    expect(result.endIndex).toBe(result.endRow * 5);
    expect(result.endIndex - result.startIndex).toBeLessThan(1000);
  });

  it("clamps at the end of the list and tolerates bad input", () => {
    const end = computeVirtualGrid({ ...base, scrollTop: 999_999, viewportHeight: 600 });
    expect(end.endRow).toBe(200);
    expect(end.endIndex).toBe(1000);
    expect(end.startRow).toBe(197);
    expect(end.startIndex).toBe(985);
    const odd = computeVirtualGrid({ ...base, itemCount: 3, columns: 0, scrollTop: -50, viewportHeight: 0 });
    expect(odd.endIndex).toBe(3);
    expect(odd.startIndex).toBe(0);
  });

  it("limits rendering to a small window for a very large library", () => {
    const large = computeVirtualGrid({ ...base, itemCount: 50_000, scrollTop: 400_000, viewportHeight: 900, overscanRows: 1 });
    expect(large.endIndex - large.startIndex).toBe(30); // 6 rows of 5, independent of library size
    expect(large.totalHeight).toBe(10_000 * 398 - 18);
  });
});
