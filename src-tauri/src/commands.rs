use crate::analytics;
use crate::db;
use crate::eastmoney;
use crate::models::{
    AppBootstrap, AppLogRecord, AppSettings, BackfillSummary, BoardDailyRecord, CrawlProgressEvent,
    CrawlSummary, DashboardData, HotTrackingRecord, IntradayBoardSnapRecord,
    IntradaySnapshotRecord, LimitPoolRecord, SentimentDailyRecord, SnapshotDiffRow, StorageStats,
};
use anyhow::{anyhow, Result};
use chrono::{Local, NaiveDateTime};
use rusqlite::Connection;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

pub struct AppState {
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub settings_path: PathBuf,
    pub conn: Arc<Mutex<Connection>>,
    pub settings: Arc<Mutex<AppSettings>>,
    pub crawl_lock: Arc<tokio::sync::Mutex<()>>,
    pub update_lock: Arc<tokio::sync::Mutex<()>>,
    pub pending_update: Arc<tokio::sync::Mutex<Option<tauri_plugin_updater::Update>>>,
}

fn emit_progress(
    app: Option<&AppHandle>,
    task_type: &str,
    percent: u8,
    stage: &str,
    detail: &str,
    done: bool,
    error: Option<String>,
) {
    if let Some(handle) = app {
        let _ = handle.emit(
            "crawl-progress",
            CrawlProgressEvent {
                task_type: task_type.to_string(),
                percent,
                stage: stage.to_string(),
                detail: detail.to_string(),
                done,
                error,
            },
        );
    }
}

pub fn save_settings_to_disk(path: &PathBuf, settings: &AppSettings) -> Result<()> {
    let json = serde_json::to_string_pretty(settings)?;
    std::fs::write(path, json)?;
    Ok(())
}

