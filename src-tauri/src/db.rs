use crate::models::{
    AppLogRecord, BoardCatalogItem, BoardDailyRecord, HotTrackingRecord, IntradayBoardSnapRecord,
    IntradaySnapshotRecord, LimitPoolRecord, SentimentDailyRecord, StorageStats,
};
use anyhow::Result;
use chrono::Local;
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashSet;
use std::path::Path;

pub fn init_db(db_path: &Path) -> Result<(Connection, bool)> {
    let conn = Connection::open(db_path)?;
    conn.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA foreign_keys = ON;

        CREATE TABLE IF NOT EXISTS trade_calendar (
            trade_date TEXT PRIMARY KEY
        );

        CREATE TABLE IF NOT EXISTS board_catalog (
            code TEXT NOT NULL,
            name TEXT NOT NULL,
            sector_type TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            PRIMARY KEY (code, sector_type)
        );

        CREATE TABLE IF NOT EXISTS board_daily (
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
        CREATE INDEX IF NOT EXISTS idx_board_daily_date_type
            ON board_daily (trade_date, sector_type);
        CREATE INDEX IF NOT EXISTS idx_board_daily_code_date
            ON board_daily (code, trade_date);

        CREATE TABLE IF NOT EXISTS limit_pool_daily (
            trade_date TEXT NOT NULL,
            pool_type TEXT NOT NULL,
            code TEXT NOT NULL,
            name TEXT NOT NULL,
            price REAL,
            pct_change REAL,
            turnover_amount REAL,
            market_cap REAL,
            turnover_rate REAL,
            seal_amount REAL,
            first_limit_time TEXT NOT NULL DEFAULT '',
            last_limit_time TEXT NOT NULL DEFAULT '',
            open_times INTEGER NOT NULL DEFAULT 0,
            continuous_days INTEGER NOT NULL DEFAULT 0,
            industry TEXT NOT NULL DEFAULT '',
            zttj TEXT NOT NULL DEFAULT '',
            PRIMARY KEY (trade_date, pool_type, code)
        );
        CREATE INDEX IF NOT EXISTS idx_limit_pool_date_type
            ON limit_pool_daily (trade_date, pool_type);

        CREATE TABLE IF NOT EXISTS sentiment_daily (
            trade_date TEXT PRIMARY KEY,
            zt_count INTEGER,
            dt_count INTEGER,
            zb_count INTEGER,
            zb_rate REAL,
            max_height INTEGER,
            max_height_stocks TEXT NOT NULL DEFAULT '',
            first_board_count INTEGER,
            multi_board_count INTEGER,
            up_count INTEGER,
            down_count INTEGER,
            flat_count INTEGER,
            sh_sz_amount REAL,
            total_amount REAL,
            sh_pct REAL,
            sz_pct REAL,
            bj_pct REAL,
            sentiment_score REAL,
            sentiment_label TEXT NOT NULL DEFAULT '',
            is_backfill INTEGER NOT NULL DEFAULT 0,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS hot_tracking (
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

        CREATE TABLE IF NOT EXISTS intraday_snapshots (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            trade_date TEXT NOT NULL,
            captured_at TEXT NOT NULL,
            captured_time TEXT NOT NULL,
            zt_count INTEGER,
            dt_count INTEGER,
            zb_count INTEGER,
            zb_rate REAL,
            max_height INTEGER,
            up_count INTEGER,
            down_count INTEGER,
            flat_count INTEGER,
            sh_sz_amount REAL,
            total_amount REAL,
            sh_pct REAL,
            sz_pct REAL,
            bj_pct REAL,
            sentiment_score REAL,
            sentiment_label TEXT NOT NULL DEFAULT '',
            source_note TEXT NOT NULL DEFAULT ''
        );
        CREATE INDEX IF NOT EXISTS idx_intraday_snap_date
            ON intraday_snapshots (trade_date, captured_at);

        CREATE TABLE IF NOT EXISTS intraday_board_snapshots (
            snapshot_id INTEGER NOT NULL,
            trade_date TEXT NOT NULL,
            sector_type TEXT NOT NULL,
            code TEXT NOT NULL,
            name TEXT NOT NULL,
            pct_change REAL,
            main_net_inflow REAL,
            turnover_amount REAL,
            lead_stock TEXT NOT NULL DEFAULT '',
            pct_rank INTEGER,
            fund_rank INTEGER,
            PRIMARY KEY (snapshot_id, sector_type, code),
            FOREIGN KEY (snapshot_id) REFERENCES intraday_snapshots(id) ON DELETE CASCADE
        );
        CREATE INDEX IF NOT EXISTS idx_intraday_board_snap_id
            ON intraday_board_snapshots (snapshot_id, sector_type);

        CREATE TABLE IF NOT EXISTS app_logs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            created_at TEXT NOT NULL,
            level TEXT NOT NULL,
            module TEXT NOT NULL,
            message TEXT NOT NULL
        );
        ",
    )?;

    let migrated = ensure_hot_tracking_columns(&conn)?;
    Ok((conn, migrated))
}

fn ensure_hot_tracking_columns(conn: &Connection) -> Result<bool> {
    let mut stmt = conn.prepare("PRAGMA table_info(hot_tracking)")?;
    let cols_iter = stmt.query_map([], |r| r.get::<_, String>(1))?;
    let mut existing = HashSet::new();
    for c in cols_iter {
        existing.insert(c?);
    }

    let mut migrated = false;
    let additions = [
        ("best_rank", "ALTER TABLE hot_tracking ADD COLUMN best_rank INTEGER"),
        ("resonance_hits", "ALTER TABLE hot_tracking ADD COLUMN resonance_hits INTEGER NOT NULL DEFAULT 0"),
        ("is_today_resonance", "ALTER TABLE hot_tracking ADD COLUMN is_today_resonance INTEGER NOT NULL DEFAULT 0"),
        ("hit_sources", "ALTER TABLE hot_tracking ADD COLUMN hit_sources TEXT NOT NULL DEFAULT ''"),
    ];
    for (col, sql) in additions {
        if !existing.contains(col) {
            conn.execute(sql, [])?;
            migrated = true;
        }
    }
    Ok(migrated)
}

pub fn append_log(conn: &Connection, level: &str, module: &str, message: &str) {
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let _ = conn.execute(
        "INSERT INTO app_logs (created_at, level, module, message) VALUES (?1, ?2, ?3, ?4)",
        params![now, level, module, message],
    );
    let _ = conn.execute(
        "DELETE FROM app_logs WHERE id NOT IN (SELECT id FROM app_logs ORDER BY id DESC LIMIT 2000)",
        [],
    );
}

pub fn list_logs(conn: &Connection, limit: usize) -> Result<Vec<AppLogRecord>> {
    let mut stmt = conn.prepare(
        "SELECT id, created_at, level, module, message FROM app_logs ORDER BY id DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map(params![limit as i64], |r| {
        Ok(AppLogRecord {
            id: r.get(0)?,
            created_at: r.get(1)?,
            level: r.get(2)?,
            module: r.get(3)?,
            message: r.get(4)?,
        })
    })?;
    let mut res = Vec::new();
    for item in rows {
        res.push(item?);
    }
    Ok(res)
}

