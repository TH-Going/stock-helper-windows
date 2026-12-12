use crate::commands::AppState;
use crate::db;
use crate::models::{AppSettings, UpdateCheckResult, UpdateProgressEvent};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::{Error as UpdaterError, Update, Updater, UpdaterExt};
use url::Url;

pub const GITHUB_REPO_URL: &str = "https://github.com/TH-Going/stock-helper-windows";
pub const GITHUB_RELEASES_URL: &str = "https://github.com/TH-Going/stock-helper-windows/releases";

#[derive(Debug, PartialEq, Eq)]
enum ProxyChoice {
    System,
    Direct,
    Custom(Url),
}

fn calc_download_percent(downloaded: u64, total: Option<u64>) -> u8 {
    match total {
        Some(t) if t > 0 => ((downloaded.saturating_mul(100)) / t).min(99) as u8,
        _ => 0,
    }
}

fn parse_update_proxy(mode: &str, custom_url: &str) -> Result<ProxyChoice, String> {
    match mode.trim() {
        "direct" => Ok(ProxyChoice::Direct),
        "custom" => {
            let trimmed = custom_url.trim();
            if trimmed.is_empty() {
                return Err("自定义更新代理地址不能为空，例如 http://127.0.0.1:7890".to_string());
            }
            let parsed = Url::parse(trimmed)
                .map_err(|e| format!("自定义更新代理地址格式无效 ({}): {}", trimmed, e))?;
            Ok(ProxyChoice::Custom(parsed))
        }
        _ => Ok(ProxyChoice::System),
    }
}

fn format_updater_error(err: &UpdaterError) -> String {
    match err {
        UpdaterError::ReleaseNotFound => {
            "GitHub 仓库暂未发布可用于在线更新的版本（未找到 latest.json）".to_string()
        }
        UpdaterError::TargetNotFound(target) => {
            format!("当前平台 ({}) 暂未在最新更新清单中提供安装包", target)
        }
        UpdaterError::TargetsNotFound(targets) => {
            format!("最新更新清单中未包含当前系统安装包 ({:?})", targets)
        }
        UpdaterError::Minisign(_)
        | UpdaterError::SignatureUtf8(_)
        | UpdaterError::Base64(_)
        | UpdaterError::SignedVersionMismatch { .. }
        | UpdaterError::MissingSignedVersion => {
            format!("安装包数字签名校验失败，已中止更新以保障安全：{}", err)
        }
        UpdaterError::Reqwest(req_err) => {
            if req_err.is_timeout() {
                "连接 GitHub 超时，请在「设置 -> 软件更新」切换更新代理或稍后重试".to_string()
            } else if req_err.is_connect() {
                "无法连接到 GitHub，请检查网络或在「设置 -> 软件更新」配置更新代理".to_string()
            } else {
                format!("请求 GitHub 更新服务失败：{}", req_err)
            }
        }
        UpdaterError::Network(msg) => {
            format!("下载更新包失败，请检查网络或代理设置：{}", msg)
        }
        UpdaterError::Io(io_err) => format!("读写更新临时文件失败：{}", io_err),
        _ => format!("自动更新失败：{}", err),
    }
}

fn emit_update_progress(
    app: &AppHandle,
    stage: &str,
    downloaded: u64,
    total: Option<u64>,
    percent: u8,
    detail: &str,
) {
    let _ = app.emit(
        "update-progress",
        UpdateProgressEvent {
            stage: stage.to_string(),
            downloaded,
            total,
            percent,
            detail: detail.to_string(),
        },
    );
}

fn build_updater(
    app: &AppHandle,
    settings: &AppSettings,
    timeout_secs: u64,
) -> Result<Updater, String> {
    let mut builder = app
        .updater_builder()
        .timeout(Duration::from_secs(timeout_secs));

    match parse_update_proxy(&settings.update_proxy_mode, &settings.update_proxy_url)? {
        ProxyChoice::System => {}
        ProxyChoice::Direct => {
            builder = builder.no_proxy();
        }
        ProxyChoice::Custom(url) => {
            builder = builder.proxy(url);
        }
    }

    let handle_for_exit = app.clone();
    builder = builder.on_before_exit(move || {
        if let Some(st) = handle_for_exit.try_state::<AppState>() {
            if let Ok(conn) = st.conn.try_lock() {
                let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
            }
        }
        handle_for_exit.cleanup_before_exit();
    });

    builder
        .build()
        .map_err(|e| format!("初始化更新器失败: {}", e))
}

