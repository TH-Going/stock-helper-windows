use crate::db;
use crate::models::{
    AppSettings, BoardDailyRecord, HotStageStat, HotTrackingRecord, IndustryStat,
    IntradayBoardSnapRecord, LadderBucket, LimitPoolRecord, SentimentThresholds, SentimentWeights,
    SnapshotDiffRow,
};
use anyhow::Result;
use rusqlite::Connection;
use std::collections::{BTreeMap, HashMap, HashSet};

/// 归一化 0~100 情绪分计算，缺省因子自动按有效权重重归一化，全缺失返回 None
pub fn compute_sentiment_score(
    zt_count: Option<i64>,
    dt_count: Option<i64>,
    zb_rate: Option<f64>,
    up_count: Option<i64>,
    down_count: Option<i64>,
    max_height: Option<i64>,
    weights: &SentimentWeights,
    thresholds: &SentimentThresholds,
) -> (Option<f64>, String) {
    let mut weighted_sum = 0.0_f64;
    let mut total_weight = 0.0_f64;

    if let Some(zt) = zt_count {
        if weights.zt_weight > 0.0 {
            let sub = ((zt as f64) / 100.0).clamp(0.0, 1.0) * 100.0;
            weighted_sum += sub * weights.zt_weight;
            total_weight += weights.zt_weight;
        }
    }

    if let Some(dt) = dt_count {
        if weights.dt_weight > 0.0 {
            let sub = (1.0 - ((dt as f64) / 40.0).clamp(0.0, 1.0)) * 100.0;
            weighted_sum += sub * weights.dt_weight;
            total_weight += weights.dt_weight;
        }
    }

    if let Some(rate) = zb_rate {
        if weights.zb_weight > 0.0 {
            let sub = (1.0 - (rate / 0.5).clamp(0.0, 1.0)) * 100.0;
            weighted_sum += sub * weights.zb_weight;
            total_weight += weights.zb_weight;
        }
    }

    if let (Some(up), Some(down)) = (up_count, down_count) {
        if weights.breadth_weight > 0.0 && (up + down) > 0 {
            let ratio = (up as f64) / ((up + down) as f64);
            let sub = ratio.clamp(0.0, 1.0) * 100.0;
            weighted_sum += sub * weights.breadth_weight;
            total_weight += weights.breadth_weight;
        }
    }

    if let Some(height) = max_height {
        if weights.height_weight > 0.0 {
            let effective = height.saturating_sub(1) as f64;
            let sub = (effective / 6.0).clamp(0.0, 1.0) * 100.0;
            weighted_sum += sub * weights.height_weight;
            total_weight += weights.height_weight;
        }
    }

    if total_weight <= 0.0 {
        return (None, "数据缺失".to_string());
    }

    let score = ((weighted_sum / total_weight).clamp(0.0, 100.0) * 10.0).round() / 10.0;
    let label = classify_sentiment_label(score, thresholds);
    (Some(score), label)
}

pub fn classify_sentiment_label(score: f64, t: &SentimentThresholds) -> String {
    if score < t.freezing_max {
        "冰点".to_string()
    } else if score < t.weak_max {
        "偏弱/退潮".to_string()
    } else if score < t.diverge_max {
        "分歧".to_string()
    } else if score < t.warm_max {
        "修复/回暖".to_string()
    } else if score < t.active_max {
        "活跃".to_string()
    } else {
        "亢奋/高潮".to_string()
    }
}

/// 按当前设置重算数据库内所有历史情绪分数与标签
pub fn recompute_all_sentiments(conn: &mut Connection, settings: &AppSettings) -> Result<usize> {
    let mut list = db::list_sentiments(conn)?;
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let tx = conn.transaction()?;
    let mut updated = 0usize;
    {
        let mut stmt = tx.prepare(
            "UPDATE sentiment_daily SET sentiment_score = ?1, sentiment_label = ?2, updated_at = ?3 WHERE trade_date = ?4",
        )?;
        for rec in &mut list {
            let (score, label) = compute_sentiment_score(
                rec.zt_count,
                rec.dt_count,
                rec.zb_rate,
                rec.up_count,
                rec.down_count,
                rec.max_height,
                &settings.sentiment_weights,
                &settings.sentiment_thresholds,
            );
            stmt.execute(rusqlite::params![score, label, now, rec.trade_date])?;
            updated += 1;
        }
    }
    tx.commit()?;
    Ok(updated)
}