pub fn clear_logs(conn: &Connection) -> Result<()> {
    conn.execute("DELETE FROM app_logs", [])?;
    Ok(())
}

pub fn save_trade_calendar(conn: &mut Connection, dates: &[String]) -> Result<()> {
    let tx = conn.transaction()?;
    {
        let mut stmt =
            tx.prepare("INSERT OR IGNORE INTO trade_calendar (trade_date) VALUES (?1)")?;
        for d in dates {
            stmt.execute(params![d])?;
        }
    }
    tx.commit()?;
    Ok(())
}

pub fn get_trade_calendar(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT trade_date FROM trade_calendar ORDER BY trade_date ASC")?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn save_board_catalog(conn: &mut Connection, items: &[BoardCatalogItem]) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM board_catalog", [])?;
    {
        let mut stmt = tx.prepare(
            "INSERT OR REPLACE INTO board_catalog (code, name, sector_type, updated_at) VALUES (?1, ?2, ?3, ?4)",
        )?;
        for item in items {
            stmt.execute(params![
                item.code,
                item.name,
                item.sector_type,
                item.updated_at
            ])?;
        }
    }
    tx.commit()?;
    Ok(())
}

pub fn load_board_catalog(
    conn: &Connection,
    include_region: bool,
) -> Result<Vec<BoardCatalogItem>> {
    let sql = if include_region {
        "SELECT code, name, sector_type, updated_at FROM board_catalog ORDER BY sector_type, code"
    } else {
        "SELECT code, name, sector_type, updated_at FROM board_catalog WHERE sector_type IN ('行业', '概念') ORDER BY sector_type, code"
    };
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([], |r| {
        Ok(BoardCatalogItem {
            code: r.get(0)?,
            name: r.get(1)?,
            sector_type: r.get(2)?,
            updated_at: r.get(3)?,
        })
    })?;
    let mut res = Vec::new();
    for r in rows {
        res.push(r?);
    }
    Ok(res)
}