#[tauri::command]
pub async fn check_for_update(
    app: AppHandle,
    state: State<'_, AppState>,
    silent: Option<bool>,
) -> Result<UpdateCheckResult, String> {
    let is_silent = silent.unwrap_or(false);
    let current_version = app.package_info().version.to_string();
    let settings = state.settings.lock().unwrap().clone();
    let updater = build_updater(&app, &settings, 20)?;

    match updater.check().await {
        Ok(Some(update)) => {
            let latest_version = update.version.clone();
            let pub_date = update
                .raw_json
                .get("pub_date")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .or_else(|| update.date.map(|d| d.to_string()));
            let notes = update.body.clone();
            let release_url = format!("{}/tag/v{}", GITHUB_RELEASES_URL, latest_version);

            {
                let mut guard = state.pending_update.lock().await;
                *guard = Some(update);
            }

            {
                let conn = state.conn.lock().unwrap();
                db::append_log(
                    &conn,
                    "INFO",
                    "软件更新",
                    &format!("发现新版本 v{}（当前版本 v{}）", latest_version, current_version),
                );
            }

            Ok(UpdateCheckResult {
                current_version,
                available: true,
                latest_version: Some(latest_version.clone()),
                pub_date,
                notes,
                release_url,
                message: format!("发现新版本 v{}", latest_version),
            })
        }
        Ok(None) => {
            {
                let mut guard = state.pending_update.lock().await;
                *guard = None;
            }
            if !is_silent {
                let conn = state.conn.lock().unwrap();
                db::append_log(
                    &conn,
                    "INFO",
                    "软件更新",
                    &format!("检查更新完成，当前 v{} 已是最新版本", current_version),
                );
            }
            Ok(UpdateCheckResult {
                current_version: current_version.clone(),
                available: false,
                latest_version: None,
                pub_date: None,
                notes: None,
                release_url: GITHUB_RELEASES_URL.to_string(),
                message: format!("当前 v{} 已是最新版本", current_version),
            })
        }
        Err(UpdaterError::ReleaseNotFound) => {
            {
                let mut guard = state.pending_update.lock().await;
                *guard = None;
            }
            if !is_silent {
                let conn = state.conn.lock().unwrap();
                db::append_log(
                    &conn,
                    "INFO",
                    "软件更新",
                    "GitHub 仓库暂未发布可用于在线更新的版本（未找到 latest.json）",
                );
            }
            Ok(UpdateCheckResult {
                current_version,
                available: false,
                latest_version: None,
                pub_date: None,
                notes: None,
                release_url: GITHUB_RELEASES_URL.to_string(),
                message: "GitHub 仓库暂未发布可用于在线更新的版本（未找到 latest.json）".to_string(),
            })
        }
        Err(e) => {
            let msg = format_updater_error(&e);
            {
                let conn = state.conn.lock().unwrap();
                db::append_log(&conn, "WARN", "软件更新", &format!("检查更新失败：{}", msg));
            }
            Err(msg)
        }
    }
}

#[tauri::command]
pub async fn download_and_install_update(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let _update_guard = state.update_lock.lock().await;
    let settings = state.settings.lock().unwrap().clone();

    let mut update: Option<Update> = {
        let mut pending = state.pending_update.lock().await;
        pending.take()
    };

    if update.is_none() {
        emit_update_progress(&app, "checking", 0, None, 0, "正在重新核对最新版本信息...");
        let updater = build_updater(&app, &settings, 30)?;
        update = updater
            .check()
            .await
            .map_err(|e| format_updater_error(&e))?;
    }

    let mut update = match update {
        Some(u) => u,
        None => return Err("当前已是最新版本，没有可安装的更新包".to_string()),
    };

    update.timeout = Some(Duration::from_secs(300));
    let target_ver = update.version.clone();

    {
        let conn = state.conn.lock().unwrap();
        db::append_log(
            &conn,
            "INFO",
            "软件更新",
            &format!("开始下载并安装新版本 v{}", target_ver),
        );
    }

    emit_update_progress(
        &app,
        "downloading",
        0,
        None,
        0,
        &format!("正在从 GitHub 下载 v{} 安装包...", target_ver),
    );

    let app_chunk = app.clone();
    let app_finish = app.clone();
    let mut downloaded: u64 = 0;
    let mut last_emit_bytes: u64 = 0;
    let mut last_percent: u8 = 0;

    let res = update
        .download_and_install(
            move |chunk_len, content_length| {
                downloaded = downloaded.saturating_add(chunk_len as u64);
                let pct = calc_download_percent(downloaded, content_length);
                if pct != last_percent || downloaded.saturating_sub(last_emit_bytes) >= 131_072 {
                    last_percent = pct;
                    last_emit_bytes = downloaded;
                    emit_update_progress(
                        &app_chunk,
                        "downloading",
                        downloaded,
                        content_length,
                        pct,
                        &format!("正在下载 v{} 安装包...", target_ver),
                    );
                }
            },
            move || {
                emit_update_progress(
                    &app_finish,
                    "verifying",
                    0,
                    None,
                    100,
                    "下载完成，正在校验签名并启动安装程序，软件将自动重启...",
                );
            },
        )
        .await;

    match res {
        Ok(()) => {
            emit_update_progress(&app, "done", 0, None, 100, "安装程序已启动，即将重启...");
            let conn = state.conn.lock().unwrap();
            db::append_log(&conn, "INFO", "软件更新", "更新包校验通过，已启动安装程序");
            Ok(())
        }
        Err(e) => {
            let msg = format_updater_error(&e);
            emit_update_progress(&app, "error", 0, None, 0, &msg);
            {
                let conn = state.conn.lock().unwrap();
                db::append_log(&conn, "ERROR", "软件更新", &msg);
            }
            Err(msg)
        }
    }
}

#[tauri::command]
pub fn open_releases_page() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", GITHUB_RELEASES_URL])
            .spawn()
            .map_err(|e| format!("打开 GitHub Releases 页面失败: {}", e))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_update_proxy() {
        assert_eq!(parse_update_proxy("system", "").unwrap(), ProxyChoice::System);
        assert_eq!(parse_update_proxy("direct", "").unwrap(), ProxyChoice::Direct);
        assert_eq!(
            parse_update_proxy("custom", "http://127.0.0.1:7890").unwrap(),
            ProxyChoice::Custom(Url::parse("http://127.0.0.1:7890").unwrap())
        );
        assert!(parse_update_proxy("custom", "   ").is_err());
        assert!(parse_update_proxy("custom", "not a url").is_err());
    }

    #[test]
    fn test_calc_download_percent() {
        assert_eq!(calc_download_percent(0, Some(1000)), 0);
        assert_eq!(calc_download_percent(500, Some(1000)), 50);
        assert_eq!(calc_download_percent(1000, Some(1000)), 99);
        assert_eq!(calc_download_percent(2000, Some(1000)), 99);
        assert_eq!(calc_download_percent(500, None), 0);
        assert_eq!(calc_download_percent(500, Some(0)), 0);
    }
}