/// 基于已采交易日序列与 board_daily（支持涨幅榜+资金流入榜双榜共振及最佳排名），幂等全量重算热点追踪表
pub fn recompute_hot_tracking(conn: &mut Connection, top_n: usize, mode: &str) -> Result<usize> {
    let top_n = top_n.max(1);
    let include_pct = mode != "fund_only";
    let include_fund = mode != "pct_only";

    let board_dates: Vec<String> = {
        let mut stmt =
            conn.prepare("SELECT DISTINCT trade_date FROM board_daily ORDER BY trade_date ASC")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        out
    };

    if board_dates.is_empty() {
        db::replace_hot_tracking(conn, &[])?;
        return Ok(0);
    }

    let cal_dates = db::get_trade_calendar(conn)?;
    let cal_index: HashMap<String, usize> = cal_dates
        .iter()
        .enumerate()
        .map(|(i, d)| (d.clone(), i))
        .collect();

    let is_consecutive_trading_day =
        |prev_date: &str, curr_date: &str, prev_bd_idx: usize, curr_bd_idx: usize| -> bool {
            if let (Some(&ci1), Some(&ci2)) = (cal_index.get(prev_date), cal_index.get(curr_date)) {
                ci2 == ci1 + 1
            } else {
                curr_bd_idx == prev_bd_idx + 1
            }
        };

    let latest_board_date = board_dates.last().unwrap().clone();
    let recent_5_start_idx = board_dates.len().saturating_sub(5);
    let recent_5_set: HashSet<String> = board_dates[recent_5_start_idx..].iter().cloned().collect();

    struct DayHit<'a> {
        rec: &'a BoardDailyRecord,
        pct_top_rank: Option<i64>,
        fund_top_rank: Option<i64>,
    }

    struct TrackAcc {
        board_key: String,
        code: String,
        name: String,
        sector_type: String,
        first_date: String,
        last_date: String,
        last_bd_idx: usize,
        current_streak: i64,
        max_streak: i64,
        total_hits: i64,
        recent_5d_hits: i64,
        latest_pct: Option<f64>,
        latest_net_inflow: Option<f64>,
        is_today_hit: bool,
        best_rank: Option<i64>,
        resonance_hits: i64,
        is_today_resonance: bool,
        hit_sources: String,
    }

    let mut acc_map: HashMap<String, TrackAcc> = HashMap::new();

    for (bd_idx, date) in board_dates.iter().enumerate() {
        let day_rows = db::get_board_daily(conn, date, None)?;
        let in_recent_5 = recent_5_set.contains(date);
        let is_latest = date == &latest_board_date;

        for st in ["行业", "概念"] {
            let mut hit_map: HashMap<String, DayHit> = HashMap::new();

            if include_pct {
                let mut pct_list: Vec<&BoardDailyRecord> = day_rows
                    .iter()
                    .filter(|r| r.sector_type == st && r.pct_change.is_some())
                    .collect();
                pct_list.sort_by(|a, b| {
                    b.pct_change
                        .unwrap_or(-999.0)
                        .partial_cmp(&a.pct_change.unwrap_or(-999.0))
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                for (idx, rec) in pct_list.into_iter().take(top_n).enumerate() {
                    let rank = (idx + 1) as i64;
                    hit_map
                        .entry(rec.code.clone())
                        .and_modify(|h| h.pct_top_rank = Some(rank))
                        .or_insert(DayHit {
                            rec,
                            pct_top_rank: Some(rank),
                            fund_top_rank: None,
                        });
                }
            }

            if include_fund {
                let mut fund_list: Vec<&BoardDailyRecord> = day_rows
                    .iter()
                    .filter(|r| r.sector_type == st && r.main_net_inflow.is_some())
                    .collect();
                fund_list.sort_by(|a, b| {
                    b.main_net_inflow
                        .unwrap_or(-999999.0)
                        .partial_cmp(&a.main_net_inflow.unwrap_or(-999999.0))
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                for (idx, rec) in fund_list.into_iter().take(top_n).enumerate() {
                    let rank = (idx + 1) as i64;
                    hit_map
                        .entry(rec.code.clone())
                        .and_modify(|h| h.fund_top_rank = Some(rank))
                        .or_insert(DayHit {
                            rec,
                            pct_top_rank: None,
                            fund_top_rank: Some(rank),
                        });
                }
            }

            for hit in hit_map.into_values() {
                let rec = hit.rec;
                let key = format!("{}|{}", rec.sector_type, rec.code);
                let is_resonance = hit.pct_top_rank.is_some() && hit.fund_top_rank.is_some();
                let day_best_rank = match (hit.pct_top_rank, hit.fund_top_rank) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (Some(a), None) => Some(a),
                    (None, Some(b)) => Some(b),
                    (None, None) => None,
                };
                let source_label = match (hit.pct_top_rank, hit.fund_top_rank) {
                    (Some(_), Some(_)) => "双榜共振".to_string(),
                    (Some(_), None) => "涨幅榜".to_string(),
                    (None, Some(_)) => "资金流入榜".to_string(),
                    (None, None) => String::new(),
                };

                if let Some(acc) = acc_map.get_mut(&key) {
                    let consecutive = is_consecutive_trading_day(
                        &acc.last_date,
                        date,
                        acc.last_bd_idx,
                        bd_idx,
                    );
                    if consecutive {
                        acc.current_streak += 1;
                    } else {
                        acc.current_streak = 1;
                    }
                    if acc.current_streak > acc.max_streak {
                        acc.max_streak = acc.current_streak;
                    }
                    acc.name = rec.name.clone();
                    acc.last_date = date.clone();
                    acc.last_bd_idx = bd_idx;
                    acc.total_hits += 1;
                    if in_recent_5 {
                        acc.recent_5d_hits += 1;
                    }
                    if is_resonance {
                        acc.resonance_hits += 1;
                    }
                    acc.best_rank = match (acc.best_rank, day_best_rank) {
                        (Some(prev), Some(curr)) => Some(prev.min(curr)),
                        (None, Some(curr)) => Some(curr),
                        (Some(prev), None) => Some(prev),
                        (None, None) => None,
                    };
                    acc.latest_pct = rec.pct_change;
                    acc.latest_net_inflow = rec.main_net_inflow;
                    if is_latest {
                        acc.is_today_hit = true;
                        acc.is_today_resonance = is_resonance;
                        acc.hit_sources = source_label;
                    }
                } else {
                    acc_map.insert(
                        key.clone(),
                        TrackAcc {
                            board_key: key,
                            code: rec.code.clone(),
                            name: rec.name.clone(),
                            sector_type: rec.sector_type.clone(),
                            first_date: date.clone(),
                            last_date: date.clone(),
                            last_bd_idx: bd_idx,
                            current_streak: 1,
                            max_streak: 1,
                            total_hits: 1,
                            recent_5d_hits: if in_recent_5 { 1 } else { 0 },
                            latest_pct: rec.pct_change,
                            latest_net_inflow: rec.main_net_inflow,
                            is_today_hit: is_latest,
                            best_rank: day_best_rank,
                            resonance_hits: if is_resonance { 1 } else { 0 },
                            is_today_resonance: is_latest && is_resonance,
                            hit_sources: if is_latest { source_label } else { String::new() },
                        },
                    );
                }
            }
        }
    }

    let latest_all_boards = db::get_board_daily(conn, &latest_board_date, None)?;
    let latest_map: HashMap<String, &BoardDailyRecord> = latest_all_boards
        .iter()
        .map(|r| (format!("{}|{}", r.sector_type, r.code), r))
        .collect();

    let mut out: Vec<HotTrackingRecord> = acc_map
        .into_values()
        .map(|mut acc| {
            if !acc.is_today_hit {
                acc.current_streak = 0;
                acc.is_today_resonance = false;
                acc.hit_sources = String::new();
                if let Some(latest_rec) = latest_map.get(&acc.board_key) {
                    acc.latest_pct = latest_rec.pct_change;
                    acc.latest_net_inflow = latest_rec.main_net_inflow;
                }
            }
            let stage = if !acc.is_today_hit {
                "休整/断榜".to_string()
            } else if acc.current_streak >= 3 || (acc.is_today_resonance && acc.current_streak >= 2) {
                "主线候选".to_string()
            } else if acc.current_streak == 2 || acc.is_today_resonance {
                "强化".to_string()
            } else {
                "异动/启动".to_string()
            };

            HotTrackingRecord {
                board_key: acc.board_key,
                code: acc.code,
                name: acc.name,
                sector_type: acc.sector_type,
                first_date: acc.first_date,
                last_date: acc.last_date,
                current_streak: acc.current_streak,
                max_streak: acc.max_streak,
                total_hits: acc.total_hits,
                recent_5d_hits: acc.recent_5d_hits,
                stage,
                latest_pct: acc.latest_pct,
                latest_net_inflow: acc.latest_net_inflow,
                is_today_hit: acc.is_today_hit,
                best_rank: acc.best_rank,
                resonance_hits: acc.resonance_hits,
                is_today_resonance: acc.is_today_resonance,
                hit_sources: acc.hit_sources,
            }
        })
        .collect();

    out.sort_by(|a, b| {
        b.is_today_hit
            .cmp(&a.is_today_hit)
            .then_with(|| b.is_today_resonance.cmp(&a.is_today_resonance))
            .then_with(|| b.current_streak.cmp(&a.current_streak))
            .then_with(|| a.best_rank.unwrap_or(999).cmp(&b.best_rank.unwrap_or(999)))
            .then_with(|| b.recent_5d_hits.cmp(&a.recent_5d_hits))
            .then_with(|| b.total_hits.cmp(&a.total_hits))
            .then_with(|| b.last_date.cmp(&a.last_date))
    });

    let count = out.len();
    db::replace_hot_tracking(conn, &out)?;
    Ok(count)
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// 对比同一交易日两个时间点的板块快照，产出异动增减与排名变化
pub fn compare_intraday_snapshots(
    base_boards: &[IntradayBoardSnapRecord],
    curr_boards: &[IntradayBoardSnapRecord],
) -> Vec<SnapshotDiffRow> {
    let base_map: HashMap<(String, String), &IntradayBoardSnapRecord> = base_boards
        .iter()
        .map(|b| ((b.sector_type.clone(), b.code.clone()), b))
        .collect();
    let curr_map: HashMap<(String, String), &IntradayBoardSnapRecord> = curr_boards
        .iter()
        .map(|b| ((b.sector_type.clone(), b.code.clone()), b))
        .collect();

    let mut all_keys: HashSet<(String, String)> = HashSet::new();
    for k in base_map.keys() {
        all_keys.insert(k.clone());
    }
    for k in curr_map.keys() {
        all_keys.insert(k.clone());
    }

    let best_of = |r: &IntradayBoardSnapRecord| -> Option<i64> {
        match (r.pct_rank, r.fund_rank) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        }
    };

    let mut rows: Vec<SnapshotDiffRow> = Vec::with_capacity(all_keys.len());
    for key in all_keys {
        let base = base_map.get(&key).copied();
        let curr = curr_map.get(&key).copied();
        let status = match (base, curr) {
            (None, Some(_)) => "新晋上榜",
            (Some(_), Some(_)) => "持续在榜",
            (Some(_), None) => "跌出榜单",
            (None, None) => continue,
        }
        .to_string();

        let ref_item = curr.or(base).unwrap();
        let base_pct = base.and_then(|b| b.pct_change);
        let curr_pct = curr.and_then(|c| c.pct_change);
        let delta_pct = match (base_pct, curr_pct) {
            (Some(b), Some(c)) => Some(round2(c - b)),
            _ => None,
        };

        let base_net = base.and_then(|b| b.main_net_inflow);
        let curr_net = curr.and_then(|c| c.main_net_inflow);
        let delta_net = match (base_net, curr_net) {
            (Some(b), Some(c)) => Some(round2(c - b)),
            _ => None,
        };

        let base_rank = base.and_then(best_of);
        let curr_rank = curr.and_then(best_of);
        let rank_delta = match (base_rank, curr_rank) {
            (Some(b), Some(c)) => Some(b - c),
            _ => None,
        };

        rows.push(SnapshotDiffRow {
            sector_type: ref_item.sector_type.clone(),
            code: ref_item.code.clone(),
            name: ref_item.name.clone(),
            status,
            base_pct,
            curr_pct,
            delta_pct,
            base_net,
            curr_net,
            delta_net,
            base_rank,
            curr_rank,
            rank_delta,
            lead_stock: ref_item.lead_stock.clone(),
        });
    }

    let status_weight = |s: &str| -> u8 {
        match s {
            "新晋上榜" => 0,
            "持续在榜" => 1,
            _ => 2,
        }
    };

    rows.sort_by(|a, b| {
        status_weight(&a.status)
            .cmp(&status_weight(&b.status))
            .then_with(|| {
                b.delta_pct
                    .unwrap_or(-999.0)
                    .partial_cmp(&a.delta_pct.unwrap_or(-999.0))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| a.curr_rank.unwrap_or(999).cmp(&b.curr_rank.unwrap_or(999)))
    });

    rows
}

pub fn summarize_zt_ladder(
    zt_pool: &[LimitPoolRecord],
) -> (Vec<LadderBucket>, Vec<IndustryStat>, i64, String, i64, i64) {
    let mut ladder_map: BTreeMap<i64, Vec<String>> = BTreeMap::new();
    let mut ind_map: HashMap<String, i64> = HashMap::new();
    let mut max_height = 0_i64;
    let mut first_board = 0_i64;
    let mut multi_board = 0_i64;

    for rec in zt_pool {
        let days = rec.continuous_days.max(1);
        if days == 1 {
            first_board += 1;
        } else {
            multi_board += 1;
        }
        if days > max_height {
            max_height = days;
        }
        ladder_map.entry(days).or_default().push(rec.name.clone());
        let ind = if rec.industry.trim().is_empty() {
            "其他".to_string()
        } else {
            rec.industry.trim().to_string()
        };
        *ind_map.entry(ind).or_insert(0) += 1;
    }

    let max_height_stocks = if max_height > 0 {
        ladder_map
            .get(&max_height)
            .map(|v| v.iter().take(4).cloned().collect::<Vec<_>>().join("、"))
            .unwrap_or_default()
    } else {
        String::new()
    };

    let ladder_buckets = ladder_map
        .into_iter()
        .map(|(days, stocks)| LadderBucket {
            days,
            label: if days == 1 {
                "首板".to_string()
            } else {
                format!("{}连板", days)
            },
            count: stocks.len() as i64,
            stocks,
        })
        .collect();

    let mut industries: Vec<IndustryStat> = ind_map
        .into_iter()
        .map(|(industry, count)| IndustryStat { industry, count })
        .collect();
    industries.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.industry.cmp(&b.industry)));
    industries.truncate(12);

    (
        ladder_buckets,
        industries,
        max_height,
        max_height_stocks,
        first_board,
        multi_board,
    )
}

pub fn summarize_hot_stages(hot_list: &[HotTrackingRecord]) -> Vec<HotStageStat> {
    let order = ["主线候选", "强化", "异动/启动", "休整/断榜"];
    let mut counts: HashMap<String, i64> = HashMap::new();
    for item in hot_list {
        *counts.entry(item.stage.clone()).or_insert(0) += 1;
    }
    order
        .iter()
        .filter_map(|stage| {
            counts.get(*stage).map(|&c| HotStageStat {
                stage: (*stage).to_string(),
                count: c,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    #[test]
    fn test_sentiment_score_full_range_and_missing() {
        let w = SentimentWeights::default();
        let t = SentimentThresholds::default();

        let (s_high, l_high) =
            compute_sentiment_score(Some(120), Some(0), Some(0.0), Some(4800), Some(200), Some(8), &w, &t);
        assert!(s_high.unwrap() >= 95.0);
        assert_eq!(l_high, "亢奋/高潮");

        let (s_low, l_low) =
            compute_sentiment_score(Some(0), Some(60), Some(0.6), Some(0), Some(5000), Some(1), &w, &t);
        assert_eq!(s_low, Some(0.0));
        assert_eq!(l_low, "冰点");

        let (s_part, _) =
            compute_sentiment_score(Some(100), Some(0), Some(0.0), None, None, Some(7), &w, &t);
        assert_eq!(s_part, Some(100.0));

        let (s_none, l_none) = compute_sentiment_score(None, None, None, None, None, None, &w, &t);
        assert!(s_none.is_none());
        assert_eq!(l_none, "数据缺失");
    }

    #[test]
    fn test_hot_tracking_resonance_best_rank_and_idempotency() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "
            CREATE TABLE trade_calendar (trade_date TEXT PRIMARY KEY);
            CREATE TABLE board_daily (
                trade_date TEXT NOT NULL,
                sector_type TEXT NOT NULL,
                code TEXT NOT NULL,
                name TEXT NOT NULL,
                price REAL,
                pct_change REAL,
                main_net_inflow REAL,
                main_net_ratio REAL,
                turnover_amount REAL,
                turnover_rate REAL,
                up_count INTEGER,
                down_count INTEGER,
                lead_stock TEXT NOT NULL DEFAULT '',
                lead_stock_code TEXT NOT NULL DEFAULT '',
                lead_stock_pct REAL,
                pct_rank INTEGER,
                fund_rank INTEGER,
                PRIMARY KEY (trade_date, sector_type, code)
            );
            CREATE TABLE hot_tracking (
                board_key TEXT PRIMARY KEY,
                code TEXT NOT NULL,
                name TEXT NOT NULL,
                sector_type TEXT NOT NULL,
                first_date TEXT NOT NULL,
                last_date TEXT NOT NULL,
                current_streak INTEGER NOT NULL,
                max_streak INTEGER NOT NULL,
                total_hits INTEGER NOT NULL,
                recent_5d_hits INTEGER NOT NULL,
                stage TEXT NOT NULL,
                latest_pct REAL,
                latest_net_inflow REAL,
                is_today_hit INTEGER NOT NULL,
                best_rank INTEGER,
                resonance_hits INTEGER NOT NULL DEFAULT 0,
                is_today_resonance INTEGER NOT NULL DEFAULT 0,
                hit_sources TEXT NOT NULL DEFAULT ''
            );
            ",
        )
        .unwrap();

        db::save_trade_calendar(
            &mut conn,
            &[
                "2026-12-04".into(),
                "2026-12-07".into(),
                "2026-12-08".into(),
            ],
        )
        .unwrap();

        let mk = |d: &str, code: &str, name: &str, pct: f64, net: f64| BoardDailyRecord {
            trade_date: d.into(),
            sector_type: "行业".into(),
            code: code.into(),
            name: name.into(),
            price: None,
            pct_change: Some(pct),
            main_net_inflow: Some(net),
            main_net_ratio: None,
            turnover_amount: Some(100.0),
            turnover_rate: None,
            up_count: None,
            down_count: None,
            lead_stock: String::new(),
            lead_stock_code: String::new(),
            lead_stock_pct: None,
            pct_rank: None,
            fund_rank: None,
        };

        // Day1 (top_n=1): A涨幅第1 & 资金第1 -> 双榜共振
        db::replace_board_daily_for_date(
            &mut conn,
            "2026-12-04",
            &[
                mk("2026-12-04", "BK01", "板块A", 4.0, 10.0),
                mk("2026-12-04", "BK02", "板块B", 1.0, 2.0),
            ],
        )
        .unwrap();
        // Day2 (top_n=1): A涨幅第1(净流出), C资金第1(涨幅小)
        db::replace_board_daily_for_date(
            &mut conn,
            "2026-12-07",
            &[
                mk("2026-12-07", "BK01", "板块A", 3.5, -1.0),
                mk("2026-12-07", "BK03", "板块C", 0.5, 12.0),
            ],
        )
        .unwrap();
        // Day3 (top_n=1): A涨幅第1 & 资金第1 -> 再次双榜共振；B未上榜
        db::replace_board_daily_for_date(
            &mut conn,
            "2026-12-08",
            &[
                mk("2026-12-08", "BK01", "板块A", 5.0, 15.0),
                mk("2026-12-08", "BK02", "板块B", 1.5, 1.0),
            ],
        )
        .unwrap();

        recompute_hot_tracking(&mut conn, 1, "both").unwrap();
        recompute_hot_tracking(&mut conn, 1, "both").unwrap();

        let list = db::get_hot_tracking(&conn, None).unwrap();
        let a = list.iter().find(|x| x.code == "BK01").unwrap();
        let c = list.iter().find(|x| x.code == "BK03").unwrap();

        assert_eq!(a.current_streak, 3);
        assert_eq!(a.best_rank, Some(1));
        assert_eq!(a.resonance_hits, 2);
        assert!(a.is_today_resonance);
        assert_eq!(a.hit_sources, "双榜共振");
        assert_eq!(a.stage, "主线候选");

        assert_eq!(c.current_streak, 0);
        assert_eq!(c.best_rank, Some(1));
        assert_eq!(c.resonance_hits, 0);
        assert_eq!(c.stage, "休整/断榜");
    }

    #[test]
    fn test_compare_intraday_snapshots() {
        let mk = |code: &str, name: &str, pct: f64, net: f64, pr: Option<i64>| IntradayBoardSnapRecord {
            snapshot_id: 1,
            trade_date: "2026-12-11".into(),
            sector_type: "行业".into(),
            code: code.into(),
            name: name.into(),
            pct_change: Some(pct),
            main_net_inflow: Some(net),
            turnover_amount: Some(50.0),
            lead_stock: "测试股".into(),
            pct_rank: pr,
            fund_rank: None,
        };

        let base = vec![
            mk("BK01", "电力", 1.2, 5.0, Some(3)),
            mk("BK02", "煤炭", 2.5, 3.0, Some(1)),
        ];
        let curr = vec![
            mk("BK01", "电力", 2.8, 9.5, Some(1)),
            mk("BK03", "半导体", 3.1, 12.0, Some(2)),
        ];

        let diffs = compare_intraday_snapshots(&base, &curr);
        assert_eq!(diffs.len(), 3);

        let dl = diffs.iter().find(|d| d.code == "BK01").unwrap();
        assert_eq!(dl.status, "持续在榜");
        assert_eq!(dl.delta_pct, Some(1.6));
        assert_eq!(dl.delta_net, Some(4.5));
        assert_eq!(dl.rank_delta, Some(2));

        let semi = diffs.iter().find(|d| d.code == "BK03").unwrap();
        assert_eq!(semi.status, "新晋上榜");

        let coal = diffs.iter().find(|d| d.code == "BK02").unwrap();
        assert_eq!(coal.status, "跌出榜单");
    }
}