pub fn get_catalog_latest_update(conn: &Connection) -> Result<Option<String>> {
    let res = conn
        .query_row("SELECT MAX(updated_at) FROM board_catalog", [], |r| {
            r.get::<_, Option<String>>(0)
        })
        .optional()?
        .flatten();
    Ok(res)
}

pub fn replace_board_daily_for_date(
    conn: &mut Connection,
    trade_date: &str,
    records: &[BoardDailyRecord],
) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute(
        "DELETE FROM board_daily WHERE trade_date = ?1",
        params![trade_date],
    )?;
    {
        let mut stmt = tx.prepare(
            "INSERT INTO board_daily (
                trade_date, sector_type, code, name, price, pct_change, main_net_inflow,
                main_net_ratio, turnover_amount, turnover_rate, up_count, down_count,
                lead_stock, lead_stock_code, lead_stock_pct, pct_rank, fund_rank
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
        )?;
        for rec in records {
            stmt.execute(params![
                rec.trade_date,
                rec.sector_type,
                rec.code,
                rec.name,
                rec.price,
                rec.pct_change,
                rec.main_net_inflow,
                rec.main_net_ratio,
                rec.turnover_amount,
                rec.turnover_rate,
                rec.up_count,
                rec.down_count,
                rec.lead_stock,
                rec.lead_stock_code,
                rec.lead_stock_pct,
                rec.pct_rank,
                rec.fund_rank,
            ])?;
        }
    }
    tx.commit()?;
    Ok(())
}

pub fn get_board_daily(
    conn: &Connection,
    trade_date: &str,
    sector_type: Option<&str>,
) -> Result<Vec<BoardDailyRecord>> {
    let mut res = Vec::new();
    let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<BoardDailyRecord> {
        Ok(BoardDailyRecord {
            trade_date: r.get(0)?,
            sector_type: r.get(1)?,
            code: r.get(2)?,
            name: r.get(3)?,
            price: r.get(4)?,
            pct_change: r.get(5)?,
            main_net_inflow: r.get(6)?,
            main_net_ratio: r.get(7)?,
            turnover_amount: r.get(8)?,
            turnover_rate: r.get(9)?,
            up_count: r.get(10)?,
            down_count: r.get(11)?,
            lead_stock: r.get(12)?,
            lead_stock_code: r.get(13)?,
            lead_stock_pct: r.get(14)?,
            pct_rank: r.get(15)?,
            fund_rank: r.get(16)?,
        })
    };

    if let Some(st) = sector_type.filter(|s| !s.is_empty() && *s != "全部") {
        let mut stmt = conn.prepare(
            "SELECT trade_date, sector_type, code, name, price, pct_change, main_net_inflow,
                    main_net_ratio, turnover_amount, turnover_rate, up_count, down_count,
                    lead_stock, lead_stock_code, lead_stock_pct, pct_rank, fund_rank
             FROM board_daily
             WHERE trade_date = ?1 AND sector_type = ?2
             ORDER BY COALESCE(pct_change, -999.0) DESC",
        )?;
        let rows = stmt.query_map(params![trade_date, st], map_row)?;
        for r in rows {
            res.push(r?);
        }
    } else {
        let mut stmt = conn.prepare(
            "SELECT trade_date, sector_type, code, name, price, pct_change, main_net_inflow,
                    main_net_ratio, turnover_amount, turnover_rate, up_count, down_count,
                    lead_stock, lead_stock_code, lead_stock_pct, pct_rank, fund_rank
             FROM board_daily
             WHERE trade_date = ?1
             ORDER BY COALESCE(pct_change, -999.0) DESC",
        )?;
        let rows = stmt.query_map(params![trade_date], map_row)?;
        for r in rows {
            res.push(r?);
        }
    }
    Ok(res)
}