pub async fn run_crawl_latest(state: &AppState, app: Option<&AppHandle>) -> Result<CrawlSummary> {
    let _guard = state.crawl_lock.lock().await;
    let settings = state.settings.lock().unwrap().clone();
    let client = eastmoney::build_client(&settings)?;
    let mut warnings = Vec::new();

    emit_progress(app, "crawl", 8, "同步交易日历", "正在从东方财富获取最新交易日历...", false, None);

    let (sh_klines, w_kline) = eastmoney::fetch_index_klines_smart(&client, "1.000001", 250, &settings)
        .await
        .map_err(|e| {
            emit_progress(app, "crawl", 8, "失败", &e.to_string(), true, Some(e.to_string()));
            e
        })?;
    if let Some(w) = w_kline {
        warnings.push(w.clone());
        let conn = state.conn.lock().unwrap();
        db::append_log(&conn, "WARN", "容灾降级", &w);
    }

    let latest_bar = sh_klines
        .last()
        .cloned()
        .ok_or_else(|| anyhow!("上证日K返回为空，无法确定最新交易日"))?;
    let trade_date = latest_bar.trade_date.clone();
    let cal_dates: Vec<String> = sh_klines.iter().map(|b| b.trade_date.clone()).collect();

    {
        let mut conn = state.conn.lock().unwrap();
        db::save_trade_calendar(&mut conn, &cal_dates)?;
        db::append_log(
            &conn,
            "INFO",
            "采集",
            &format!("已同步 {} 个交易日，最新真实交易日为 {}", cal_dates.len(), trade_date),
        );
    }

    let today_str = Local::now().format("%Y-%m-%d").to_string();
    if today_str != trade_date {
        warnings.push(format!(
            "当前日期 {} 非最新已收盘交易日，数据已自动锚定至最近真实交易日 {}",
            today_str, trade_date
        ));
    }

    // 检查板块目录是否需要刷新（为空或超过7天）
    let need_catalog_refresh = {
        let conn = state.conn.lock().unwrap();
        let cat = db::load_board_catalog(&conn, true)?;
        if cat.is_empty() {
            true
        } else if let Some(updated_at) = db::get_catalog_latest_update(&conn)? {
            if let Ok(dt) = NaiveDateTime::parse_from_str(&updated_at, "%Y-%m-%d %H:%M:%S") {
                let age = Local::now().naive_local() - dt;
                age.num_days() >= 7
            } else {
                true
            }
        } else {
            true
        }
    };

    if need_catalog_refresh {
        emit_progress(app, "crawl", 20, "更新板块目录", "正在刷新行业与概念板块目录...", false, None);
        match eastmoney::fetch_board_catalog(&client, settings.retry_times).await {
            Ok(catalog) => {
                let mut conn = state.conn.lock().unwrap();
                db::save_board_catalog(&mut conn, &catalog)?;
                db::append_log(
                    &conn,
                    "INFO",
                    "板块目录",
                    &format!("已刷新官方板块目录 {} 个", catalog.len()),
                );
            }
            Err(e) => {
                let msg = format!("刷新板块目录失败（将使用本地缓存）: {}", e);
                warnings.push(msg.clone());
                let conn = state.conn.lock().unwrap();
                db::append_log(&conn, "WARN", "板块目录", &msg);
            }
        }
    }

    emit_progress(app, "crawl", 38, "采集板块行情", "正在批量拉取全量行业与概念板块资金流...", false, None);
    let catalog = {
        let conn = state.conn.lock().unwrap();
        db::load_board_catalog(&conn, settings.include_region_boards)?
    };

    let boards = match eastmoney::fetch_all_board_daily_smart(&client, &trade_date, &catalog, &settings).await {
        Ok((list, w_board)) => {
            if let Some(w) = w_board {
                warnings.push(w.clone());
                let conn = state.conn.lock().unwrap();
                db::append_log(&conn, "WARN", "容灾降级", &w);
            }
            list
        }
        Err(e) => {
            let msg = format!("板块行情抓取失败: {}", e);
            warnings.push(msg.clone());
            let conn = state.conn.lock().unwrap();
            db::append_log(&conn, "ERROR", "采集", &msg);
            Vec::new()
        }
    };

    emit_progress(app, "crawl", 66, "采集涨跌停池", &format!("正在抓取 {} 涨停/跌停/炸板池...", trade_date), false, None);
    let (zt, dt, zb, pool_warnings) =
        eastmoney::fetch_limit_pools(&client, &trade_date, settings.retry_times).await;
    warnings.extend(pool_warnings);

    emit_progress(app, "crawl", 82, "采集市场广度", "正在抓取沪深京涨跌家数与两市成交额...", false, None);
    let breadth = match eastmoney::fetch_market_breadth_smart(&client, &settings).await {
        Ok((b, w_breadth)) => {
            if let Some(w) = w_breadth {
                warnings.push(w.clone());
                let conn = state.conn.lock().unwrap();
                db::append_log(&conn, "WARN", "容灾降级", &w);
            }
            Some(b)
        }
        Err(e) => {
            let msg = format!("全市场涨跌家数获取失败: {}", e);
            warnings.push(msg.clone());
            let conn = state.conn.lock().unwrap();
            db::append_log(&conn, "WARN", "采集", &msg);
            None
        }
    };

    // 同时从指数 K 线取得最新交易日精确成交额作为兜底
    let sz_klines = eastmoney::fetch_index_klines_smart(&client, "0.399001", 5, &settings)
        .await
        .ok()
        .map(|(v, _)| v);
    let bj_klines = eastmoney::fetch_index_klines_smart(&client, "0.899050", 5, &settings)
        .await
        .ok()
        .map(|(v, _)| v);

    let kline_sh_sz_amt = match (
        latest_bar.amount_yi,
        sz_klines.as_ref().and_then(|v| v.iter().find(|b| b.trade_date == trade_date)).and_then(|b| b.amount_yi),
    ) {
        (Some(a), Some(b)) => Some(((a + b) * 100.0).round() / 100.0),
        _ => None,
    };
    let kline_bj_amt = bj_klines
        .as_ref()
        .and_then(|v| v.iter().find(|b| b.trade_date == trade_date))
        .and_then(|b| b.amount_yi);

    let (_ladder, _inds, max_height, max_height_stocks, first_board, multi_board) =
        analytics::summarize_zt_ladder(&zt);

    let zt_count = zt.len() as i64;
    let dt_count = dt.len() as i64;
    let zb_count = zb.len() as i64;
    let denom = zt_count + zb_count;
    let zb_rate = if denom > 0 {
        Some(((zb_count as f64 / denom as f64) * 10000.0).round() / 10000.0)
    } else {
        Some(0.0)
    };

    let (up_count, down_count, flat_count, sh_sz_amount, total_amount, sh_pct, sz_pct, bj_pct) =
        if let Some(ref b) = breadth {
            (
                if b.has_breadth_counts { Some(b.up_count) } else { None },
                if b.has_breadth_counts { Some(b.down_count) } else { None },
                if b.has_breadth_counts { Some(b.flat_count) } else { None },
                Some(b.sh_sz_amount_yi).filter(|v| *v > 0.0).or(kline_sh_sz_amt),
                Some(b.total_amount_yi).filter(|v| *v > 0.0),
                b.sh_pct.or(latest_bar.pct_change),
                b.sz_pct.or_else(|| {
                    sz_klines
                        .as_ref()
                        .and_then(|v| v.iter().find(|k| k.trade_date == trade_date))
                        .and_then(|k| k.pct_change)
                }),
                b.bj_pct.or_else(|| {
                    bj_klines
                        .as_ref()
                        .and_then(|v| v.iter().find(|k| k.trade_date == trade_date))
                        .and_then(|k| k.pct_change)
                }),
            )
        } else {
            let total_amt = match (kline_sh_sz_amt, kline_bj_amt) {
                (Some(a), Some(b)) => Some(((a + b) * 100.0).round() / 100.0),
                _ => kline_sh_sz_amt,
            };
            (
                None,
                None,
                None,
                kline_sh_sz_amt,
                total_amt,
                latest_bar.pct_change,
                sz_klines
                    .as_ref()
                    .and_then(|v| v.iter().find(|k| k.trade_date == trade_date))
                    .and_then(|k| k.pct_change),
                bj_klines
                    .as_ref()
                    .and_then(|v| v.iter().find(|k| k.trade_date == trade_date))
                    .and_then(|k| k.pct_change),
            )
        };

    let (sentiment_score, sentiment_label) = analytics::compute_sentiment_score(
        Some(zt_count),
        Some(dt_count),
        zb_rate,
        up_count,
        down_count,
        Some(max_height),
        &settings.sentiment_weights,
        &settings.sentiment_thresholds,
    );

    let now_str = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let sentiment_rec = SentimentDailyRecord {
        trade_date: trade_date.clone(),
        zt_count: Some(zt_count),
        dt_count: Some(dt_count),
        zb_count: Some(zb_count),
        zb_rate,
        max_height: Some(max_height),
        max_height_stocks,
        first_board_count: Some(first_board),
        multi_board_count: Some(multi_board),
        up_count,
        down_count,
        flat_count,
        sh_sz_amount,
        total_amount,
        sh_pct,
        sz_pct,
        bj_pct,
        sentiment_score,
        sentiment_label: sentiment_label.clone(),
        is_backfill: false,
        updated_at: now_str,
    };

    emit_progress(app, "crawl", 94, "写入本地数据库", "正在保存明细并重算热点主线追踪...", false, None);

    let board_count = boards.len();
    let snap_boards: Vec<IntradayBoardSnapRecord> = if settings.keep_intraday_snapshots && !boards.is_empty() {
        let top_n = settings.top_n.max(5);
        let mut selected_keys: HashSet<(String, String)> = HashSet::new();
        for st in ["行业", "概念"] {
            let mut by_pct: Vec<&BoardDailyRecord> = boards
                .iter()
                .filter(|b| b.sector_type == st && b.pct_change.is_some())
                .collect();
            by_pct.sort_by(|a, b| {
                b.pct_change
                    .unwrap_or(-999.0)
                    .partial_cmp(&a.pct_change.unwrap_or(-999.0))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            for b in by_pct.into_iter().take(top_n) {
                selected_keys.insert((b.sector_type.clone(), b.code.clone()));
            }

            let mut by_fund: Vec<&BoardDailyRecord> = boards
                .iter()
                .filter(|b| b.sector_type == st && b.main_net_inflow.is_some())
                .collect();
            by_fund.sort_by(|a, b| {
                b.main_net_inflow
                    .unwrap_or(-999999.0)
                    .partial_cmp(&a.main_net_inflow.unwrap_or(-999999.0))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            for b in by_fund.into_iter().take(top_n) {
                selected_keys.insert((b.sector_type.clone(), b.code.clone()));
            }
        }
        boards
            .iter()
            .filter(|b| selected_keys.contains(&(b.sector_type.clone(), b.code.clone())))
            .map(|b| IntradayBoardSnapRecord {
                snapshot_id: 0,
                trade_date: trade_date.clone(),
                sector_type: b.sector_type.clone(),
                code: b.code.clone(),
                name: b.name.clone(),
                pct_change: b.pct_change,
                main_net_inflow: b.main_net_inflow,
                turnover_amount: b.turnover_amount,
                lead_stock: b.lead_stock.clone(),
                pct_rank: b.pct_rank,
                fund_rank: b.fund_rank,
            })
            .collect()
    } else {
        Vec::new()
    };

    {
        let mut conn = state.conn.lock().unwrap();
        if !boards.is_empty() {
            db::replace_board_daily_for_date(&mut conn, &trade_date, &boards)?;
        }
        let mut all_pools = Vec::with_capacity(zt.len() + dt.len() + zb.len());
        all_pools.extend(zt);
        all_pools.extend(dt);
        all_pools.extend(zb);
        db::replace_limit_pool_for_date(&mut conn, &trade_date, &all_pools)?;
        db::upsert_sentiment(&conn, &sentiment_rec)?;
        analytics::recompute_hot_tracking(&mut conn, settings.top_n, &settings.hot_tracking_mode)?;

        if settings.keep_intraday_snapshots {
            let now_dt = Local::now();
            let captured_at = now_dt.format("%Y-%m-%d %H:%M:%S").to_string();
            let captured_time = now_dt.format("%H:%M:%S").to_string();
            let snap_rec = IntradaySnapshotRecord {
                id: 0,
                trade_date: trade_date.clone(),
                captured_at,
                captured_time,
                zt_count: sentiment_rec.zt_count,
                dt_count: sentiment_rec.dt_count,
                zb_count: sentiment_rec.zb_count,
                zb_rate: sentiment_rec.zb_rate,
                max_height: sentiment_rec.max_height,
                up_count: sentiment_rec.up_count,
                down_count: sentiment_rec.down_count,
                flat_count: sentiment_rec.flat_count,
                sh_sz_amount: sentiment_rec.sh_sz_amount,
                total_amount: sentiment_rec.total_amount,
                sh_pct: sentiment_rec.sh_pct,
                sz_pct: sentiment_rec.sz_pct,
                bj_pct: sentiment_rec.bj_pct,
                sentiment_score: sentiment_rec.sentiment_score,
                sentiment_label: sentiment_rec.sentiment_label.clone(),
                source_note: if warnings.is_empty() {
                    "东财直连".to_string()
                } else {
                    "含兜底源".to_string()
                },
                board_count: snap_boards.len() as i64,
            };
            let _ = db::insert_intraday_snapshot(
                &mut conn,
                &snap_rec,
                &snap_boards,
                settings.max_snapshots_per_day,
            );
        }

        db::append_log(
            &conn,
            "INFO",
            "采集",
            &format!(
                "{} 采集完成：板块 {} 条，涨停 {} / 跌停 {} / 炸板 {}，情绪 {} ({})",
                trade_date,
                board_count,
                zt_count,
                dt_count,
                zb_count,
                sentiment_score.map(|v| format!("{:.1}", v)).unwrap_or_else(|| "-".into()),
                sentiment_label
            ),
        );
    }

    if let Some(handle) = app {
        if let Some(tray) = handle.tray_by_id("main-tray") {
            let tip = format!(
                "A股复盘助手\n{} | 情绪 {} ({}) | 涨停 {} 跌停 {}",
                trade_date,
                sentiment_score
                    .map(|v| format!("{:.1}", v))
                    .unwrap_or_else(|| "-".into()),
                sentiment_label,
                zt_count,
                dt_count
            );
            let _ = tray.set_tooltip(Some(&tip));
        }
        let _ = handle.emit("data-updated", &trade_date);
    }

    emit_progress(app, "crawl", 100, "采集完成", &format!("{} 复盘数据已更新至本地数据库", trade_date), true, None);

    Ok(CrawlSummary {
        trade_date,
        board_count,
        zt_count: zt_count as usize,
        dt_count: dt_count as usize,
        zb_count: zb_count as usize,
        sentiment_score,
        sentiment_label,
        warnings,
    })
}

#[tauri::command]
pub fn get_app_bootstrap(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppBootstrap, String> {
    let settings = state.settings.lock().unwrap().clone();
    let conn = state.conn.lock().unwrap();
    let available_dates = db::list_available_dates(&conn).map_err(|e| e.to_string())?;
    let latest_date = available_dates.first().cloned();
    let stats = db::get_storage_stats(&conn, &state.data_dir, &state.db_path)
        .map_err(|e| e.to_string())?;
    Ok(AppBootstrap {
        settings,
        available_dates,
        latest_date,
        stats,
        app_version: app.package_info().version.to_string(),
        repo_url: crate::updater::GITHUB_REPO_URL.to_string(),
    })
}

#[tauri::command]
pub async fn crawl_latest(
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<CrawlSummary, String> {
    run_crawl_latest(&state, Some(&app))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn backfill_history(
    days: usize,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<BackfillSummary, String> {
    let _guard = state.crawl_lock.lock().await;
    let settings = state.settings.lock().unwrap().clone();
    let client = eastmoney::build_client(&settings).map_err(|e| e.to_string())?;
    let days = days.clamp(1, 90);
    let fetch_lmt = days + 15;

    emit_progress(
        Some(&app),
        "backfill",
        5,
        "读取指数历史",
        &format!("正在拉取近 {} 个交易日指数与交易日历...", days),
        false,
        None,
    );

    let (sh_bars, w_bf) =
        eastmoney::fetch_index_klines_smart(&client, "1.000001", fetch_lmt, &settings)
            .await
            .map_err(|e| e.to_string())?;
    let sz_bars = eastmoney::fetch_index_klines_smart(&client, "0.399001", fetch_lmt, &settings)
        .await
        .map(|(v, _)| v)
        .unwrap_or_default();
    let bj_bars = eastmoney::fetch_index_klines_smart(&client, "0.899050", fetch_lmt, &settings)
        .await
        .map(|(v, _)| v)
        .unwrap_or_default();

    let cal_dates: Vec<String> = sh_bars.iter().map(|b| b.trade_date.clone()).collect();
    {
        let mut conn = state.conn.lock().unwrap();
        db::save_trade_calendar(&mut conn, &cal_dates).map_err(|e| e.to_string())?;
    }

    let sh_map: HashMap<String, eastmoney::IndexKlineBar> =
        sh_bars.iter().map(|b| (b.trade_date.clone(), b.clone())).collect();
    let sz_map: HashMap<String, eastmoney::IndexKlineBar> =
        sz_bars.into_iter().map(|b| (b.trade_date.clone(), b)).collect();
    let bj_map: HashMap<String, eastmoney::IndexKlineBar> =
        bj_bars.into_iter().map(|b| (b.trade_date.clone(), b)).collect();

    let target_dates: Vec<String> = cal_dates.iter().rev().take(days).cloned().collect();
    let total = target_dates.len().max(1);
    let mut processed_dates = Vec::new();
    let mut warnings = Vec::new();
    if let Some(w) = w_bf {
        warnings.push(w.clone());
        let conn = state.conn.lock().unwrap();
        db::append_log(&conn, "WARN", "历史回补", &w);
    }

    for (idx, d) in target_dates.iter().enumerate() {
        // 如果该日期已有完整的非回补采集记录，保留其涨跌家数等实时字段，只跳过或仅补充池子
        let existing = {
            let conn = state.conn.lock().unwrap();
            db::get_sentiment_by_date(&conn, d).map_err(|e| e.to_string())?
        };
        if let Some(ref ex) = existing {
            if !ex.is_backfill && ex.zt_count.is_some() {
                processed_dates.push(d.clone());
                continue;
            }
        }

        let pct = (10 + ((idx + 1) * 85 / total)) as u8;
        emit_progress(
            Some(&app),
            "backfill",
            pct,
            "回补历史交易日",
            &format!("正在拉取 {} ({}/{}) 涨跌停与成交额...", d, idx + 1, total),
            false,
            None,
        );

        let (zt, dt, zb, pool_warn) =
            eastmoney::fetch_limit_pools(&client, d, settings.retry_times).await;
        warnings.extend(pool_warn);

        let (_ladder, _inds, max_height, max_height_stocks, first_board, multi_board) =
            analytics::summarize_zt_ladder(&zt);

        let zt_count = zt.len() as i64;
        let dt_count = dt.len() as i64;
        let zb_count = zb.len() as i64;
        let denom = zt_count + zb_count;
        let zb_rate = if denom > 0 {
            Some(((zb_count as f64 / denom as f64) * 10000.0).round() / 10000.0)
        } else {
            Some(0.0)
        };

        let sh = sh_map.get(d);
        let sz = sz_map.get(d);
        let bj = bj_map.get(d);

        let sh_sz_amount = match (sh.and_then(|x| x.amount_yi), sz.and_then(|x| x.amount_yi)) {
            (Some(a), Some(b)) => Some(((a + b) * 100.0).round() / 100.0),
            _ => None,
        };
        let total_amount = match (sh_sz_amount, bj.and_then(|x| x.amount_yi)) {
            (Some(a), Some(b)) => Some(((a + b) * 100.0).round() / 100.0),
            _ => sh_sz_amount,
        };

        let (sentiment_score, sentiment_label) = analytics::compute_sentiment_score(
            Some(zt_count),
            Some(dt_count),
            zb_rate,
            None,
            None,
            Some(max_height),
            &settings.sentiment_weights,
            &settings.sentiment_thresholds,
        );

        let now_str = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let rec = SentimentDailyRecord {
            trade_date: d.clone(),
            zt_count: Some(zt_count),
            dt_count: Some(dt_count),
            zb_count: Some(zb_count),
            zb_rate,
            max_height: Some(max_height),
            max_height_stocks,
            first_board_count: Some(first_board),
            multi_board_count: Some(multi_board),
            up_count: None,
            down_count: None,
            flat_count: None,
            sh_sz_amount,
            total_amount,
            sh_pct: sh.and_then(|x| x.pct_change),
            sz_pct: sz.and_then(|x| x.pct_change),
            bj_pct: bj.and_then(|x| x.pct_change),
            sentiment_score,
            sentiment_label,
            is_backfill: true,
            updated_at: now_str,
        };

        {
            let mut conn = state.conn.lock().unwrap();
            let mut all_pools = Vec::with_capacity(zt.len() + dt.len() + zb.len());
            all_pools.extend(zt);
            all_pools.extend(dt);
            all_pools.extend(zb);
            db::replace_limit_pool_for_date(&mut conn, d, &all_pools).map_err(|e| e.to_string())?;
            db::upsert_sentiment(&conn, &rec).map_err(|e| e.to_string())?;
        }

        processed_dates.push(d.clone());
        let delay = settings.batch_delay_ms.max(120);
        tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
    }

    {
        let conn = state.conn.lock().unwrap();
        db::append_log(
            &conn,
            "INFO",
            "历史回补",
            &format!("已完成 {} 个交易日的历史涨跌停及情绪回补", processed_dates.len()),
        );
    }

    emit_progress(
        Some(&app),
        "backfill",
        100,
        "回补完成",
        &format!("已回补 {} 个交易日历史复盘数据", processed_dates.len()),
        true,
        None,
    );

    Ok(BackfillSummary {
        processed_days: processed_dates.len(),
        dates: processed_dates,
        warnings,
    })
}

#[tauri::command]
pub async fn refresh_board_catalog(state: State<'_, AppState>) -> Result<usize, String> {
    let settings = state.settings.lock().unwrap().clone();
    let client = eastmoney::build_client(&settings).map_err(|e| e.to_string())?;
    let catalog = eastmoney::fetch_board_catalog(&client, settings.retry_times)
        .await
        .map_err(|e| e.to_string())?;
    let count = catalog.len();
    let mut conn = state.conn.lock().unwrap();
    db::save_board_catalog(&mut conn, &catalog).map_err(|e| e.to_string())?;
    db::append_log(
        &conn,
        "INFO",
        "板块目录",
        &format!("手动刷新东方财富板块目录完成，共 {} 个板块", count),
    );
    Ok(count)
}

#[tauri::command]
pub fn get_dashboard_data(
    trade_date: Option<String>,
    history_days: Option<usize>,
    state: State<'_, AppState>,
) -> Result<DashboardData, String> {
    let conn = state.conn.lock().unwrap();
    let dates = db::list_available_dates(&conn).map_err(|e| e.to_string())?;
    let current_date = trade_date
        .filter(|d| !d.is_empty())
        .or_else(|| dates.first().cloned());

    let mut history = db::list_sentiments(&conn).map_err(|e| e.to_string())?;
    if let Some(limit) = history_days.filter(|&n| n > 0) {
        if history.len() > limit {
            history = history.split_off(history.len() - limit);
        }
    }

    let (current, previous) = if let Some(ref cd) = current_date {
        let cur = db::get_sentiment_by_date(&conn, cd).map_err(|e| e.to_string())?;
        let all_sent = db::list_sentiments(&conn).map_err(|e| e.to_string())?;
        let prev = all_sent
            .iter()
            .position(|s| &s.trade_date == cd)
            .and_then(|idx| if idx > 0 { Some(all_sent[idx - 1].clone()) } else { None });
        (cur, prev)
    } else {
        (None, None)
    };

    let (industry_boards, concept_boards, ladder_distribution, limit_industry_distribution) =
        if let Some(ref cd) = current_date {
            let ind = db::get_board_daily(&conn, cd, Some("行业")).map_err(|e| e.to_string())?;
            let con = db::get_board_daily(&conn, cd, Some("概念")).map_err(|e| e.to_string())?;
            let zt = db::get_limit_pool(&conn, cd, "ZT").map_err(|e| e.to_string())?;
            let (ladder, ind_stats, _, _, _, _) = analytics::summarize_zt_ladder(&zt);
            (ind, con, ladder, ind_stats)
        } else {
            (Vec::new(), Vec::new(), Vec::new(), Vec::new())
        };

    let hot_all = db::get_hot_tracking(&conn, None).map_err(|e| e.to_string())?;
    let hot_stage_distribution = analytics::summarize_hot_stages(&hot_all);
    let top_hot_boards = hot_all.into_iter().take(15).collect();

    Ok(DashboardData {
        current_date,
        current,
        previous,
        history,
        industry_boards,
        concept_boards,
        ladder_distribution,
        limit_industry_distribution,
        hot_stage_distribution,
        top_hot_boards,
    })
}

#[tauri::command]
pub fn get_board_daily(
    trade_date: String,
    sector_type: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<BoardDailyRecord>, String> {
    let conn = state.conn.lock().unwrap();
    db::get_board_daily(&conn, &trade_date, sector_type.as_deref()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_board_history(
    code: String,
    sector_type: String,
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> Result<Vec<BoardDailyRecord>, String> {
    let conn = state.conn.lock().unwrap();
    db::get_board_history(&conn, &code, &sector_type, limit.unwrap_or(30)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_hot_tracking(
    sector_type: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<HotTrackingRecord>, String> {
    let conn = state.conn.lock().unwrap();
    db::get_hot_tracking(&conn, sector_type.as_deref()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_limit_pool(
    trade_date: String,
    pool_type: String,
    state: State<'_, AppState>,
) -> Result<Vec<LimitPoolRecord>, String> {
    let conn = state.conn.lock().unwrap();
    db::get_limit_pool(&conn, &trade_date, &pool_type).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> AppSettings {
    state.settings.lock().unwrap().clone()
}

#[tauri::command]
pub fn save_settings(
    new_settings: AppSettings,
    recompute_history: bool,
    state: State<'_, AppState>,
) -> Result<AppSettings, String> {
    save_settings_to_disk(&state.settings_path, &new_settings).map_err(|e| e.to_string())?;
    {
        let mut s = state.settings.lock().unwrap();
        *s = new_settings.clone();
    }
    if recompute_history {
        let mut conn = state.conn.lock().unwrap();
        let sent_cnt = analytics::recompute_all_sentiments(&mut conn, &new_settings)
            .map_err(|e| e.to_string())?;
        let hot_cnt = analytics::recompute_hot_tracking(
            &mut conn,
            new_settings.top_n,
            &new_settings.hot_tracking_mode,
        )
        .map_err(|e| e.to_string())?;
        db::append_log(
            &conn,
            "INFO",
            "设置",
            &format!(
                "已保存配置并重算历史数据（情绪 {} 日，热点 {} 条）",
                sent_cnt, hot_cnt
            ),
        );
    } else {
        let conn = state.conn.lock().unwrap();
        db::append_log(&conn, "INFO", "设置", "已保存应用设置");
    }
    Ok(new_settings)
}

#[tauri::command]
pub fn recompute_all_analytics(state: State<'_, AppState>) -> Result<String, String> {
    let settings = state.settings.lock().unwrap().clone();
    let mut conn = state.conn.lock().unwrap();
    let sent_cnt =
        analytics::recompute_all_sentiments(&mut conn, &settings).map_err(|e| e.to_string())?;
    let hot_cnt = analytics::recompute_hot_tracking(
        &mut conn,
        settings.top_n,
        &settings.hot_tracking_mode,
    )
    .map_err(|e| e.to_string())?;
    let msg = format!("已重算 {} 个交易日情绪评分与 {} 条热点追踪记录", sent_cnt, hot_cnt);
    db::append_log(&conn, "INFO", "分析引擎", &msg);
    Ok(msg)
}

#[tauri::command]
pub fn get_logs(limit: Option<usize>, state: State<'_, AppState>) -> Result<Vec<AppLogRecord>, String> {
    let conn = state.conn.lock().unwrap();
    db::list_logs(&conn, limit.unwrap_or(300)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn clear_logs(state: State<'_, AppState>) -> Result<(), String> {
    let conn = state.conn.lock().unwrap();
    db::clear_logs(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_trade_date(trade_date: String, state: State<'_, AppState>) -> Result<(), String> {
    let (top_n, mode) = {
        let s = state.settings.lock().unwrap();
        (s.top_n, s.hot_tracking_mode.clone())
    };
    let mut conn = state.conn.lock().unwrap();
    db::delete_trade_date(&mut conn, &trade_date).map_err(|e| e.to_string())?;
    analytics::recompute_hot_tracking(&mut conn, top_n, &mode).map_err(|e| e.to_string())?;
    db::append_log(&conn, "WARN", "数据管理", &format!("已删除 {} 全部本地复盘数据", trade_date));
    Ok(())
}

#[tauri::command]
pub fn clear_all_data(state: State<'_, AppState>) -> Result<(), String> {
    let mut conn = state.conn.lock().unwrap();
    db::clear_all_market_data(&mut conn).map_err(|e| e.to_string())?;
    db::append_log(&conn, "WARN", "数据管理", "已清空全部本地行情与情绪复盘数据");
    Ok(())
}

#[tauri::command]
pub fn get_storage_stats_cmd(state: State<'_, AppState>) -> Result<StorageStats, String> {
    let conn = state.conn.lock().unwrap();
    db::get_storage_stats(&conn, &state.data_dir, &state.db_path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_data_dir(state: State<'_, AppState>) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&state.data_dir)
            .spawn()
            .map_err(|e| format!("打开目录失败: {}", e))?;
    }
    Ok(())
}

#[tauri::command]
pub fn get_intraday_snapshots(
    trade_date: String,
    state: State<'_, AppState>,
) -> Result<Vec<IntradaySnapshotRecord>, String> {
    let conn = state.conn.lock().unwrap();
    db::list_intraday_snapshots(&conn, &trade_date).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_snapshot_boards(
    snapshot_id: i64,
    state: State<'_, AppState>,
) -> Result<Vec<IntradayBoardSnapRecord>, String> {
    let conn = state.conn.lock().unwrap();
    db::get_snapshot_boards(&conn, snapshot_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn compare_snapshots(
    base_snapshot_id: i64,
    curr_snapshot_id: i64,
    state: State<'_, AppState>,
) -> Result<Vec<SnapshotDiffRow>, String> {
    let conn = state.conn.lock().unwrap();
    let base = db::get_snapshot_boards(&conn, base_snapshot_id).map_err(|e| e.to_string())?;
    let curr = db::get_snapshot_boards(&conn, curr_snapshot_id).map_err(|e| e.to_string())?;
    Ok(analytics::compare_intraday_snapshots(&base, &curr))
}

#[tauri::command]
pub fn delete_intraday_snapshot(
    snapshot_id: i64,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let conn = state.conn.lock().unwrap();
    db::delete_intraday_snapshot(&conn, snapshot_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn clear_all_snapshots(state: State<'_, AppState>) -> Result<(), String> {
    let conn = state.conn.lock().unwrap();
    db::clear_all_snapshots(&conn).map_err(|e| e.to_string())?;
    db::append_log(&conn, "WARN", "盘中快照", "已清空全部盘中快照记录");
    Ok(())
}

#[tauri::command]
pub fn hide_to_tray(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.hide();
    }
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}
