import React, { useCallback, useEffect, useRef, useState } from "react";
import {
  Alert,
  Button,
  ConfigProvider,
  Layout,
  Menu,
  Modal,
  Progress,
  Select,
  Space,
  Spin,
  Tag,
  Typography,
  message,
  theme as antdTheme,
} from "antd";
import zhCN from "antd/locale/zh_CN";
import {
  AppstoreOutlined,
  BarChartOutlined,
  BulbOutlined,
  ClockCircleOutlined,
  CloudDownloadOutlined,
  FireOutlined,
  HistoryOutlined,
  MinusOutlined,
  SettingOutlined,
  StockOutlined,
} from "@ant-design/icons";
import { api } from "./api/tauri";
import { BoardDetailPage } from "./pages/BoardDetailPage";
import { DashboardPage } from "./pages/DashboardPage";
import { HotTrackingPage } from "./pages/HotTrackingPage";
import { IntradaySnapshotPage } from "./pages/IntradaySnapshotPage";
import { LimitPoolPage } from "./pages/LimitPoolPage";
import { SettingsPage } from "./pages/SettingsPage";
import type {
  AppBootstrap,
  AppSettings,
  CrawlProgressEvent,
  DashboardData,
  UpdateCheckResult,
  UpdateProgressEvent,
} from "./types";
import { fmtBytes } from "./utils/format";

const { Header, Sider, Content } = Layout;
const { Text } = Typography;

type NavKey = "dashboard" | "boards" | "hot" | "limits" | "intraday" | "settings";

const FALLBACK_SETTINGS: AppSettings = {
  top_n: 10,
  include_region_boards: false,
  default_backfill_days: 15,
  retry_times: 3,
  batch_delay_ms: 300,
  request_timeout_secs: 15,
  proxy_mode: "direct",
  custom_proxy_url: "",
  non_trading_day_policy: "anchor_latest",
  auto_fallback_on_ratelimit: true,
  auto_fetch_enabled: false,
  auto_fetch_time: "15:35",
  close_to_tray: true,
  keep_intraday_snapshots: true,
  max_snapshots_per_day: 20,
  intraday_auto_enabled: false,
  intraday_interval_mins: 30,
  hot_tracking_mode: "both",
  theme_mode: "light",
  table_density: "compact",
  auto_check_update: true,
  update_proxy_mode: "system",
  update_proxy_url: "",
  sentiment_weights: {
    zt_weight: 25,
    dt_weight: 20,
    zb_weight: 15,
    breadth_weight: 25,
    height_weight: 15,
  },
  sentiment_thresholds: {
    freezing_max: 25,
    weak_max: 40,
    diverge_max: 55,
    warm_max: 70,
    active_max: 85,
  },
};