pub fn get_board_history(
    conn: &Connection,
    code: &str,
    sector_type: &str,
    limit: usize,
) -> Result<Vec<BoardDailyRecord>> {
    let mut stmt = conn.prepare(
        "SELECT trade_date, sector_type, code, name, price, pct_change, main_net_inflow,
                main_net_ratio, turnover_amount, turnover_rate, up_count, down_count,
                lead_stock, lead_stock_code, lead_stock_pct, pct_rank, fund_rank
         FROM board_daily
         WHERE code = ?1 AND sector_type = ?2
         ORDER BY trade_date DESC
         LIMIT ?3",
    )?;
    let rows = stmt.query_map(params![code, sector_type, limit as i64], |r| {
        Ok(BoardDailyRecord {
            trade_date: r.get(0)?,
            sector_type: r.get(1)?,
            code: r.get(2)?,
            name: r.get(3)?,
            price: r.get(4)?,
            pct_change: r.get(5)?,
            main_net_inflow: r.get(6)?,
            main_net_ratio: r.get(7)?,
            turnover_amount: r.get(8)?,
            turnover_rate: r.get(9)?,
            up_count: r.get(10)?,
            down_count: r.get(11)?,
            lead_stock: r.get(12)?,
            lead_stock_code: r.get(13)?,
            lead_stock_pct: r.get(14)?,
            pct_rank: r.get(15)?,
            fund_rank: r.get(16)?,
        })
    })?;
    let mut res = Vec::new();
    for r in rows {
        res.push(r?);
    }
    res.reverse();
    Ok(res)
}

pub fn replace_limit_pool_for_date(
    conn: &mut Connection,
    trade_date: &str,
    records: &[LimitPoolRecord],
) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute(
        "DELETE FROM limit_pool_daily WHERE trade_date = ?1",
        params![trade_date],
    )?;
    {
        let mut stmt = tx.prepare(
            "INSERT INTO limit_pool_daily (
                trade_date, pool_type, code, name, price, pct_change, turnover_amount,
                market_cap, turnover_rate, seal_amount, first_limit_time, last_limit_time,
                open_times, continuous_days, industry, zttj
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
        )?;
        for rec in records {
            stmt.execute(params![
                rec.trade_date,
                rec.pool_type,
                rec.code,
                rec.name,
                rec.price,
                rec.pct_change,
                rec.turnover_amount,
                rec.market_cap,
                rec.turnover_rate,
                rec.seal_amount,
                rec.first_limit_time,
                rec.last_limit_time,
                rec.open_times,
                rec.continuous_days,
                rec.industry,
                rec.zttj,
            ])?;
        }
    }
    tx.commit()?;
    Ok(())
}

pub fn get_limit_pool(
    conn: &Connection,
    trade_date: &str,
    pool_type: &str,
) -> Result<Vec<LimitPoolRecord>> {
    let mut stmt = conn.prepare(
        "SELECT trade_date, pool_type, code, name, price, pct_change, turnover_amount,
                market_cap, turnover_rate, seal_amount, first_limit_time, last_limit_time,
                open_times, continuous_days, industry, zttj
         FROM limit_pool_daily
         WHERE trade_date = ?1 AND pool_type = ?2
         ORDER BY continuous_days DESC, first_limit_time ASC, code ASC",
    )?;
    let rows = stmt.query_map(params![trade_date, pool_type], |r| {
        Ok(LimitPoolRecord {
            trade_date: r.get(0)?,
            pool_type: r.get(1)?,
            code: r.get(2)?,
            name: r.get(3)?,
            price: r.get(4)?,
            pct_change: r.get(5)?,
            turnover_amount: r.get(6)?,
            market_cap: r.get(7)?,
            turnover_rate: r.get(8)?,
            seal_amount: r.get(9)?,
            first_limit_time: r.get(10)?,
            last_limit_time: r.get(11)?,
            open_times: r.get(12)?,
            continuous_days: r.get(13)?,
            industry: r.get(14)?,
            zttj: r.get(15)?,
        })
    })?;
    let mut res = Vec::new();
    for r in rows {
        res.push(r?);
    }
    Ok(res)
}

pub fn upsert_sentiment(conn: &Connection, rec: &SentimentDailyRecord) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO sentiment_daily (
            trade_date, zt_count, dt_count, zb_count, zb_rate, max_height, max_height_stocks,
            first_board_count, multi_board_count, up_count, down_count, flat_count,
            sh_sz_amount, total_amount, sh_pct, sz_pct, bj_pct,
            sentiment_score, sentiment_label, is_backfill, updated_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21)",
        params![
            rec.trade_date,
            rec.zt_count,
            rec.dt_count,
            rec.zb_count,
            rec.zb_rate,
            rec.max_height,
            rec.max_height_stocks,
            rec.first_board_count,
            rec.multi_board_count,
            rec.up_count,
            rec.down_count,
            rec.flat_count,
            rec.sh_sz_amount,
            rec.total_amount,
            rec.sh_pct,
            rec.sz_pct,
            rec.bj_pct,
            rec.sentiment_score,
            rec.sentiment_label,
            if rec.is_backfill { 1 } else { 0 },
            rec.updated_at,
        ],
    )?;
    Ok(())
}

