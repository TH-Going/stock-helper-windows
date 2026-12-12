export interface SentimentWeights {
  zt_weight: number;
  dt_weight: number;
  zb_weight: number;
  breadth_weight: number;
  height_weight: number;
}

export interface SentimentThresholds {
  freezing_max: number;
  weak_max: number;
  diverge_max: number;
  warm_max: number;
  active_max: number;
}

export interface AppSettings {
  top_n: number;
  include_region_boards: boolean;
  default_backfill_days: number;
  retry_times: number;
  batch_delay_ms: number;
  request_timeout_secs: number;
  proxy_mode: "direct" | "system" | "custom";
  custom_proxy_url: string;
  non_trading_day_policy: "anchor_latest" | "skip_non_trading";
  auto_fallback_on_ratelimit: boolean;
  auto_fetch_enabled: boolean;
  auto_fetch_time: string;
  close_to_tray: boolean;
  keep_intraday_snapshots: boolean;
  max_snapshots_per_day: number;
  intraday_auto_enabled: boolean;
  intraday_interval_mins: number;
  hot_tracking_mode: "both" | "pct_only" | "fund_only";
  theme_mode: "light" | "dark";
  table_density: "compact" | "middle";
  auto_check_update: boolean;
  update_proxy_mode: "system" | "direct" | "custom";
  update_proxy_url: string;
  sentiment_weights: SentimentWeights;
  sentiment_thresholds: SentimentThresholds;
}

export interface BoardDailyRecord {
  trade_date: string;
  sector_type: string;
  code: string;
  name: string;
  price: number | null;
  pct_change: number | null;
  main_net_inflow: number | null;
  main_net_ratio: number | null;
  turnover_amount: number | null;
  turnover_rate: number | null;
  up_count: number | null;
  down_count: number | null;
  lead_stock: string;
  lead_stock_code: string;
  lead_stock_pct: number | null;
  pct_rank: number | null;
  fund_rank: number | null;
}

export interface LimitPoolRecord {
  trade_date: string;
  pool_type: "ZT" | "DT" | "ZB" | string;
  code: string;
  name: string;
  price: number | null;
  pct_change: number | null;
  turnover_amount: number | null;
  market_cap: number | null;
  turnover_rate: number | null;
  seal_amount: number | null;
  first_limit_time: string;
  last_limit_time: string;
  open_times: number;
  continuous_days: number;
  industry: string;
  zttj: string;
}

export interface SentimentDailyRecord {
  trade_date: string;
  zt_count: number | null;
  dt_count: number | null;
  zb_count: number | null;
  zb_rate: number | null;
  max_height: number | null;
  max_height_stocks: string;
  first_board_count: number | null;
  multi_board_count: number | null;
  up_count: number | null;
  down_count: number | null;
  flat_count: number | null;
  sh_sz_amount: number | null;
  total_amount: number | null;
  sh_pct: number | null;
  sz_pct: number | null;
  bj_pct: number | null;
  sentiment_score: number | null;
  sentiment_label: string;
  is_backfill: boolean;
  updated_at: string;
}

export interface HotTrackingRecord {
  board_key: string;
  code: string;
  name: string;
  sector_type: string;
  first_date: string;
  last_date: string;
  current_streak: number;
  max_streak: number;
  total_hits: number;
  recent_5d_hits: number;
  stage: string;
  latest_pct: number | null;
  latest_net_inflow: number | null;
  is_today_hit: boolean;
  best_rank: number | null;
  resonance_hits: number;
  is_today_resonance: boolean;
  hit_sources: string;
}

export interface IntradaySnapshotRecord {
  id: number;
  trade_date: string;
  captured_at: string;
  captured_time: string;
  zt_count: number | null;
  dt_count: number | null;
  zb_count: number | null;
  zb_rate: number | null;
  max_height: number | null;
  up_count: number | null;
  down_count: number | null;
  flat_count: number | null;
  sh_sz_amount: number | null;
  total_amount: number | null;
  sh_pct: number | null;
  sz_pct: number | null;
  bj_pct: number | null;
  sentiment_score: number | null;
  sentiment_label: string;
  source_note: string;
  board_count: number;
}

export interface IntradayBoardSnapRecord {
  snapshot_id: number;
  trade_date: string;
  sector_type: string;
  code: string;
  name: string;
  pct_change: number | null;
  main_net_inflow: number | null;
  turnover_amount: number | null;
  lead_stock: string;
  pct_rank: number | null;
  fund_rank: number | null;
}

export interface SnapshotDiffRow {
  sector_type: string;
  code: string;
  name: string;
  status: "新晋上榜" | "持续在榜" | "跌出榜单" | string;
  base_pct: number | null;
  curr_pct: number | null;
  delta_pct: number | null;
  base_net: number | null;
  curr_net: number | null;
  delta_net: number | null;
  base_rank: number | null;
  curr_rank: number | null;
  rank_delta: number | null;
  lead_stock: string;
}

export interface AppLogRecord {
  id: number;
  created_at: string;
  level: string;
  module: string;
  message: string;
}

export interface StorageStats {
  data_dir: string;
  db_path: string;
  db_size_bytes: number;
  sentiment_days: number;
  board_daily_rows: number;
  limit_pool_rows: number;
  catalog_count: number;
  calendar_count: number;
  snapshot_count: number;
}

export interface AppBootstrap {
  settings: AppSettings;
  available_dates: string[];
  latest_date: string | null;
  stats: StorageStats;
  app_version: string;
  repo_url: string;
}

export interface UpdateCheckResult {
  current_version: string;
  available: boolean;
  latest_version: string | null;
  pub_date: string | null;
  notes: string | null;
  release_url: string;
  message: string;
}

export interface UpdateProgressEvent {
  stage: "checking" | "downloading" | "verifying" | "installing" | "done" | "error" | string;
  downloaded: number;
  total: number | null;
  percent: number;
  detail: string;
}

export interface LadderBucket {
  days: number;
  label: string;
  count: number;
  stocks: string[];
}

export interface IndustryStat {
  industry: string;
  count: number;
}

export interface HotStageStat {
  stage: string;
  count: number;
}

export interface DashboardData {
  current_date: string | null;
  current: SentimentDailyRecord | null;
  previous: SentimentDailyRecord | null;
  history: SentimentDailyRecord[];
  industry_boards: BoardDailyRecord[];
  concept_boards: BoardDailyRecord[];
  ladder_distribution: LadderBucket[];
  limit_industry_distribution: IndustryStat[];
  hot_stage_distribution: HotStageStat[];
  top_hot_boards: HotTrackingRecord[];
}

export interface CrawlProgressEvent {
  task_type: string;
  percent: number;
  stage: string;
  detail: string;
  done: boolean;
  error: string | null;
}

export interface CrawlSummary {
  trade_date: string;
  board_count: number;
  zt_count: number;
  dt_count: number;
  zb_count: number;
  sentiment_score: number | null;
  sentiment_label: string;
  warnings: string[];
}

export interface BackfillSummary {
  processed_days: number;
  dates: string[];
  warnings: string[];
}
