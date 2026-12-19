export interface VirtualGridOptions {
  itemCount: number;
  columns: number;
  rowHeight: number;
  rowGap: number;
  scrollTop: number;
  viewportHeight: number;
  overscanRows?: number;
}

export interface VirtualGridWindow {
  startRow: number;
  endRow: number;
  startIndex: number;
  endIndex: number;
  totalHeight: number;
  /** Y offset of the first rendered row inside the scroll content. */
  offsetTop: number;
}

export function columnsForWidth(width: number, minCardWidth = 196, gap = 18): number {
  if (width <= 0) return 1;
  return Math.max(1, Math.floor((width + gap) / (minCardWidth + gap)));
}

/**
 * Fixed-row virtualization for the library grid. Only rows that intersect the viewport (plus a
 * small overscan) are rendered, so a 5,000-game library keeps the same DOM size as a 50-game one.
 */
export function computeVirtualGrid(options: VirtualGridOptions): VirtualGridWindow {
  const { itemCount, columns, rowHeight, rowGap, scrollTop, viewportHeight } = options;
  const overscan = options.overscanRows ?? 2;
  const safeColumns = Math.max(1, Math.floor(columns));
  const totalRows = Math.ceil(itemCount / safeColumns);
  const stride = rowHeight + rowGap;
  const totalHeight = totalRows === 0 ? 0 : totalRows * stride - rowGap;
  if (totalRows === 0) {
    return { startRow: 0, endRow: 0, startIndex: 0, endIndex: 0, totalHeight: 0, offsetTop: 0 };
  }
  const firstVisible = Math.min(totalRows - 1, Math.floor(Math.max(0, scrollTop) / stride));
  const visibleRows = Math.ceil(Math.max(0, viewportHeight) / stride) + 1;
  const startRow = Math.max(0, firstVisible - overscan);
  const endRow = Math.min(totalRows, firstVisible + visibleRows + overscan);
  return {
    startRow,
    endRow,
    startIndex: startRow * safeColumns,
    endIndex: Math.min(itemCount, endRow * safeColumns),
    totalHeight,
    offsetTop: startRow * stride,
  };
}