pub fn get_sentiment_by_date(
    conn: &Connection,
    trade_date: &str,
) -> Result<Option<SentimentDailyRecord>> {
    let mut stmt = conn.prepare(
        "SELECT trade_date, zt_count, dt_count, zb_count, zb_rate, max_height, max_height_stocks,
                first_board_count, multi_board_count, up_count, down_count, flat_count,
                sh_sz_amount, total_amount, sh_pct, sz_pct, bj_pct,
                sentiment_score, sentiment_label, is_backfill, updated_at
         FROM sentiment_daily WHERE trade_date = ?1",
    )?;
    let res = stmt
        .query_row(params![trade_date], |r| {
            Ok(SentimentDailyRecord {
                trade_date: r.get(0)?,
                zt_count: r.get(1)?,
                dt_count: r.get(2)?,
                zb_count: r.get(3)?,
                zb_rate: r.get(4)?,
                max_height: r.get(5)?,
                max_height_stocks: r.get(6)?,
                first_board_count: r.get(7)?,
                multi_board_count: r.get(8)?,
                up_count: r.get(9)?,
                down_count: r.get(10)?,
                flat_count: r.get(11)?,
                sh_sz_amount: r.get(12)?,
                total_amount: r.get(13)?,
                sh_pct: r.get(14)?,
                sz_pct: r.get(15)?,
                bj_pct: r.get(16)?,
                sentiment_score: r.get(17)?,
                sentiment_label: r.get(18)?,
                is_backfill: r.get::<_, i64>(19)? != 0,
                updated_at: r.get(20)?,
            })
        })
        .optional()?;
    Ok(res)
}

pub fn list_sentiments(conn: &Connection) -> Result<Vec<SentimentDailyRecord>> {
    let mut stmt = conn.prepare(
        "SELECT trade_date, zt_count, dt_count, zb_count, zb_rate, max_height, max_height_stocks,
                first_board_count, multi_board_count, up_count, down_count, flat_count,
                sh_sz_amount, total_amount, sh_pct, sz_pct, bj_pct,
                sentiment_score, sentiment_label, is_backfill, updated_at
         FROM sentiment_daily
         ORDER BY trade_date ASC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(SentimentDailyRecord {
            trade_date: r.get(0)?,
            zt_count: r.get(1)?,
            dt_count: r.get(2)?,
            zb_count: r.get(3)?,
            zb_rate: r.get(4)?,
            max_height: r.get(5)?,
            max_height_stocks: r.get(6)?,
            first_board_count: r.get(7)?,
            multi_board_count: r.get(8)?,
            up_count: r.get(9)?,
            down_count: r.get(10)?,
            flat_count: r.get(11)?,
            sh_sz_amount: r.get(12)?,
            total_amount: r.get(13)?,
            sh_pct: r.get(14)?,
            sz_pct: r.get(15)?,
            bj_pct: r.get(16)?,
            sentiment_score: r.get(17)?,
            sentiment_label: r.get(18)?,
            is_backfill: r.get::<_, i64>(19)? != 0,
            updated_at: r.get(20)?,
        })
    })?;
    let mut res = Vec::new();
    for r in rows {
        res.push(r?);
    }
    Ok(res)
}

pub fn list_available_dates(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT trade_date FROM (
            SELECT trade_date FROM sentiment_daily
            UNION
            SELECT trade_date FROM board_daily
            UNION
            SELECT trade_date FROM limit_pool_daily
        ) ORDER BY trade_date DESC",
    )?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    let mut res = Vec::new();
    for r in rows {
        res.push(r?);
    }
    Ok(res)
}

