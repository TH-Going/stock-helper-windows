import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppBootstrap,
  AppLogRecord,
  AppSettings,
  BackfillSummary,
  BoardDailyRecord,
  CrawlProgressEvent,
  CrawlSummary,
  DashboardData,
  HotTrackingRecord,
  IntradayBoardSnapRecord,
  IntradaySnapshotRecord,
  LimitPoolRecord,
  SnapshotDiffRow,
  StorageStats,
  UpdateCheckResult,
  UpdateProgressEvent,
} from "../types";

export const api = {
  getAppBootstrap: () => invoke<AppBootstrap>("get_app_bootstrap"),
  crawlLatest: () => invoke<CrawlSummary>("crawl_latest"),
  backfillHistory: (days: number) => invoke<BackfillSummary>("backfill_history", { days }),
  refreshBoardCatalog: () => invoke<number>("refresh_board_catalog"),
  getDashboardData: (tradeDate?: string | null, historyDays?: number) =>
    invoke<DashboardData>("get_dashboard_data", {
      tradeDate: tradeDate ?? null,
      historyDays: historyDays ?? null,
    }),
  getBoardDaily: (tradeDate: string, sectorType?: string | null) =>
    invoke<BoardDailyRecord[]>("get_board_daily", {
      tradeDate,
      sectorType: sectorType ?? null,
    }),
  getBoardHistory: (code: string, sectorType: string, limit = 30) =>
    invoke<BoardDailyRecord[]>("get_board_history", { code, sectorType, limit }),
  getHotTracking: (sectorType?: string | null) =>
    invoke<HotTrackingRecord[]>("get_hot_tracking", {
      sectorType: sectorType ?? null,
    }),
  getLimitPool: (tradeDate: string, poolType: string) =>
    invoke<LimitPoolRecord[]>("get_limit_pool", { tradeDate, poolType }),
  getSettings: () => invoke<AppSettings>("get_settings"),
  saveSettings: (newSettings: AppSettings, recomputeHistory: boolean) =>
    invoke<AppSettings>("save_settings", { newSettings, recomputeHistory }),
  recomputeAllAnalytics: () => invoke<string>("recompute_all_analytics"),
  getLogs: (limit = 300) => invoke<AppLogRecord[]>("get_logs", { limit }),
  clearLogs: () => invoke<void>("clear_logs"),
  deleteTradeDate: (tradeDate: string) =>
    invoke<void>("delete_trade_date", { tradeDate }),
  clearAllData: () => invoke<void>("clear_all_data"),
  getStorageStats: () => invoke<StorageStats>("get_storage_stats_cmd"),
  openDataDir: () => invoke<void>("open_data_dir"),
  getIntradaySnapshots: (tradeDate: string) =>
    invoke<IntradaySnapshotRecord[]>("get_intraday_snapshots", { tradeDate }),
  getSnapshotBoards: (snapshotId: number) =>
    invoke<IntradayBoardSnapRecord[]>("get_snapshot_boards", { snapshotId }),
  compareSnapshots: (baseSnapshotId: number, currSnapshotId: number) =>
    invoke<SnapshotDiffRow[]>("compare_snapshots", { baseSnapshotId, currSnapshotId }),
  deleteIntradaySnapshot: (snapshotId: number) =>
    invoke<void>("delete_intraday_snapshot", { snapshotId }),
  clearAllSnapshots: () => invoke<void>("clear_all_snapshots"),
  hideToTray: () => invoke<void>("hide_to_tray"),
  quitApp: () => invoke<void>("quit_app"),
  checkForUpdate: (silent = false) =>
    invoke<UpdateCheckResult>("check_for_update", { silent }),
  downloadAndInstallUpdate: () => invoke<void>("download_and_install_update"),
  openReleasesPage: () => invoke<void>("open_releases_page"),
  onCrawlProgress: (cb: (event: CrawlProgressEvent) => void): Promise<UnlistenFn> =>
    listen<CrawlProgressEvent>("crawl-progress", (ev) => cb(ev.payload)),
  onDataUpdated: (cb: (tradeDate: string) => void): Promise<UnlistenFn> =>
    listen<string>("data-updated", (ev) => cb(ev.payload)),
  onUpdateProgress: (cb: (event: UpdateProgressEvent) => void): Promise<UnlistenFn> =>
    listen<UpdateProgressEvent>("update-progress", (ev) => cb(ev.payload)),
  onTriggerCheckUpdate: (cb: () => void): Promise<UnlistenFn> =>
    listen<void>("trigger-check-update", () => cb()),
};
