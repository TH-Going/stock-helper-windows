use crate::models::{AppSettings, BoardCatalogItem, BoardDailyRecord, LimitPoolRecord};
use anyhow::{anyhow, Context, Result};
use chrono::Local;
use regex::Regex;
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, ACCEPT_LANGUAGE, REFERER, USER_AGENT};
use reqwest::{Client, Proxy};
use serde_json::Value;
use std::collections::HashMap;
use std::time::Duration;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Debug, Clone)]
pub struct IndexKlineBar {
    pub trade_date: String,
    pub close: Option<f64>,
    pub amount_yi: Option<f64>,
    pub pct_change: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct MarketBreadthSnapshot {
    pub up_count: i64,
    pub down_count: i64,
    pub flat_count: i64,
    pub sh_sz_amount_yi: f64,
    pub total_amount_yi: f64,
    pub sh_pct: Option<f64>,
    pub sz_pct: Option<f64>,
    pub bj_pct: Option<f64>,
    pub has_breadth_counts: bool,
}

pub fn build_client(settings: &AppSettings) -> Result<Client> {
    let mut headers = HeaderMap::new();
    headers.insert(USER_AGENT, HeaderValue::from_static(UA));
    headers.insert(REFERER, HeaderValue::from_static("https://data.eastmoney.com/"));
    headers.insert(ACCEPT, HeaderValue::from_static("*/*"));
    headers.insert(
        ACCEPT_LANGUAGE,
        HeaderValue::from_static("zh-CN,zh;q=0.9,en;q=0.8"),
    );

    let mut builder = Client::builder()
        .default_headers(headers)
        .http1_only()
        .timeout(Duration::from_secs(settings.request_timeout_secs.max(5)))
        .connect_timeout(Duration::from_secs(10))
        .gzip(true);

    match settings.proxy_mode.as_str() {
        "system" => {}
        "custom" if !settings.custom_proxy_url.trim().is_empty() => {
            let proxy = Proxy::all(settings.custom_proxy_url.trim())
                .context("自定义代理地址格式无效")?;
            builder = builder.proxy(proxy);
        }
        _ => {
            builder = builder.no_proxy();
        }
    }

    Ok(builder.build()?)
}

fn is_gateway_disconnect(err_text: &str) -> bool {
    let lower = err_text.to_lowercase();
    lower.contains("incompletemessage")
        || lower.contains("unexpectedeof")
        || lower.contains("connection closed")
        || lower.contains("connection reset")
}

async fn get_bytes_with_retry(
    client: &Client,
    url: &str,
    retry_times: usize,
    name: &str,
) -> Result<Vec<u8>> {
    let attempts = retry_times.max(1);
    let mut last_err = String::new();
    for i in 0..attempts {
        match client.get(url).send().await {
            Ok(resp) => {
                let status = resp.status();
                match resp.bytes().await {
                    Ok(bytes) if status.is_success() => return Ok(bytes.to_vec()),
                    Ok(bytes) => {
                        let preview = String::from_utf8_lossy(&bytes);
                        last_err = format!(
                            "HTTP {} ({})",
                            status,
                            preview.chars().take(120).collect::<String>()
                        );
                    }
                    Err(e) => {
                        last_err = format!("读取响应体失败: {:#?}", e);
                    }
                }
            }
            Err(e) => {
                last_err = format!("请求失败: {:#?}", e);
            }
        }
        // 东财网关主动断连限流时最多重试 2 次即快速失败，避免连续撞限流
        if is_gateway_disconnect(&last_err) && i >= 1 {
            break;
        }
        if i + 1 < attempts {
            let backoff_ms = 500_u64 * (1_u64 << i.min(3));
            tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
        }
    }
    Err(anyhow!("{} 请求失败: {}", name, last_err))
}

async fn get_text_with_retry(
    client: &Client,
    url: &str,
    retry_times: usize,
    name: &str,
) -> Result<String> {
    let bytes = get_bytes_with_retry(client, url, retry_times, name).await?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

async fn get_json_with_retry(
    client: &Client,
    url: &str,
    retry_times: usize,
    name: &str,
) -> Result<Value> {
    let text = get_text_with_retry(client, url, retry_times, name).await?;
    let val: Value =
        serde_json::from_str(&text).with_context(|| format!("{} 返回非有效 JSON", name))?;
    Ok(val)
}

fn val_to_f64(v: Option<&Value>) -> Option<f64> {
    let v = v?;
    if let Some(n) = v.as_f64() {
        if n.is_finite() {
            return Some(n);
        }
    }
    if let Some(s) = v.as_str() {
        let trimmed = s.trim();
        if trimmed.is_empty() || trimmed == "-" {
            return None;
        }
        if let Ok(n) = trimmed.parse::<f64>() {
            if n.is_finite() {
                return Some(n);
            }
        }
    }
    None
}

fn val_to_i64(v: Option<&Value>) -> Option<i64> {
    let v = v?;
    if let Some(n) = v.as_i64() {
        return Some(n);
    }
    if let Some(n) = v.as_f64() {
        if n.is_finite() {
            return Some(n.round() as i64);
        }
    }
    if let Some(s) = v.as_str() {
        let trimmed = s.trim();
        if trimmed.is_empty() || trimmed == "-" {
            return None;
        }
        if let Ok(n) = trimmed.parse::<i64>() {
            return Some(n);
        }
    }
    None
}

fn val_to_string(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => {
            if s.trim() == "-" {
                String::new()
            } else {
                s.trim().to_string()
            }
        }
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn to_yi(v: Option<f64>) -> Option<f64> {
    v.map(|x| round2(x / 1e8))
}

fn format_hms(raw: Option<i64>) -> String {
    let Some(n) = raw else {
        return String::new();
    };
    if n <= 0 {
        return String::new();
    }
    let s = format!("{:06}", n);
    if s.len() == 6 {
        format!("{}:{}:{}", &s[0..2], &s[2..4], &s[4..6])
    } else {
        s
    }
}

fn assign_board_ranks(records: &mut [BoardDailyRecord]) {
    let mut pct_indices: Vec<usize> = records
        .iter()
        .enumerate()
        .filter(|(_, r)| r.pct_change.is_some())
        .map(|(i, _)| i)
        .collect();
    pct_indices.sort_by(|&a, &b| {
        records[b]
            .pct_change
            .unwrap_or(-999.0)
            .partial_cmp(&records[a].pct_change.unwrap_or(-999.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for (rank_idx, rec_idx) in pct_indices.into_iter().enumerate() {
        records[rec_idx].pct_rank = Some((rank_idx + 1) as i64);
    }

    let mut fund_indices: Vec<usize> = records
        .iter()
        .enumerate()
        .filter(|(_, r)| r.main_net_inflow.is_some())
        .map(|(i, _)| i)
        .collect();
    fund_indices.sort_by(|&a, &b| {
        records[b]
            .main_net_inflow
            .unwrap_or(-999999.0)
            .partial_cmp(&records[a].main_net_inflow.unwrap_or(-999999.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for (rank_idx, rec_idx) in fund_indices.into_iter().enumerate() {
        records[rec_idx].fund_rank = Some((rank_idx + 1) as i64);
    }
}

/// 东财主源：获取指定指数的历史日K线（交易日历 + 成交额）
pub async fn fetch_index_klines(
    client: &Client,
    secid: &str,
    limit: usize,
    retry_times: usize,
) -> Result<Vec<IndexKlineBar>> {
    let url = format!(
        "https://push2his.eastmoney.com/api/qt/stock/kline/get?secid={}&fields1=f1&fields2=f51,f53,f57,f59&klt=101&fqt=0&end=20500101&lmt={}",
        secid,
        limit.max(1)
    );
    let json = get_json_with_retry(client, &url, retry_times, &format!("东财指数日K({})", secid)).await?;
    let klines = json
        .pointer("/data/klines")
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow!("东财指数日K({}) 缺少 data.klines", secid))?;

    let mut out = Vec::with_capacity(klines.len());
    for item in klines {
        if let Some(line) = item.as_str() {
            let parts: Vec<&str> = line.split(',').collect();
            if parts.len() >= 4 {
                let date = parts[0].trim().to_string();
                let close = parts[1].trim().parse::<f64>().ok();
                let amount_yuan = parts[2].trim().parse::<f64>().ok();
                let pct_change = parts[3].trim().parse::<f64>().ok();
                out.push(IndexKlineBar {
                    trade_date: date,
                    close,
                    amount_yi: amount_yuan.map(|v| round2(v / 1e8)),
                    pct_change,
                });
            }
        }
    }
    Ok(out)
}

/// 兜底源（腾讯日K）：东财 push2his 限流时用于补齐真实交易日历与指数涨跌幅
pub async fn fetch_index_klines_fallback_tencent(
    client: &Client,
    secid: &str,
    limit: usize,
    retry_times: usize,
) -> Result<Vec<IndexKlineBar>> {
    let sym = match secid {
        "1.000001" => "sh000001",
        "0.399001" => "sz399001",
        "0.899050" => "bj899050",
        other => other,
    };
    let req_limit = limit.saturating_add(1).max(2);
    let url = format!(
        "https://web.ifzq.gtimg.cn/appstock/app/fqkline/get?param={},day,,,{},qfq",
        sym, req_limit
    );
    let json = get_json_with_retry(client, &url, retry_times, &format!("腾讯指数日K({})", sym)).await?;
    let arr = json
        .pointer(&format!("/data/{}/day", sym))
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow!("腾讯指数日K({}) 缺少 data.{}.day", sym, sym))?;

    let mut bars = Vec::with_capacity(arr.len());
    let mut prev_close: Option<f64> = None;
    for item in arr {
        let Some(cols) = item.as_array() else {
            continue;
        };
        if cols.len() < 3 {
            continue;
        }
        let date = val_to_string(cols.first());
        let close = val_to_f64(cols.get(2));
        let pct_change = match (prev_close, close) {
            (Some(pc), Some(c)) if pc > 0.0 => Some(round2((c - pc) / pc * 100.0)),
            _ => None,
        };
        if let Some(c) = close {
            prev_close = Some(c);
        }
        if !date.is_empty() {
            bars.push(IndexKlineBar {
                trade_date: date,
                close,
                amount_yi: None,
                pct_change,
            });
        }
    }
    if bars.len() > limit {
        bars = bars.split_off(bars.len() - limit);
    }
    Ok(bars)
}

pub async fn fetch_index_klines_smart(
    client: &Client,
    secid: &str,
    limit: usize,
    settings: &AppSettings,
) -> Result<(Vec<IndexKlineBar>, Option<String>)> {
    match fetch_index_klines(client, secid, limit, settings.retry_times).await {
        Ok(bars) if !bars.is_empty() => Ok((bars, None)),
        Err(em_err) if settings.auto_fallback_on_ratelimit => {
            let bars =
                fetch_index_klines_fallback_tencent(client, secid, limit, settings.retry_times)
                    .await
                    .with_context(|| format!("东财与腾讯日K均失败（东财: {}）", em_err))?;
            Ok((
                bars,
                Some(format!(
                    "东财 push2his({}) 触发限流断连，已自动切换腾讯日K兜底",
                    secid
                )),
            ))
        }
        Err(e) => Err(e),
        Ok(_) => Err(anyhow!("东财指数日K({}) 返回空列表", secid)),
    }
}

/// 东财主源：获取沪深京实时全市场涨跌平家数及成交额
pub async fn fetch_market_breadth(
    client: &Client,
    retry_times: usize,
) -> Result<MarketBreadthSnapshot> {
    let url = "https://push2.eastmoney.com/api/qt/ulist.np/get?fltt=2&secids=1.000001,0.399001,0.899050&fields=f12,f14,f2,f3,f6,f104,f105,f106";
    let json = get_json_with_retry(client, url, retry_times, "东财全市场涨跌家数").await?;
    let diff = json
        .pointer("/data/diff")
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow!("东财全市场涨跌家数缺少 data.diff"))?;

    let mut up_total = 0_i64;
    let mut down_total = 0_i64;
    let mut flat_total = 0_i64;
    let mut sh_amount = 0.0_f64;
    let mut sz_amount = 0.0_f64;
    let mut bj_amount = 0.0_f64;
    let mut sh_pct = None;
    let mut sz_pct = None;
    let mut bj_pct = None;

    for row in diff {
        let code = val_to_string(row.get("f12"));
        let up = val_to_i64(row.get("f104")).unwrap_or(0);
        let down = val_to_i64(row.get("f105")).unwrap_or(0);
        let flat = val_to_i64(row.get("f106")).unwrap_or(0);
        let amt = val_to_f64(row.get("f6")).unwrap_or(0.0);
        let pct = val_to_f64(row.get("f3"));

        up_total += up;
        down_total += down;
        flat_total += flat;

        match code.as_str() {
            "000001" => {
                sh_amount = amt;
                sh_pct = pct;
            }
            "399001" => {
                sz_amount = amt;
                sz_pct = pct;
            }
            "899050" => {
                bj_amount = amt;
                bj_pct = pct;
            }
            _ => {}
        }
    }

    Ok(MarketBreadthSnapshot {
        up_count: up_total,
        down_count: down_total,
        flat_count: flat_total,
        sh_sz_amount_yi: round2((sh_amount + sz_amount) / 1e8),
        total_amount_yi: round2((sh_amount + sz_amount + bj_amount) / 1e8),
        sh_pct,
        sz_pct,
        bj_pct,
        has_breadth_counts: (up_total + down_total + flat_total) > 0,
    })
}

/// 兜底源（腾讯实时指数 + 财联社涨跌分布）：东财 push2 限流时自动启用
pub async fn fetch_market_breadth_fallback(
    client: &Client,
    retry_times: usize,
) -> Result<MarketBreadthSnapshot> {
    let qt_text = get_text_with_retry(
        client,
        "https://qt.gtimg.cn/q=sh000001,sz399001,bj899050",
        retry_times,
        "腾讯实时指数",
    )
    .await?;

    let mut sh_amt_yi = 0.0_f64;
    let mut sz_amt_yi = 0.0_f64;
    let mut bj_amt_yi = 0.0_f64;
    let mut sh_pct = None;
    let mut sz_pct = None;
    let mut bj_pct = None;

    for line in qt_text.lines() {
        let parts: Vec<&str> = line.split('~').collect();
        if parts.len() <= 37 {
            continue;
        }
        let code = parts[2].trim();
        let pct = parts[32].trim().parse::<f64>().ok();
        let amt_wan = parts[37].trim().parse::<f64>().unwrap_or(0.0);
        let amt_yi = amt_wan / 10000.0;
        match code {
            "000001" => {
                sh_amt_yi = amt_yi;
                sh_pct = pct;
            }
            "399001" => {
                sz_amt_yi = amt_yi;
                sz_pct = pct;
            }
            "899050" => {
                bj_amt_yi = amt_yi;
                bj_pct = pct;
            }
            _ => {}
        }
    }

    let mut up_count = 0_i64;
    let mut down_count = 0_i64;
    let mut flat_count = 0_i64;
    let mut has_breadth_counts = false;

    if let Ok(cls_json) = get_json_with_retry(
        client,
        "https://x-quote.cls.cn/v2/quote/a/stock/emotion",
        retry_times,
        "财联社涨跌家数",
    )
    .await
    {
        if let Some(dis) = cls_json.pointer("/data/up_down_dis") {
            let up = val_to_i64(dis.get("rise_num")).unwrap_or(0);
            let down = val_to_i64(dis.get("fall_num")).unwrap_or(0);
            let flat = val_to_i64(dis.get("flat_num")).unwrap_or(0);
            if up + down + flat > 0 {
                up_count = up;
                down_count = down;
                flat_count = flat;
                has_breadth_counts = true;
            }
        }
    }

    Ok(MarketBreadthSnapshot {
        up_count,
        down_count,
        flat_count,
        sh_sz_amount_yi: round2(sh_amt_yi + sz_amt_yi),
        total_amount_yi: round2(sh_amt_yi + sz_amt_yi + bj_amt_yi),
        sh_pct,
        sz_pct,
        bj_pct,
        has_breadth_counts,
    })
}

pub async fn fetch_market_breadth_smart(
    client: &Client,
    settings: &AppSettings,
) -> Result<(MarketBreadthSnapshot, Option<String>)> {
    match fetch_market_breadth(client, settings.retry_times).await {
        Ok(b) => Ok((b, None)),
        Err(em_err) if settings.auto_fallback_on_ratelimit => {
            let b = fetch_market_breadth_fallback(client, settings.retry_times)
                .await
                .with_context(|| format!("东财与兜底市场广度均失败（东财: {}）", em_err))?;
            Ok((
                b,
                Some("东财全市场广度接口限流，已自动切换腾讯实时指数 + 财联社涨跌统计".into()),
            ))
        }
        Err(e) => Err(e),
    }
}

/// 从东方财富板块资金流页面提取官方行业、概念、地域板块 BK 目录
pub async fn fetch_board_catalog(
    client: &Client,
    retry_times: usize,
) -> Result<Vec<BoardCatalogItem>> {
    let html = get_text_with_retry(
        client,
        "https://data.eastmoney.com/bkzj/hy.html",
        retry_times,
        "东方财富板块目录",
    )
    .await?;

    let re_block = Regex::new(r#"(?s)<div class="pop-cont"[^>]*>(.*?)</div>"#)?;
    let re_item = Regex::new(r#"/bkzj/(BK\d{4})\.html"[^>]*>([^<]+)<"#)?;
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let group_names = ["行业", "概念", "地域"];

    let mut out = Vec::new();
    for (idx, cap) in re_block.captures_iter(&html).take(3).enumerate() {
        let sector_type = group_names[idx];
        let body = &cap[1];
        for item_cap in re_item.captures_iter(body) {
            let code = item_cap[1].trim().to_string();
            let name = item_cap[2].trim().to_string();
            if !code.is_empty() && !name.is_empty() {
                out.push(BoardCatalogItem {
                    code,
                    name,
                    sector_type: sector_type.to_string(),
                    updated_at: now.clone(),
                });
            }
        }
    }

    if out.is_empty() {
        return Err(anyhow!("未能在东方财富页面中解析出任何板块代码"));
    }
    Ok(out)
}

/// 东财主源：批量抓取所有板块实时行情与主力资金流
pub async fn fetch_all_board_daily(
    client: &Client,
    trade_date: &str,
    catalog: &[BoardCatalogItem],
    settings: &AppSettings,
) -> Result<Vec<BoardDailyRecord>> {
    if catalog.is_empty() {
        return Ok(Vec::new());
    }

    let mut by_type: HashMap<&str, Vec<&BoardCatalogItem>> = HashMap::new();
    for item in catalog {
        by_type.entry(item.sector_type.as_str()).or_default().push(item);
    }

    let mut all_records = Vec::with_capacity(catalog.len());
    for (sector_type, items) in by_type {
        let name_map: HashMap<&str, &str> = items
            .iter()
            .map(|i| (i.code.as_str(), i.name.as_str()))
            .collect();

        let mut type_records = Vec::with_capacity(items.len());
        for chunk in items.chunks(80) {
            let secids = chunk
                .iter()
                .map(|i| format!("90.{}", i.code))
                .collect::<Vec<_>>()
                .join(",");
            let url = format!(
                "https://push2.eastmoney.com/api/qt/ulist.np/get?fltt=2&secids={}&fields=f12,f14,f2,f3,f6,f8,f62,f184,f104,f105,f128,f136,f140",
                secids
            );
            let json = get_json_with_retry(
                client,
                &url,
                settings.retry_times,
                &format!("东财{}板块批量行情", sector_type),
            )
            .await?;

            if let Some(diff) = json.pointer("/data/diff").and_then(|v| v.as_array()) {
                for row in diff {
                    let code = val_to_string(row.get("f12"));
                    if code.is_empty() {
                        continue;
                    }
                    let mut name = val_to_string(row.get("f14"));
                    if name.is_empty() {
                        if let Some(&n) = name_map.get(code.as_str()) {
                            name = n.to_string();
                        }
                    }
                    type_records.push(BoardDailyRecord {
                        trade_date: trade_date.to_string(),
                        sector_type: sector_type.to_string(),
                        code,
                        name,
                        price: val_to_f64(row.get("f2")),
                        pct_change: val_to_f64(row.get("f3")),
                        main_net_inflow: to_yi(val_to_f64(row.get("f62"))),
                        main_net_ratio: val_to_f64(row.get("f184")),
                        turnover_amount: to_yi(val_to_f64(row.get("f6"))),
                        turnover_rate: val_to_f64(row.get("f8")),
                        up_count: val_to_i64(row.get("f104")),
                        down_count: val_to_i64(row.get("f105")),
                        lead_stock: val_to_string(row.get("f128")),
                        lead_stock_code: val_to_string(row.get("f140")),
                        lead_stock_pct: val_to_f64(row.get("f136")),
                        pct_rank: None,
                        fund_rank: None,
                    });
                }
            }

            if settings.batch_delay_ms > 0 {
                tokio::time::sleep(Duration::from_millis(settings.batch_delay_ms)).await;
            }
        }

        assign_board_ranks(&mut type_records);
        all_records.extend(type_records);
    }

    Ok(all_records)
}

/// 兜底源（新浪板块资金流）：东财 push2 限流时用于补齐行业与概念板块涨跌与主力资金流
pub async fn fetch_board_daily_fallback_sina(
    client: &Client,
    trade_date: &str,
    retry_times: usize,
) -> Result<Vec<BoardDailyRecord>> {
    let mut all_records = Vec::new();
    let specs = [
        ("行业", vec![(0, 1)]),
        ("概念", vec![(1, 1), (1, 2)]),
    ];

    for (sector_type, pages) in specs {
        let mut type_records = Vec::new();
        for (fenlei, page) in pages {
            let url = format!(
                "https://vip.stock.finance.sina.com.cn/quotes_service/api/json_v2.php/MoneyFlow.ssl_bkzj_bk?page={}&num=100&sort=netamount&asc=0&fenlei={}",
                page, fenlei
            );
            let json = get_json_with_retry(
                client,
                &url,
                retry_times,
                &format!("新浪{}资金流(第{}页)", sector_type, page),
            )
            .await?;

            let Some(arr) = json.as_array() else {
                continue;
            };
            for row in arr {
                let code = val_to_string(row.get("category"));
                let name = val_to_string(row.get("name"));
                if code.is_empty() || name.is_empty() {
                    continue;
                }
                let price = val_to_f64(row.get("avg_price")).map(round2);
                let pct_change = val_to_f64(row.get("avg_changeratio")).map(|v| round2(v * 100.0));
                let main_net_inflow = to_yi(val_to_f64(row.get("netamount")));
                let main_net_ratio = val_to_f64(row.get("ratioamount")).map(|v| round2(v * 100.0));
                let in_amt = val_to_f64(row.get("inamount"));
                let out_amt = val_to_f64(row.get("outamount"));
                let turnover_amount = match (in_amt, out_amt) {
                    (Some(a), Some(b)) => Some(round2((a + b) / 1e8)),
                    _ => None,
                };
                let turnover_rate = val_to_f64(row.get("turnover")).map(|v| round2(v / 100.0));
                let lead_stock = val_to_string(row.get("ts_name"));
                let lead_stock_code = val_to_string(row.get("ts_symbol"));
                let lead_stock_pct = val_to_f64(row.get("ts_changeratio")).map(|v| round2(v * 100.0));

                type_records.push(BoardDailyRecord {
                    trade_date: trade_date.to_string(),
                    sector_type: sector_type.to_string(),
                    code,
                    name,
                    price,
                    pct_change,
                    main_net_inflow,
                    main_net_ratio,
                    turnover_amount,
                    turnover_rate,
                    up_count: None,
                    down_count: None,
                    lead_stock,
                    lead_stock_code,
                    lead_stock_pct,
                    pct_rank: None,
                    fund_rank: None,
                });
            }
        }
        assign_board_ranks(&mut type_records);
        all_records.extend(type_records);
    }

    if all_records.is_empty() {
        return Err(anyhow!("新浪兜底板块资金流返回为空"));
    }
    Ok(all_records)
}

pub async fn fetch_all_board_daily_smart(
    client: &Client,
    trade_date: &str,
    catalog: &[BoardCatalogItem],
    settings: &AppSettings,
) -> Result<(Vec<BoardDailyRecord>, Option<String>)> {
    match fetch_all_board_daily(client, trade_date, catalog, settings).await {
        Ok(list) if !list.is_empty() => Ok((list, None)),
        Err(em_err) if settings.auto_fallback_on_ratelimit => {
            let list = fetch_board_daily_fallback_sina(client, trade_date, settings.retry_times)
                .await
                .with_context(|| format!("东财与新浪板块行情均失败（东财: {}）", em_err))?;
            Ok((
                list,
                Some("东财 push2 板块接口触发限流，已自动切换新浪行业/概念资金流兜底".into()),
            ))
        }
        Err(e) => Err(e),
        Ok(_) => Err(anyhow!("东财板块接口返回为空")),
    }
}

/// 东财官方直连：抓取指定交易日涨停池 / 跌停池 / 炸板池
pub async fn fetch_limit_pools(
    client: &Client,
    trade_date: &str,
    retry_times: usize,
) -> (Vec<LimitPoolRecord>, Vec<LimitPoolRecord>, Vec<LimitPoolRecord>, Vec<String>) {
    let date_compact = trade_date.replace('-', "");
    let mut warnings = Vec::new();

    let zt_url = format!(
        "https://push2ex.eastmoney.com/getTopicZTPool?ut=7eea3edcaed734bea9cbfc24409ed989&dpt=wz.ztzt&Pageindex=0&pagesize=500&sort=fbt:asc&date={}",
        date_compact
    );
    let dt_url = format!(
        "https://push2ex.eastmoney.com/getTopicDTPool?ut=7eea3edcaed734bea9cbfc24409ed989&dpt=wz.ztzt&Pageindex=0&pagesize=500&sort=fund:asc&date={}",
        date_compact
    );
    let zb_url = format!(
        "https://push2ex.eastmoney.com/getTopicZBPool?ut=7eea3edcaed734bea9cbfc24409ed989&dpt=wz.ztzt&Pageindex=0&pagesize=500&sort=fbt:asc&date={}",
        date_compact
    );

    let zt = match parse_limit_pool(client, &zt_url, trade_date, "ZT", retry_times, "东财涨停池").await {
        Ok(list) => list,
        Err(e) => {
            warnings.push(format!("{} 涨停池获取失败: {}", trade_date, e));
            Vec::new()
        }
    };

    let dt = match parse_limit_pool(client, &dt_url, trade_date, "DT", retry_times, "东财跌停池").await {
        Ok(list) => list,
        Err(e) => {
            warnings.push(format!("{} 跌停池获取失败: {}", trade_date, e));
            Vec::new()
        }
    };

    let zb = match parse_limit_pool(client, &zb_url, trade_date, "ZB", retry_times, "东财炸板池").await {
        Ok(list) => list,
        Err(e) => {
            warnings.push(format!("{} 炸板池获取失败: {}", trade_date, e));
            Vec::new()
        }
    };

    (zt, dt, zb, warnings)
}

async fn parse_limit_pool(
    client: &Client,
    url: &str,
    trade_date: &str,
    pool_type: &str,
    retry_times: usize,
    name: &str,
) -> Result<Vec<LimitPoolRecord>> {
    let json = get_json_with_retry(client, url, retry_times, name).await?;
    let Some(data) = json.get("data").filter(|d| !d.is_null()) else {
        return Ok(Vec::new());
    };
    let Some(pool) = data.get("pool").and_then(|v| v.as_array()) else {
        return Ok(Vec::new());
    };

    let mut out = Vec::with_capacity(pool.len());
    for item in pool {
        let code = val_to_string(item.get("c"));
        let stock_name = val_to_string(item.get("n"));
        if code.is_empty() {
            continue;
        }
        let price = val_to_f64(item.get("p")).map(|p| round2(p / 1000.0));
        let pct_change = val_to_f64(item.get("zdp")).map(round2);
        let turnover_amount = to_yi(val_to_f64(item.get("amount")));
        let market_cap = to_yi(val_to_f64(item.get("ltsz")));
        let turnover_rate = val_to_f64(item.get("hs")).map(round2);
        let seal_amount = to_yi(val_to_f64(item.get("fund")));
        let first_limit_time = format_hms(val_to_i64(item.get("fbt")));
        let last_limit_time = format_hms(val_to_i64(item.get("lbt")));
        let industry = val_to_string(item.get("hybk"));

        let (continuous_days, open_times, zttj) = match pool_type {
            "ZT" => {
                let lbc = val_to_i64(item.get("lbc")).unwrap_or(1);
                let zbc = val_to_i64(item.get("zbc")).unwrap_or(0);
                let tj = if let Some(obj) = item.get("zttj") {
                    let days = val_to_i64(obj.get("days")).unwrap_or(0);
                    let ct = val_to_i64(obj.get("ct")).unwrap_or(0);
                    if days > 0 && ct > 0 {
                        format!("{}天{}板", days, ct)
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                };
                (lbc, zbc, tj)
            }
            "DT" => {
                let days = val_to_i64(item.get("days")).unwrap_or(1);
                let oc = val_to_i64(item.get("oc")).unwrap_or(0);
                (days, oc, String::new())
            }
            _ => {
                let zbc = val_to_i64(item.get("zbc")).unwrap_or(1);
                let tj = if let Some(obj) = item.get("zttj") {
                    let days = val_to_i64(obj.get("days")).unwrap_or(0);
                    let ct = val_to_i64(obj.get("ct")).unwrap_or(0);
                    if days > 0 && ct > 0 {
                        format!("{}天{}板", days, ct)
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                };
                (0, zbc, tj)
            }
        };

        out.push(LimitPoolRecord {
            trade_date: trade_date.to_string(),
            pool_type: pool_type.to_string(),
            code,
            name: stock_name,
            price,
            pct_change,
            turnover_amount,
            market_cap,
            turnover_rate,
            seal_amount,
            first_limit_time,
            last_limit_time,
            open_times,
            continuous_days,
            industry,
            zttj,
        });
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "需要联网测试：验证东财主源 + 限流兜底链路 + 东财涨跌停池"]
    async fn test_live_eastmoney_apis() {
        let settings = AppSettings::default();
        let client = build_client(&settings).unwrap();

        let (sh_klines, w1) = fetch_index_klines_smart(&client, "1.000001", 10, &settings)
            .await
            .unwrap();
        println!("日历条数={}, warning={:?}", sh_klines.len(), w1);
        assert!(!sh_klines.is_empty());
        let latest_date = sh_klines.last().unwrap().trade_date.clone();

        let (breadth, w2) = fetch_market_breadth_smart(&client, &settings).await.unwrap();
        println!(
            "广度: up={}, down={}, sh_sz={}亿, warning={:?}",
            breadth.up_count, breadth.down_count, breadth.sh_sz_amount_yi, w2
        );
        assert!(breadth.sh_sz_amount_yi > 1000.0);

        let catalog = fetch_board_catalog(&client, 2).await.unwrap();
        println!("东财官方板块目录总数={}", catalog.len());
        assert!(catalog.iter().any(|c| c.sector_type == "行业"));
        assert!(catalog.iter().any(|c| c.sector_type == "概念"));

        let small_cat: Vec<_> = catalog.into_iter().take(40).collect();
        let (boards, w3) =
            fetch_all_board_daily_smart(&client, &latest_date, &small_cat, &settings)
                .await
                .unwrap();
        println!("板块行情条数={}, warning={:?}", boards.len(), w3);
        assert!(!boards.is_empty());
        assert!(boards.iter().any(|b| b.sector_type == "行业"));

        let (zt, dt, zb, w4) = fetch_limit_pools(&client, &latest_date, 2).await;
        println!(
            "{} 涨停={}, 跌停={}, 炸板={}, warnings={:?}",
            latest_date,
            zt.len(),
            dt.len(),
            zb.len(),
            w4
        );
        assert!(!zt.is_empty());
    }
}