pub fn replace_hot_tracking(conn: &mut Connection, records: &[HotTrackingRecord]) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM hot_tracking", [])?;
    {
        let mut stmt = tx.prepare(
            "INSERT INTO hot_tracking (
                board_key, code, name, sector_type, first_date, last_date,
                current_streak, max_streak, total_hits, recent_5d_hits, stage,
                latest_pct, latest_net_inflow, is_today_hit,
                best_rank, resonance_hits, is_today_resonance, hit_sources
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
        )?;
        for rec in records {
            stmt.execute(params![
                rec.board_key,
                rec.code,
                rec.name,
                rec.sector_type,
                rec.first_date,
                rec.last_date,
                rec.current_streak,
                rec.max_streak,
                rec.total_hits,
                rec.recent_5d_hits,
                rec.stage,
                rec.latest_pct,
                rec.latest_net_inflow,
                if rec.is_today_hit { 1 } else { 0 },
                rec.best_rank,
                rec.resonance_hits,
                if rec.is_today_resonance { 1 } else { 0 },
                rec.hit_sources,
            ])?;
        }
    }
    tx.commit()?;
    Ok(())
}

pub fn get_hot_tracking(
    conn: &Connection,
    sector_type: Option<&str>,
) -> Result<Vec<HotTrackingRecord>> {
    let mut res = Vec::new();
    let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<HotTrackingRecord> {
        Ok(HotTrackingRecord {
            board_key: r.get(0)?,
            code: r.get(1)?,
            name: r.get(2)?,
            sector_type: r.get(3)?,
            first_date: r.get(4)?,
            last_date: r.get(5)?,
            current_streak: r.get(6)?,
            max_streak: r.get(7)?,
            total_hits: r.get(8)?,
            recent_5d_hits: r.get(9)?,
            stage: r.get(10)?,
            latest_pct: r.get(11)?,
            latest_net_inflow: r.get(12)?,
            is_today_hit: r.get::<_, i64>(13)? != 0,
            best_rank: r.get(14)?,
            resonance_hits: r.get(15)?,
            is_today_resonance: r.get::<_, i64>(16)? != 0,
            hit_sources: r.get(17)?,
        })
    };

    let order_clause = "ORDER BY is_today_hit DESC, is_today_resonance DESC, current_streak DESC, COALESCE(best_rank, 999) ASC, recent_5d_hits DESC, total_hits DESC, last_date DESC";

    if let Some(st) = sector_type.filter(|s| !s.is_empty() && *s != "全部") {
        let sql = format!(
            "SELECT board_key, code, name, sector_type, first_date, last_date,
                    current_streak, max_streak, total_hits, recent_5d_hits, stage,
                    latest_pct, latest_net_inflow, is_today_hit,
                    best_rank, resonance_hits, is_today_resonance, hit_sources
             FROM hot_tracking
             WHERE sector_type = ?1
             {}",
            order_clause
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params![st], map_row)?;
        for r in rows {
            res.push(r?);
        }
    } else {
        let sql = format!(
            "SELECT board_key, code, name, sector_type, first_date, last_date,
                    current_streak, max_streak, total_hits, recent_5d_hits, stage,
                    latest_pct, latest_net_inflow, is_today_hit,
                    best_rank, resonance_hits, is_today_resonance, hit_sources
             FROM hot_tracking
             {}",
            order_clause
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], map_row)?;
        for r in rows {
            res.push(r?);
        }
    }
    Ok(res)
}

pub fn insert_intraday_snapshot(
    conn: &mut Connection,
    snap: &IntradaySnapshotRecord,
    boards: &[IntradayBoardSnapRecord],
    max_per_day: usize,
) -> Result<i64> {
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO intraday_snapshots (
            trade_date, captured_at, captured_time, zt_count, dt_count, zb_count, zb_rate,
            max_height, up_count, down_count, flat_count, sh_sz_amount, total_amount,
            sh_pct, sz_pct, bj_pct, sentiment_score, sentiment_label, source_note
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
        params![
            snap.trade_date,
            snap.captured_at,
            snap.captured_time,
            snap.zt_count,
            snap.dt_count,
            snap.zb_count,
            snap.zb_rate,
            snap.max_height,
            snap.up_count,
            snap.down_count,
            snap.flat_count,
            snap.sh_sz_amount,
            snap.total_amount,
            snap.sh_pct,
            snap.sz_pct,
            snap.bj_pct,
            snap.sentiment_score,
            snap.sentiment_label,
            snap.source_note,
        ],
    )?;
    let snapshot_id = tx.last_insert_rowid();

    {
        let mut stmt = tx.prepare(
            "INSERT OR REPLACE INTO intraday_board_snapshots (
                snapshot_id, trade_date, sector_type, code, name, pct_change,
                main_net_inflow, turnover_amount, lead_stock, pct_rank, fund_rank
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        )?;
        for b in boards {
            stmt.execute(params![
                snapshot_id,
                snap.trade_date,
                b.sector_type,
                b.code,
                b.name,
                b.pct_change,
                b.main_net_inflow,
                b.turnover_amount,
                b.lead_stock,
                b.pct_rank,
                b.fund_rank,
            ])?;
        }
    }

    if max_per_day > 0 {
        tx.execute(
            "DELETE FROM intraday_snapshots
             WHERE trade_date = ?1
               AND id NOT IN (
                   SELECT id FROM intraday_snapshots
                   WHERE trade_date = ?1
                   ORDER BY id DESC
                   LIMIT ?2
               )",
            params![snap.trade_date, max_per_day as i64],
        )?;
    }

    tx.commit()?;
    Ok(snapshot_id)
}

