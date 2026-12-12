pub mod analytics;
pub mod commands;
pub mod db;
pub mod eastmoney;
pub mod models;
pub mod updater;

use chrono::{Datelike, Local, Timelike, Weekday};
use commands::AppState;
use models::AppSettings;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager};

fn is_dir_writable(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(".write_probe.tmp");
    match std::fs::write(&probe, b"ok") {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn resolve_data_dir(app: &tauri::App) -> PathBuf {
    if let Ok(local_data_dir) = app.path().app_local_data_dir() {
        let standard_dir = local_data_dir.join("data");
        if is_dir_writable(&standard_dir) {
            return standard_dir;
        }
    }

    if let Some(local_app) = std::env::var_os("LOCALAPPDATA") {
        let fallback = PathBuf::from(local_app)
            .join("com.stockreview.desktop")
            .join("data");
        if is_dir_writable(&fallback) {
            return fallback;
        }
    }

    let cwd_fallback = std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("data");
    let _ = std::fs::create_dir_all(&cwd_fallback);
    cwd_fallback
}

fn load_settings(path: &Path) -> AppSettings {
    if path.exists() {
        if let Ok(content) = std::fs::read_to_string(path) {
            if let Ok(parsed) = serde_json::from_str::<AppSettings>(&content) {
                return parsed;
            }
        }
    }
    let def = AppSettings::default();
    if let Ok(json) = serde_json::to_string_pretty(&def) {
        let _ = std::fs::write(path, json);
    }
    def
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

fn is_in_intraday_session(hour: u32, minute: u32) -> bool {
    let mins = hour * 60 + minute;
    // 上午盘 09:35 ~ 11:32，下午盘 13:02 ~ 15:05
    (575..=692).contains(&mins) || (782..=905).contains(&mins)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if let Some(state) = window.try_state::<AppState>() {
                    let close_to_tray = state.settings.lock().unwrap().close_to_tray;
                    if close_to_tray {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            }
        })
        .setup(|app| {
            let data_dir = resolve_data_dir(app);
            let db_path = data_dir.join("stock_review.db");
            let settings_path = data_dir.join("settings.json");

            let (mut conn, migrated) = db::init_db(&db_path)
                .map_err(|e| format!("初始化本地 SQLite 数据库失败: {}", e))?;
            let settings = load_settings(&settings_path);
            if migrated {
                let _ = analytics::recompute_hot_tracking(
                    &mut conn,
                    settings.top_n,
                    &settings.hot_tracking_mode,
                );
                db::append_log(
                    &conn,
                    "INFO",
                    "数据库迁移",
                    "已将旧版热点表平滑升级为双榜共振与最佳排名模型",
                );
            }
            db::append_log(
                &conn,
                "INFO",
                "启动",
                &format!("应用启动成功，本地数据目录：{}", data_dir.to_string_lossy()),
            );

            let state = AppState {
                data_dir,
                db_path,
                settings_path,
                conn: Arc::new(Mutex::new(conn)),
                settings: Arc::new(Mutex::new(settings)),
                crawl_lock: Arc::new(tokio::sync::Mutex::new(())),
                update_lock: Arc::new(tokio::sync::Mutex::new(())),
                pending_update: Arc::new(tokio::sync::Mutex::new(None)),
            };
            app.manage(state);

            let show_item = MenuItem::with_id(app, "tray_show", "显示主界面", true, None::<&str>)?;
            let crawl_item =
                MenuItem::with_id(app, "tray_crawl", "立即采集最新数据", true, None::<&str>)?;
            let update_item =
                MenuItem::with_id(app, "tray_update", "检查更新", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(app, "tray_quit", "退出程序", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[&show_item, &crawl_item, &update_item, &sep, &quit_item],
            )?;

            let mut tray_builder = TrayIconBuilder::with_id("main-tray")
                .menu(&menu)
                .tooltip("A股盘后复盘与情绪分析（后台运行中）")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "tray_show" => {
                        show_main_window(app);
                    }
                    "tray_crawl" => {
                        let handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let state_ref = handle.state::<AppState>();
                            match commands::run_crawl_latest(&state_ref, Some(&handle)).await {
                                Ok(summary) => {
                                    let conn = state_ref.conn.lock().unwrap();
                                    db::append_log(
                                        &conn,
                                        "INFO",
                                        "托盘采集",
                                        &format!("托盘触发采集完成：{}", summary.trade_date),
                                    );
                                }
                                Err(e) => {
                                    let conn = state_ref.conn.lock().unwrap();
                                    db::append_log(
                                        &conn,
                                        "ERROR",
                                        "托盘采集",
                                        &format!("托盘触发采集失败：{}", e),
                                    );
                                }
                            }
                        });
                    }
                    "tray_update" => {
                        show_main_window(app);
                        let _ = app.emit("trigger-check-update", ());
                    }
                    "tray_quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon().cloned() {
                tray_builder = tray_builder.icon(icon);
            }
            tray_builder.build(app)?;

            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut last_auto_date = String::new();
                let mut last_intraday_ts: Option<chrono::DateTime<Local>> = None;

                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                    let state_ref = handle.state::<AppState>();
                    let cfg = state_ref.settings.lock().unwrap().clone();
                    if !cfg.auto_fetch_enabled && !cfg.intraday_auto_enabled {
                        continue;
                    }

                    let now = Local::now();
                    let weekday = now.weekday();
                    if weekday == Weekday::Sat || weekday == Weekday::Sun {
                        continue;
                    }

                    let today = now.format("%Y-%m-%d").to_string();

                    // 检查交易日历是否已确认今天为非交易日（法定节假日）
                    let (skip_holiday, already_fetched_close) = {
                        let conn = state_ref.conn.lock().unwrap();
                        let cal = db::get_trade_calendar(&conn).unwrap_or_default();
                        let has_today_sent = db::get_sentiment_by_date(&conn, &today)
                            .ok()
                            .flatten()
                            .map(|s| !s.is_backfill)
                            .unwrap_or(false);
                        let in_cal = cal.iter().any(|d| d == &today);
                        let cal_covers_today = cal
                            .last()
                            .map(|d| d.as_str() >= today.as_str())
                            .unwrap_or(false);
                        (cal_covers_today && !in_cal, has_today_sent)
                    };

                    if skip_holiday {
                        continue;
                    }

                    // 1. 交易日盘中定时拍快照
                    if cfg.intraday_auto_enabled && is_in_intraday_session(now.hour(), now.minute())
                    {
                        let interval_secs = (cfg.intraday_interval_mins.max(5)) * 60;
                        let should_snap = match last_intraday_ts {
                            Some(prev) => (now - prev).num_seconds() >= interval_secs as i64,
                            None => true,
                        };
                        if should_snap {
                            last_intraday_ts = Some(now);
                            match commands::run_crawl_latest(&state_ref, Some(&handle)).await {
                                Ok(summary) => {
                                    let conn = state_ref.conn.lock().unwrap();
                                    db::append_log(
                                        &conn,
                                        "INFO",
                                        "盘中定时",
                                        &format!("自动盘中快照完成：{}", summary.trade_date),
                                    );
                                }
                                Err(e) => {
                                    let conn = state_ref.conn.lock().unwrap();
                                    db::append_log(
                                        &conn,
                                        "ERROR",
                                        "盘中定时",
                                        &format!("自动盘中快照失败：{}", e),
                                    );
                                }
                            }
                            continue;
                        }
                    }

                    // 2. 交易日盘后收盘定时复盘采集
                    if cfg.auto_fetch_enabled && last_auto_date != today {
                        let parts: Vec<&str> = cfg.auto_fetch_time.split(':').collect();
                        if parts.len() == 2 {
                            if let (Ok(th), Ok(tm)) =
                                (parts[0].parse::<u32>(), parts[1].parse::<u32>())
                            {
                                if now.hour() > th || (now.hour() == th && now.minute() >= tm) {
                                    if already_fetched_close && now.hour() < 15 {
                                        continue;
                                    }
                                    last_auto_date = today.clone();
                                    match commands::run_crawl_latest(&state_ref, Some(&handle)).await
                                    {
                                        Ok(summary) => {
                                            let conn = state_ref.conn.lock().unwrap();
                                            db::append_log(
                                                &conn,
                                                "INFO",
                                                "定时任务",
                                                &format!(
                                                    "盘后自动采集完成：{}",
                                                    summary.trade_date
                                                ),
                                            );
                                        }
                                        Err(e) => {
                                            let conn = state_ref.conn.lock().unwrap();
                                            db::append_log(
                                                &conn,
                                                "ERROR",
                                                "定时任务",
                                                &format!("盘后自动采集失败：{}", e),
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_bootstrap,
            commands::crawl_latest,
            commands::backfill_history,
            commands::refresh_board_catalog,
            commands::get_dashboard_data,
            commands::get_board_daily,
            commands::get_board_history,
            commands::get_hot_tracking,
            commands::get_limit_pool,
            commands::get_settings,
            commands::save_settings,
            commands::recompute_all_analytics,
            commands::get_logs,
            commands::clear_logs,
            commands::delete_trade_date,
            commands::clear_all_data,
            commands::get_storage_stats_cmd,
            commands::open_data_dir,
            commands::get_intraday_snapshots,
            commands::get_snapshot_boards,
            commands::compare_snapshots,
            commands::delete_intraday_snapshot,
            commands::clear_all_snapshots,
            commands::hide_to_tray,
            commands::quit_app,
            updater::check_for_update,
            updater::download_and_install_update,
            updater::open_releases_page,
        ])
        .run(tauri::generate_context!())
        .expect("运行 A股复盘助手 时发生错误");
}
