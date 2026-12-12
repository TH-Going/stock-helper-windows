export const UP_COLOR = "#e11d48";
export const DOWN_COLOR = "#16a34a";
export const FLAT_COLOR = "#64748b";

export function getPctColor(val: number | null | undefined, isDark = false): string {
  if (val === null || val === undefined || Number.isNaN(val)) {
    return isDark ? "#94a3b8" : "#64748b";
  }
  if (val > 0) return isDark ? "#fb7185" : "#cf1322";
  if (val < 0) return isDark ? "#4ade80" : "#15803d";
  return isDark ? "#94a3b8" : "#64748b";
}

export function fmtPct(val: number | null | undefined, withSign = true): string {
  if (val === null || val === undefined || Number.isNaN(val)) return "-";
  const sign = withSign && val > 0 ? "+" : "";
  return `${sign}${val.toFixed(2)}%`;
}

export function fmtAmountYi(val: number | null | undefined, withSign = false): string {
  if (val === null || val === undefined || Number.isNaN(val)) return "-";
  const sign = withSign && val > 0 ? "+" : "";
  if (Math.abs(val) >= 10000) {
    return `${sign}${(val / 10000).toFixed(2)}万亿`;
  }
  return `${sign}${val.toFixed(2)}亿`;
}

export function fmtNum(val: number | null | undefined, digits = 2): string {
  if (val === null || val === undefined || Number.isNaN(val)) return "-";
  return val.toFixed(digits);
}

export function fmtBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function getSentimentTagColor(label: string): string {
  switch (label) {
    case "冰点":
      return "cyan";
    case "偏弱/退潮":
      return "green";
    case "分歧":
      return "default";
    case "修复/回暖":
      return "gold";
    case "活跃":
      return "orange";
    case "亢奋/高潮":
      return "red";
    default:
      return "default";
  }
}

export function getSentimentAccentColor(label: string): string {
  switch (label) {
    case "冰点":
      return "#0891b2";
    case "偏弱/退潮":
      return "#16a34a";
    case "分歧":
      return "#64748b";
    case "修复/回暖":
      return "#d97706";
    case "活跃":
      return "#ea580c";
    case "亢奋/高潮":
      return "#dc2626";
    default:
      return "#64748b";
  }
}

export function getStageTagColor(stage: string): string {
  switch (stage) {
    case "主线候选":
      return "red";
    case "强化":
      return "orange";
    case "异动/启动":
      return "gold";
    case "休整/断榜":
      return "default";
    default:
      return "default";
  }
}