pub fn list_intraday_snapshots(
    conn: &Connection,
    trade_date: &str,
) -> Result<Vec<IntradaySnapshotRecord>> {
    let mut stmt = conn.prepare(
        "SELECT s.id, s.trade_date, s.captured_at, s.captured_time, s.zt_count, s.dt_count,
                s.zb_count, s.zb_rate, s.max_height, s.up_count, s.down_count, s.flat_count,
                s.sh_sz_amount, s.total_amount, s.sh_pct, s.sz_pct, s.bj_pct,
                s.sentiment_score, s.sentiment_label, s.source_note,
                (SELECT COUNT(*) FROM intraday_board_snapshots b WHERE b.snapshot_id = s.id) AS board_count
         FROM intraday_snapshots s
         WHERE s.trade_date = ?1
         ORDER BY s.captured_at ASC, s.id ASC",
    )?;
    let rows = stmt.query_map(params![trade_date], |r| {
        Ok(IntradaySnapshotRecord {
            id: r.get(0)?,
            trade_date: r.get(1)?,
            captured_at: r.get(2)?,
            captured_time: r.get(3)?,
            zt_count: r.get(4)?,
            dt_count: r.get(5)?,
            zb_count: r.get(6)?,
            zb_rate: r.get(7)?,
            max_height: r.get(8)?,
            up_count: r.get(9)?,
            down_count: r.get(10)?,
            flat_count: r.get(11)?,
            sh_sz_amount: r.get(12)?,
            total_amount: r.get(13)?,
            sh_pct: r.get(14)?,
            sz_pct: r.get(15)?,
            bj_pct: r.get(16)?,
            sentiment_score: r.get(17)?,
            sentiment_label: r.get(18)?,
            source_note: r.get(19)?,
            board_count: r.get(20)?,
        })
    })?;
    let mut res = Vec::new();
    for r in rows {
        res.push(r?);
    }
    Ok(res)
}

pub fn get_snapshot_boards(
    conn: &Connection,
    snapshot_id: i64,
) -> Result<Vec<IntradayBoardSnapRecord>> {
    let mut stmt = conn.prepare(
        "SELECT snapshot_id, trade_date, sector_type, code, name, pct_change,
                main_net_inflow, turnover_amount, lead_stock, pct_rank, fund_rank
         FROM intraday_board_snapshots
         WHERE snapshot_id = ?1
         ORDER BY COALESCE(pct_rank, 999) ASC, COALESCE(fund_rank, 999) ASC",
    )?;
    let rows = stmt.query_map(params![snapshot_id], |r| {
        Ok(IntradayBoardSnapRecord {
            snapshot_id: r.get(0)?,
            trade_date: r.get(1)?,
            sector_type: r.get(2)?,
            code: r.get(3)?,
            name: r.get(4)?,
            pct_change: r.get(5)?,
            main_net_inflow: r.get(6)?,
            turnover_amount: r.get(7)?,
            lead_stock: r.get(8)?,
            pct_rank: r.get(9)?,
            fund_rank: r.get(10)?,
        })
    })?;
    let mut res = Vec::new();
    for r in rows {
        res.push(r?);
    }
    Ok(res)
}

pub fn delete_intraday_snapshot(conn: &Connection, snapshot_id: i64) -> Result<()> {
    conn.execute(
        "DELETE FROM intraday_snapshots WHERE id = ?1",
        params![snapshot_id],
    )?;
    Ok(())
}