export const App: React.FC = () => {
  const [navKey, setNavKey] = useState<NavKey>("dashboard");
  const [bootstrap, setBootstrap] = useState<AppBootstrap | null>(null);
  const [selectedDate, setSelectedDate] = useState<string | null>(null);
  const [historyDays, setHistoryDays] = useState<number>(30);
  const [dashboardData, setDashboardData] = useState<DashboardData | null>(null);
  const [dashLoading, setDashLoading] = useState(false);
  const [crawling, setCrawling] = useState(false);
  const [progress, setProgress] = useState<CrawlProgressEvent | null>(null);
  const [refreshSignal, setRefreshSignal] = useState(0);
  const [updateInfo, setUpdateInfo] = useState<UpdateCheckResult | null>(null);
  const [lastUpdateCheck, setLastUpdateCheck] = useState<UpdateCheckResult | null>(null);
  const [updateModalOpen, setUpdateModalOpen] = useState(false);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [updating, setUpdating] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<UpdateProgressEvent | null>(null);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const autoCheckedRef = useRef(false);
  const checkingRef = useRef(false);

  const settings = bootstrap?.settings ?? FALLBACK_SETTINGS;
  const isDark = settings.theme_mode === "dark";

  const loadBootstrap = useCallback(async (keepSelectedDate?: string | null) => {
    const boot = await api.getAppBootstrap();
    setBootstrap(boot);
    const nextDate =
      keepSelectedDate && boot.available_dates.includes(keepSelectedDate)
        ? keepSelectedDate
        : boot.latest_date;
    setSelectedDate(nextDate);
    return { boot, nextDate };
  }, []);

  const loadDashboard = useCallback(async (date: string | null, days: number) => {
    setDashLoading(true);
    try {
      const data = await api.getDashboardData(date, days);
      setDashboardData(data);
    } finally {
      setDashLoading(false);
    }
  }, []);

  useEffect(() => {
    loadBootstrap()
      .then(({ nextDate }) => loadDashboard(nextDate, historyDays))
      .catch((e) => {
        message.error(`初始化失败: ${String(e)}`);
      });
  }, []);

  const refreshAll = useCallback(
    async (preferDate?: string | null) => {
      const { nextDate } = await loadBootstrap(preferDate ?? selectedDate);
      await loadDashboard(nextDate, historyDays);
      setRefreshSignal((s) => s + 1);
    },
    [loadBootstrap, loadDashboard, selectedDate, historyDays]
  );

  const handleCheckUpdate = useCallback(async (silent = false) => {
    if (checkingRef.current) return;
    checkingRef.current = true;
    setCheckingUpdate(true);
    if (!silent) {
      setUpdateError(null);
    }
    try {
      const res = await api.checkForUpdate(silent);
      setLastUpdateCheck(res);
      if (res.available) {
        setUpdateInfo(res);
        setUpdateError(null);
        setUpdateProgress(null);
        setUpdateModalOpen(true);
      } else {
        setUpdateInfo(null);
        if (!silent) {
          message.info(res.message);
        }
      }
    } catch (e) {
      const errMsg = String(e);
      if (!silent) {
        setUpdateError(errMsg);
        message.error(errMsg, 5);
      }
    } finally {
      checkingRef.current = false;
      setCheckingUpdate(false);
    }
  }, []);

  const handleInstallUpdate = async () => {
    setUpdating(true);
    setUpdateError(null);
    setUpdateProgress({
      stage: "downloading",
      downloaded: 0,
      total: null,
      percent: 0,
      detail: "正在连接 GitHub 下载安装包...",
    });
    try {
      await api.downloadAndInstallUpdate();
    } catch (e) {
      const errMsg = String(e);
      setUpdateError(errMsg);
      message.error(errMsg, 6);
      setUpdating(false);
    }
  };

  useEffect(() => {
    if (!bootstrap || autoCheckedRef.current) return;
    autoCheckedRef.current = true;
    if (bootstrap.settings.auto_check_update) {
      const timer = setTimeout(() => {
        handleCheckUpdate(true);
      }, 3000);
      return () => clearTimeout(timer);
    }
  }, [bootstrap, handleCheckUpdate]);

  useEffect(() => {
    let unlistenProgress: (() => void) | null = null;
    let unlistenData: (() => void) | null = null;
    let unlistenUpdateProg: (() => void) | null = null;
    let unlistenTriggerUpdate: (() => void) | null = null;

    api.onCrawlProgress((ev) => setProgress(ev)).then((fn) => {
      unlistenProgress = fn;
    });
    api
      .onDataUpdated((tradeDate) => {
        refreshAll(tradeDate);
      })
      .then((fn) => {
        unlistenData = fn;
      });
    api.onUpdateProgress((ev) => setUpdateProgress(ev)).then((fn) => {
      unlistenUpdateProg = fn;
    });
    api
      .onTriggerCheckUpdate(() => {
        handleCheckUpdate(false);
      })
      .then((fn) => {
        unlistenTriggerUpdate = fn;
      });

    return () => {
      if (unlistenProgress) unlistenProgress();
      if (unlistenData) unlistenData();
      if (unlistenUpdateProg) unlistenUpdateProg();
      if (unlistenTriggerUpdate) unlistenTriggerUpdate();
    };
  }, [refreshAll, handleCheckUpdate]);

  const handleCrawlLatest = async () => {
    setCrawling(true);
    setProgress({
      task_type: "crawl",
      percent: 2,
      stage: "准备采集",
      detail: "正在连接东方财富接口...",
      done: false,
      error: null,
    });
    try {
      const res = await api.crawlLatest();
      if (res.warnings.length > 0) {
        message.warning(res.warnings[0], 5);
      }
      message.success(
        `${res.trade_date} 采集完成：板块 ${res.board_count} 条，涨停 ${res.zt_count} 家，情绪 ${res.sentiment_score ?? "-"} (${res.sentiment_label})`,
        4
      );
      await refreshAll(res.trade_date);
    } catch (e) {
      message.error(`采集失败: ${String(e)}`, 6);
    } finally {
      setCrawling(false);
      setTimeout(() => setProgress(null), 1500);
    }
  };

  const handleBackfill = async (days?: number) => {
    const targetDays = days ?? settings.default_backfill_days;
    setCrawling(true);
    setProgress({
      task_type: "backfill",
      percent: 2,
      stage: "准备回补",
      detail: `正在回补近 ${targetDays} 个交易日历史复盘...`,
      done: false,
      error: null,
    });
    try {
      const res = await api.backfillHistory(targetDays);
      message.success(`已回补 ${res.processed_days} 个交易日历史数据`, 4);
      await refreshAll(selectedDate);
    } catch (e) {
      message.error(`历史回补失败: ${String(e)}`, 6);
    } finally {
      setCrawling(false);
      setTimeout(() => setProgress(null), 1500);
    }
  };

  const handleCrawlAndBackfill = async () => {
    await handleCrawlLatest();
    await handleBackfill(settings.default_backfill_days);
  };

  const handleDateChange = async (nextDate: string) => {
    setSelectedDate(nextDate);
    await loadDashboard(nextDate, historyDays);
  };

  const handleHistoryDaysChange = async (days: number) => {
    setHistoryDays(days);
    await loadDashboard(selectedDate, days);
  };

  const handleQuickToggleTheme = async () => {
    const next: AppSettings = {
      ...settings,
      theme_mode: isDark ? "light" : "dark",
    };
    const saved = await api.saveSettings(next, false);
    setBootstrap((prev) => (prev ? { ...prev, settings: saved } : prev));
  };

  return (
    <ConfigProvider
      locale={zhCN}
      theme={{
        algorithm: isDark ? antdTheme.darkAlgorithm : antdTheme.defaultAlgorithm,
        token: {
          colorPrimary: "#dc2626",
          borderRadius: 8,
          fontSize: 13,
        },
      }}
    >
      <Layout style={{ minHeight: "100vh", height: "100vh", overflow: "hidden" }}>
        <Sider
          width={196}
          theme={isDark ? "dark" : "light"}
          style={{
            borderRight: isDark
              ? "1px solid rgba(255,255,255,0.08)"
              : "1px solid #e2e8f0",
          }}
        >
          <div
            style={{
              height: 54,
              display: "flex",
              alignItems: "center",
              gap: 10,
              padding: "0 16px",
              borderBottom: isDark
                ? "1px solid rgba(255,255,255,0.08)"
                : "1px solid #f1f5f9",
            }}
          >
            <StockOutlined style={{ fontSize: 20, color: "#dc2626" }} />
            <div>
              <div style={{ fontWeight: 700, fontSize: 14, lineHeight: 1.2 }}>
                A股复盘助手
              </div>
              <Text type="secondary" style={{ fontSize: 11 }}>
                托盘常驻 · 东方财富
              </Text>
            </div>
          </div>

          <Menu
            mode="inline"
            selectedKeys={[navKey]}
            onClick={(e) => setNavKey(e.key as NavKey)}
            style={{ borderRight: 0, marginTop: 6 }}
            items={[
              {
                key: "dashboard",
                icon: <BarChartOutlined />,
                label: "复盘总览分析",
              },
              {
                key: "boards",
                icon: <AppstoreOutlined />,
                label: "板块明细榜",
              },
              {
                key: "hot",
                icon: <FireOutlined />,
                label: "热点主线追踪",
              },
              {
                key: "limits",
                icon: <StockOutlined />,
                label: "涨跌停复盘池",
              },
              {
                key: "intraday",
                icon: <ClockCircleOutlined />,
                label: "盘中快照对比",
              },
              {
                key: "settings",
                icon: <SettingOutlined />,
                label: "设置与本地库",
              },
            ]}
          />

          <div
            style={{
              position: "absolute",
              bottom: 14,
              left: 14,
              right: 14,
              fontSize: 11,
              display: "flex",
              flexDirection: "column",
              gap: 6,
            }}
          >
            {updateInfo?.available && (
              <Tag
                color="red"
                style={{ width: "100%", textAlign: "center", cursor: "pointer", marginInlineEnd: 0 }}
                onClick={() => setUpdateModalOpen(true)}
              >
                发现新版 v{updateInfo.latest_version}（点击更新）
              </Tag>
            )}
            <Tag color="default" style={{ width: "100%", textAlign: "center", marginInlineEnd: 0 }}>
              v{bootstrap?.app_version ?? "1.0.0"} · 已存 {bootstrap?.stats.sentiment_days ?? 0} 日 · 快照{" "}
              {bootstrap?.stats.snapshot_count ?? 0} 次
            </Tag>
          </div>
        </Sider>

        <Layout style={{ overflow: "hidden" }}>
          <Header
            style={{
              height: 54,
              lineHeight: "54px",
              padding: "0 16px",
              background: isDark ? "#141414" : "#ffffff",
              borderBottom: isDark
                ? "1px solid rgba(255,255,255,0.08)"
                : "1px solid #e2e8f0",
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
            }}
          >
            <Space size={10}>
              <Text type="secondary">复盘日期：</Text>
              <Select
                style={{ width: 140 }}
                placeholder="暂无交易日"
                value={selectedDate ?? undefined}
                onChange={handleDateChange}
                options={(bootstrap?.available_dates ?? []).map((d) => ({
                  label: d,
                  value: d,
                }))}
              />
              {dashboardData?.current?.is_backfill && (
                <Tag color="blue">历史回补日（无当日板块截面）</Tag>
              )}
            </Space>

            <Space size={8}>
              <Button
                type="primary"
                icon={<CloudDownloadOutlined />}
                loading={crawling}
                onClick={handleCrawlLatest}
              >
                采集最新交易日
              </Button>
              <Button
                icon={<HistoryOutlined />}
                loading={crawling}
                onClick={() => {
                  Modal.confirm({
                    title: `回补近 ${settings.default_backfill_days} 个交易日历史数据？`,
                    content:
                      "将从东方财富补全近几日的涨停/跌停/炸板池、三大指数涨跌幅与两市成交额走势（东方财富不提供历史日期板块截面）。",
                    okText: "开始回补",
                    cancelText: "取消",
                    onOk: () => handleBackfill(),
                  });
                }}
              >
                回补历史 ({settings.default_backfill_days}日)
              </Button>
              <Button
                icon={<BulbOutlined />}
                onClick={handleQuickToggleTheme}
                title="切换浅色/暗黑主题"
              >
                {isDark ? "浅色" : "暗黑"}
              </Button>
              <Button
                icon={<MinusOutlined />}
                onClick={() => api.hideToTray()}
                title="收起到系统托盘后台运行"
              >
                收起托盘
              </Button>
            </Space>
          </Header>

          {progress && (
            <div
              style={{
                padding: "6px 16px",
                background: isDark ? "#1e293b" : "#fff7ed",
                borderBottom: isDark
                  ? "1px solid rgba(255,255,255,0.08)"
                  : "1px solid #fed7aa",
              }}
            >
              <Space direction="vertical" size={2} style={{ width: "100%" }}>
                <div style={{ display: "flex", justifyContent: "space-between", fontSize: 12 }}>
                  <span>
                    <strong>{progress.stage}</strong> · {progress.detail}
                  </span>
                  <span>{progress.percent}%</span>
                </div>
                <Progress
                  percent={progress.percent}
                  showInfo={false}
                  size="small"
                  status={progress.error ? "exception" : "active"}
                />
                {progress.error && (
                  <Alert type="error" message={progress.error} showIcon />
                )}
              </Space>
            </div>
          )}

          <Content
            style={{
              padding: 14,
              overflowY: "auto",
              background: isDark ? "#0b0f19" : "#f5f7fa",
            }}
          >
            {!bootstrap ? (
              <div
                style={{
                  height: "70vh",
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "center",
                }}
              >
                <Spin tip="正在加载本地数据库..." />
              </div>
            ) : (
              <>
                {navKey === "dashboard" && (
                  <DashboardPage
                    data={dashboardData}
                    loading={dashLoading}
                    isDark={isDark}
                    settings={settings}
                    historyDays={historyDays}
                    onChangeHistoryDays={handleHistoryDaysChange}
                    onCrawlLatest={handleCrawlLatest}
                    onCrawlAndBackfill={handleCrawlAndBackfill}
                    crawling={crawling}
                  />
                )}
                {navKey === "boards" && (
                  <BoardDetailPage
                    tradeDate={selectedDate}
                    settings={settings}
                    isDark={isDark}
                    refreshSignal={refreshSignal}
                  />
                )}
                {navKey === "hot" && (
                  <HotTrackingPage
                    settings={settings}
                    isDark={isDark}
                    refreshSignal={refreshSignal}
                  />
                )}
                {navKey === "limits" && (
                  <LimitPoolPage
                    tradeDate={selectedDate}
                    settings={settings}
                    isDark={isDark}
                    refreshSignal={refreshSignal}
                  />
                )}
                {navKey === "intraday" && (
                  <IntradaySnapshotPage
                    tradeDate={selectedDate}
                    settings={settings}
                    isDark={isDark}
                    refreshSignal={refreshSignal}
                    crawling={crawling}
                    onCrawlSnapshot={handleCrawlLatest}
                  />
                )}
                {navKey === "settings" && (
                  <SettingsPage
                    settings={settings}
                    availableDates={bootstrap.available_dates}
                    stats={bootstrap.stats}
                    appVersion={bootstrap.app_version}
                    repoUrl={bootstrap.repo_url}
                    checkingUpdate={checkingUpdate}
                    lastUpdateCheck={lastUpdateCheck}
                    updateInfo={updateInfo}
                    onCheckUpdate={() => handleCheckUpdate(false)}
                    onOpenUpdateModal={() => setUpdateModalOpen(true)}
                    onSettingsUpdated={(next) =>
                      setBootstrap((prev) => (prev ? { ...prev, settings: next } : prev))
                    }
                    onDataChanged={() => refreshAll(selectedDate)}
                  />
                )}
              </>
            )}
          </Content>
        </Layout>
      </Layout>

      <Modal
        open={updateModalOpen}
        title={
          updateInfo?.available
            ? `发现新版本 v${updateInfo.latest_version}`
            : "软件更新"
        }
        closable={!updating}
        maskClosable={!updating}
        onCancel={() => {
          if (!updating) setUpdateModalOpen(false);
        }}
        footer={[
          <Button key="github" onClick={() => api.openReleasesPage()}>
            前往 GitHub 手动下载
          </Button>,
          <Button
            key="later"
            disabled={updating}
            onClick={() => setUpdateModalOpen(false)}
          >
            稍后提醒
          </Button>,
          <Button
            key="install"
            type="primary"
            loading={updating}
            disabled={!updateInfo?.available}
            onClick={handleInstallUpdate}
          >
            {updating ? "正在下载/安装..." : "立即下载并更新"}
          </Button>,
        ]}
      >
        <Space direction="vertical" size={12} style={{ width: "100%" }}>
          <div>
            <Text>当前版本：</Text>
            <Tag>v{updateInfo?.current_version ?? bootstrap?.app_version ?? "1.0.0"}</Tag>
            {updateInfo?.latest_version && (
              <>
                <Text style={{ margin: "0 6px" }}>→</Text>
                <Tag color="red">v{updateInfo.latest_version}</Tag>
              </>
            )}
          </div>

          {updateInfo?.pub_date && (
            <Text type="secondary">发布时间：{updateInfo.pub_date}</Text>
          )}

          <div
            style={{
              maxHeight: 220,
              overflowY: "auto",
              padding: "10px 12px",
              borderRadius: 6,
              background: isDark ? "rgba(255,255,255,0.04)" : "#f8fafc",
              border: isDark ? "1px solid rgba(255,255,255,0.1)" : "1px solid #e2e8f0",
              whiteSpace: "pre-wrap",
              fontSize: 13,
            }}
          >
            {updateInfo?.notes?.trim()
              ? updateInfo.notes
              : "暂无详细更新日志，点击「立即下载并更新」即可自动下载并完成升级（本地复盘数据会自动保留）。"}
          </div>

          {updateProgress && (
            <div>
              <div style={{ display: "flex", justifyContent: "space-between", fontSize: 12, marginBottom: 4 }}>
                <Text>{updateProgress.detail}</Text>
                <Text type="secondary">
                  {updateProgress.downloaded > 0
                    ? `${fmtBytes(updateProgress.downloaded)}${
                        updateProgress.total ? ` / ${fmtBytes(updateProgress.total)}` : ""
                      }`
                    : `${updateProgress.percent}%`}
                </Text>
              </div>
              <Progress
                percent={updateProgress.percent}
                status={updateProgress.stage === "error" ? "exception" : "active"}
                size="small"
              />
            </div>
          )}

          {updateError && <Alert type="error" showIcon message={updateError} />}
        </Space>
      </Modal>
    </ConfigProvider>
  );
};

export default App;
