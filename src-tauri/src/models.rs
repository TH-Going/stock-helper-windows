use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SentimentWeights {
    pub zt_weight: f64,
    pub dt_weight: f64,
    pub zb_weight: f64,
    pub breadth_weight: f64,
    pub height_weight: f64,
}

impl Default for SentimentWeights {
    fn default() -> Self {
        Self {
            zt_weight: 25.0,
            dt_weight: 20.0,
            zb_weight: 15.0,
            breadth_weight: 25.0,
            height_weight: 15.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SentimentThresholds {
    pub freezing_max: f64,
    pub weak_max: f64,
    pub diverge_max: f64,
    pub warm_max: f64,
    pub active_max: f64,
}

impl Default for SentimentThresholds {
    fn default() -> Self {
        Self {
            freezing_max: 25.0,
            weak_max: 40.0,
            diverge_max: 55.0,
            warm_max: 70.0,
            active_max: 85.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub top_n: usize,
    pub include_region_boards: bool,
    pub default_backfill_days: usize,
    pub retry_times: usize,
    pub batch_delay_ms: u64,
    pub request_timeout_secs: u64,
    /// "direct" | "system" | "custom"
    pub proxy_mode: String,
    pub custom_proxy_url: String,
    /// "anchor_latest" | "skip_non_trading"
    pub non_trading_day_policy: String,
    pub auto_fallback_on_ratelimit: bool,
    pub auto_fetch_enabled: bool,
    /// HH:MM (24h, local time)
    pub auto_fetch_time: String,
    pub close_to_tray: bool,
    pub keep_intraday_snapshots: bool,
    pub max_snapshots_per_day: usize,
    pub intraday_auto_enabled: bool,
    pub intraday_interval_mins: u64,
    /// "both" | "pct_only" | "fund_only"
    pub hot_tracking_mode: String,
    /// "light" | "dark"
    pub theme_mode: String,
    /// "compact" | "middle"
    pub table_density: String,
    pub auto_check_update: bool,
    /// "system" | "direct" | "custom"
    pub update_proxy_mode: String,
    pub update_proxy_url: String,
    pub sentiment_weights: SentimentWeights,
    pub sentiment_thresholds: SentimentThresholds,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            top_n: 10,
            include_region_boards: false,
            default_backfill_days: 15,
            retry_times: 3,
            batch_delay_ms: 300,
            request_timeout_secs: 15,
            proxy_mode: "direct".to_string(),
            custom_proxy_url: String::new(),
            non_trading_day_policy: "anchor_latest".to_string(),
            auto_fallback_on_ratelimit: true,
            auto_fetch_enabled: false,
            auto_fetch_time: "15:35".to_string(),
            close_to_tray: true,
            keep_intraday_snapshots: true,
            max_snapshots_per_day: 20,
            intraday_auto_enabled: false,
            intraday_interval_mins: 30,
            hot_tracking_mode: "both".to_string(),
            theme_mode: "light".to_string(),
            table_density: "compact".to_string(),
            auto_check_update: true,
            update_proxy_mode: "system".to_string(),
            update_proxy_url: String::new(),
            sentiment_weights: SentimentWeights::default(),
            sentiment_thresholds: SentimentThresholds::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoardCatalogItem {
    pub code: String,
    pub name: String,
    pub sector_type: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoardDailyRecord {
    pub trade_date: String,
    pub sector_type: String,
    pub code: String,
    pub name: String,
    pub price: Option<f64>,
    pub pct_change: Option<f64>,
    /// 单位：亿元
    pub main_net_inflow: Option<f64>,
    /// 单位：%
    pub main_net_ratio: Option<f64>,
    /// 单位：亿元
    pub turnover_amount: Option<f64>,
    /// 单位：%
    pub turnover_rate: Option<f64>,
    pub up_count: Option<i64>,
    pub down_count: Option<i64>,
    pub lead_stock: String,
    pub lead_stock_code: String,
    pub lead_stock_pct: Option<f64>,
    pub pct_rank: Option<i64>,
    pub fund_rank: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LimitPoolRecord {
    pub trade_date: String,
    /// "ZT" | "DT" | "ZB"
    pub pool_type: String,
    pub code: String,
    pub name: String,
    pub price: Option<f64>,
    pub pct_change: Option<f64>,
    /// 亿元
    pub turnover_amount: Option<f64>,
    /// 亿元
    pub market_cap: Option<f64>,
    /// %
    pub turnover_rate: Option<f64>,
    /// 封板资金（亿元）
    pub seal_amount: Option<f64>,
    pub first_limit_time: String,
    pub last_limit_time: String,
    pub open_times: i64,
    pub continuous_days: i64,
    pub industry: String,
    pub zttj: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SentimentDailyRecord {
    pub trade_date: String,
    pub zt_count: Option<i64>,
    pub dt_count: Option<i64>,
    pub zb_count: Option<i64>,
    /// 0.0 - 1.0
    pub zb_rate: Option<f64>,
    pub max_height: Option<i64>,
    pub max_height_stocks: String,
    pub first_board_count: Option<i64>,
    pub multi_board_count: Option<i64>,
    pub up_count: Option<i64>,
    pub down_count: Option<i64>,
    pub flat_count: Option<i64>,
    /// 两市成交额（亿元）
    pub sh_sz_amount: Option<f64>,
    /// 全A成交额（亿元）
    pub total_amount: Option<f64>,
    pub sh_pct: Option<f64>,
    pub sz_pct: Option<f64>,
    pub bj_pct: Option<f64>,
    pub sentiment_score: Option<f64>,
    pub sentiment_label: String,
    pub is_backfill: bool,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotTrackingRecord {
    pub board_key: String,
    pub code: String,
    pub name: String,
    pub sector_type: String,
    pub first_date: String,
    pub last_date: String,
    pub current_streak: i64,
    pub max_streak: i64,
    pub total_hits: i64,
    pub recent_5d_hits: i64,
    pub stage: String,
    pub latest_pct: Option<f64>,
    pub latest_net_inflow: Option<f64>,
    pub is_today_hit: bool,
    pub best_rank: Option<i64>,
    pub resonance_hits: i64,
    pub is_today_resonance: bool,
    pub hit_sources: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntradaySnapshotRecord {
    pub id: i64,
    pub trade_date: String,
    pub captured_at: String,
    pub captured_time: String,
    pub zt_count: Option<i64>,
    pub dt_count: Option<i64>,
    pub zb_count: Option<i64>,
    pub zb_rate: Option<f64>,
    pub max_height: Option<i64>,
    pub up_count: Option<i64>,
    pub down_count: Option<i64>,
    pub flat_count: Option<i64>,
    pub sh_sz_amount: Option<f64>,
    pub total_amount: Option<f64>,
    pub sh_pct: Option<f64>,
    pub sz_pct: Option<f64>,
    pub bj_pct: Option<f64>,
    pub sentiment_score: Option<f64>,
    pub sentiment_label: String,
    pub source_note: String,
    pub board_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntradayBoardSnapRecord {
    pub snapshot_id: i64,
    pub trade_date: String,
    pub sector_type: String,
    pub code: String,
    pub name: String,
    pub pct_change: Option<f64>,
    pub main_net_inflow: Option<f64>,
    pub turnover_amount: Option<f64>,
    pub lead_stock: String,
    pub pct_rank: Option<i64>,
    pub fund_rank: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotDiffRow {
    pub sector_type: String,
    pub code: String,
    pub name: String,
    /// "新晋上榜" | "持续在榜" | "跌出榜单"
    pub status: String,
    pub base_pct: Option<f64>,
    pub curr_pct: Option<f64>,
    pub delta_pct: Option<f64>,
    pub base_net: Option<f64>,
    pub curr_net: Option<f64>,
    pub delta_net: Option<f64>,
    pub base_rank: Option<i64>,
    pub curr_rank: Option<i64>,
    pub rank_delta: Option<i64>,
    pub lead_stock: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppLogRecord {
    pub id: i64,
    pub created_at: String,
    pub level: String,
    pub module: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageStats {
    pub data_dir: String,
    pub db_path: String,
    pub db_size_bytes: u64,
    pub sentiment_days: i64,
    pub board_daily_rows: i64,
    pub limit_pool_rows: i64,
    pub catalog_count: i64,
    pub calendar_count: i64,
    pub snapshot_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppBootstrap {
    pub settings: AppSettings,
    pub available_dates: Vec<String>,
    pub latest_date: Option<String>,
    pub stats: StorageStats,
    pub app_version: String,
    pub repo_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LadderBucket {
    pub days: i64,
    pub label: String,
    pub count: i64,
    pub stocks: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndustryStat {
    pub industry: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotStageStat {
    pub stage: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardData {
    pub current_date: Option<String>,
    pub current: Option<SentimentDailyRecord>,
    pub previous: Option<SentimentDailyRecord>,
    pub history: Vec<SentimentDailyRecord>,
    pub industry_boards: Vec<BoardDailyRecord>,
    pub concept_boards: Vec<BoardDailyRecord>,
    pub ladder_distribution: Vec<LadderBucket>,
    pub limit_industry_distribution: Vec<IndustryStat>,
    pub hot_stage_distribution: Vec<HotStageStat>,
    pub top_hot_boards: Vec<HotTrackingRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrawlProgressEvent {
    pub task_type: String,
    pub percent: u8,
    pub stage: String,
    pub detail: String,
    pub done: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrawlSummary {
    pub trade_date: String,
    pub board_count: usize,
    pub zt_count: usize,
    pub dt_count: usize,
    pub zb_count: usize,
    pub sentiment_score: Option<f64>,
    pub sentiment_label: String,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackfillSummary {
    pub processed_days: usize,
    pub dates: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub available: bool,
    pub latest_version: Option<String>,
    pub pub_date: Option<String>,
    pub notes: Option<String>,
    pub release_url: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateProgressEvent {
    /// "checking" | "downloading" | "verifying" | "installing" | "done" | "error"
    pub stage: String,
    pub downloaded: u64,
    pub total: Option<u64>,
    pub percent: u8,
    pub detail: String,
}