pub fn clear_all_snapshots(conn: &Connection) -> Result<()> {
    conn.execute("DELETE FROM intraday_snapshots", [])?;
    Ok(())
}

pub fn delete_trade_date(conn: &mut Connection, trade_date: &str) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute(
        "DELETE FROM board_daily WHERE trade_date = ?1",
        params![trade_date],
    )?;
    tx.execute(
        "DELETE FROM limit_pool_daily WHERE trade_date = ?1",
        params![trade_date],
    )?;
    tx.execute(
        "DELETE FROM sentiment_daily WHERE trade_date = ?1",
        params![trade_date],
    )?;
    tx.execute(
        "DELETE FROM intraday_snapshots WHERE trade_date = ?1",
        params![trade_date],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn clear_all_market_data(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM board_daily", [])?;
    tx.execute("DELETE FROM limit_pool_daily", [])?;
    tx.execute("DELETE FROM sentiment_daily", [])?;
    tx.execute("DELETE FROM hot_tracking", [])?;
    tx.execute("DELETE FROM intraday_snapshots", [])?;
    tx.commit()?;
    Ok(())
}

pub fn get_storage_stats(
    conn: &Connection,
    data_dir: &Path,
    db_path: &Path,
) -> Result<StorageStats> {
    let db_size_bytes = std::fs::metadata(db_path).map(|m| m.len()).unwrap_or(0);
    let sentiment_days: i64 =
        conn.query_row("SELECT COUNT(*) FROM sentiment_daily", [], |r| r.get(0))?;
    let board_daily_rows: i64 =
        conn.query_row("SELECT COUNT(*) FROM board_daily", [], |r| r.get(0))?;
    let limit_pool_rows: i64 =
        conn.query_row("SELECT COUNT(*) FROM limit_pool_daily", [], |r| r.get(0))?;
    let catalog_count: i64 =
        conn.query_row("SELECT COUNT(*) FROM board_catalog", [], |r| r.get(0))?;
    let calendar_count: i64 =
        conn.query_row("SELECT COUNT(*) FROM trade_calendar", [], |r| r.get(0))?;
    let snapshot_count: i64 =
        conn.query_row("SELECT COUNT(*) FROM intraday_snapshots", [], |r| r.get(0))?;

    Ok(StorageStats {
        data_dir: data_dir.to_string_lossy().to_string(),
        db_path: db_path.to_string_lossy().to_string(),
        db_size_bytes,
        sentiment_days,
        board_daily_rows,
        limit_pool_rows,
        catalog_count,
        calendar_count,
        snapshot_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    #[test]
    fn test_same_date_overwrite_removes_stale_rows() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "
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
            ",
        )
        .unwrap();

        let mk = |code: &str, name: &str| BoardDailyRecord {
            trade_date: "2026-12-11".into(),
            sector_type: "行业".into(),
            code: code.into(),
            name: name.into(),
            price: Some(1000.0),
            pct_change: Some(2.5),
            main_net_inflow: Some(1.2),
            main_net_ratio: Some(3.0),
            turnover_amount: Some(50.0),
            turnover_rate: Some(2.0),
            up_count: Some(10),
            down_count: Some(2),
            lead_stock: "测试股".into(),
            lead_stock_code: "000001".into(),
            lead_stock_pct: Some(10.0),
            pct_rank: Some(1),
            fund_rank: Some(1),
        };

        replace_board_daily_for_date(&mut conn, "2026-12-11", &[mk("BK0001", "板块A"), mk("BK0002", "板块B")]).unwrap();
        assert_eq!(get_board_daily(&conn, "2026-12-11", None).unwrap().len(), 2);

        replace_board_daily_for_date(&mut conn, "2026-12-11", &[mk("BK0001", "板块A"), mk("BK0003", "板块C")]).unwrap();
        let rows = get_board_daily(&conn, "2026-12-11", None).unwrap();
        assert_eq!(rows.len(), 2);
        assert!(!rows.iter().any(|r| r.code == "BK0002"));
        assert!(rows.iter().any(|r| r.code == "BK0003"));
    }

    #[test]
    fn test_old_hot_tracking_schema_migration_adds_columns() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE hot_tracking (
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
                is_today_hit INTEGER NOT NULL
            );",
        )
        .unwrap();

        let migrated = ensure_hot_tracking_columns(&conn).unwrap();
        assert!(migrated);
        let migrated_again = ensure_hot_tracking_columns(&conn).unwrap();
        assert!(!migrated_again);
    }
}
