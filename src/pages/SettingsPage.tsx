import React, { useEffect, useState } from "react";
import {
  Alert,
  Button,
  Card,
  Col,
  Descriptions,
  Divider,
  Form,
  Input,
  InputNumber,
  Modal,
  Popconfirm,
  Row,
  Select,
  Slider,
  Space,
  Switch,
  Table,
  Tabs,
  Tag,
  Typography,
  message,
} from "antd";
import {
  CloudSyncOutlined,
  DeleteOutlined,
  FolderOpenOutlined,
  LinkOutlined,
  ReloadOutlined,
  SaveOutlined,
  SyncOutlined,
} from "@ant-design/icons";
import { api } from "../api/tauri";
import type {
  AppLogRecord,
  AppSettings,
  StorageStats,
  UpdateCheckResult,
} from "../types";
import { fmtBytes } from "../utils/format";

const { Text } = Typography;

interface SettingsPageProps {
  settings: AppSettings;
  availableDates: string[];
  stats: StorageStats;
  appVersion: string;
  repoUrl: string;
  checkingUpdate: boolean;
  lastUpdateCheck: UpdateCheckResult | null;
  updateInfo: UpdateCheckResult | null;
  onCheckUpdate: () => void;
  onOpenUpdateModal: () => void;
  onSettingsUpdated: (next: AppSettings) => void;
  onDataChanged: () => void;
}

const DEFAULT_WEIGHTS = {
  zt_weight: 25,
  dt_weight: 20,
  zb_weight: 15,
  breadth_weight: 25,
  height_weight: 15,
};

const DEFAULT_THRESHOLDS = {
  freezing_max: 25,
  weak_max: 40,
  diverge_max: 55,
  warm_max: 70,
  active_max: 85,
};

export const SettingsPage: React.FC<SettingsPageProps> = ({
  settings,
  availableDates,
  stats,
  appVersion,
  repoUrl,
  checkingUpdate,
  lastUpdateCheck,
  updateInfo,
  onCheckUpdate,
  onOpenUpdateModal,
  onSettingsUpdated,
  onDataChanged,
}) => {
  const [draft, setDraft] = useState<AppSettings>(settings);
  const [saving, setSaving] = useState(false);
  const [recomputing, setRecomputing] = useState(false);
  const [refreshingCat, setRefreshingCat] = useState(false);
  const [deleteTargetDate, setDeleteTargetDate] = useState<string | undefined>(
    availableDates[0]
  );
  const [logs, setLogs] = useState<AppLogRecord[]>([]);
  const [logsLoading, setLogsLoading] = useState(false);

  useEffect(() => {
    setDraft(settings);
  }, [settings]);

  useEffect(() => {
    setDeleteTargetDate(availableDates[0]);
  }, [availableDates]);

  const loadLogs = () => {
    setLogsLoading(true);
    api
      .getLogs(300)
      .then(setLogs)
      .finally(() => setLogsLoading(false));
  };

  useEffect(() => {
    loadLogs();
  }, []);

  const weightSum =
    draft.sentiment_weights.zt_weight +
    draft.sentiment_weights.dt_weight +
    draft.sentiment_weights.zb_weight +
    draft.sentiment_weights.breadth_weight +
    draft.sentiment_weights.height_weight;

  const handleSave = async (recomputeHistory: boolean) => {
    setSaving(true);
    try {
      const saved = await api.saveSettings(draft, recomputeHistory);
      onSettingsUpdated(saved);
      if (recomputeHistory) {
        onDataChanged();
      }
      message.success(
        recomputeHistory ? "设置已保存，并已重算全部历史情绪与热点！" : "设置已保存"
      );
      loadLogs();
    } catch (e) {
      message.error(`保存失败: ${String(e)}`);
    } finally {
      setSaving(false);
    }
  };

  const handleRecompute = async () => {
    setRecomputing(true);
    try {
      const msg = await api.recomputeAllAnalytics();
      onDataChanged();
      message.success(msg);
      loadLogs();
    } catch (e) {
      message.error(`重算失败: ${String(e)}`);
    } finally {
      setRecomputing(false);
    }
  };

  const handleRefreshCatalog = async () => {
    setRefreshingCat(true);
    try {
      const cnt = await api.refreshBoardCatalog();
      onDataChanged();
      message.success(`已更新东方财富板块目录：共 ${cnt} 个板块`);
      loadLogs();
    } catch (e) {
      message.error(`刷新板块目录失败: ${String(e)}`);
    } finally {
      setRefreshingCat(false);
    }
  };

  const handleDeleteDate = async () => {
    if (!deleteTargetDate) return;
    try {
      await api.deleteTradeDate(deleteTargetDate);
      onDataChanged();
      message.success(`已删除 ${deleteTargetDate} 本地数据`);
      loadLogs();
    } catch (e) {
      message.error(`删除失败: ${String(e)}`);
    }
  };

  const handleClearAll = () => {
    Modal.confirm({
      title: "确认清空全部本地复盘数据？",
      content: "此操作会删除本地 SQLite 数据库中的所有行情、涨跌停、情绪与热点记录（设置与日志保留）。",
      okText: "确认清空",
      okType: "danger",
      cancelText: "取消",
      onOk: async () => {
        await api.clearAllData();
        onDataChanged();
        message.success("已清空全部本地复盘数据");
        loadLogs();
      },
    });
  };

  return (
    <Card size="small">
      <Tabs
        items={[
          {
            key: "crawler",
            label: "采集与网络设置",
            children: (
              <Form layout="vertical" style={{ maxWidth: 820 }}>
                <Row gutter={16}>
                  <Col xs={24} sm={8}>
                    <Form.Item label="榜单 TopN 数量（用于热点追踪与排行图）">
                      <InputNumber
                        min={5}
                        max={30}
                        value={draft.top_n}
                        onChange={(v) => setDraft({ ...draft, top_n: v ?? 10 })}
                        style={{ width: "100%" }}
                      />
                    </Form.Item>
                  </Col>
                  <Col xs={24} sm={8}>
                    <Form.Item label="默认历史回补交易日数">
                      <InputNumber
                        min={5}
                        max={90}
                        value={draft.default_backfill_days}
                        onChange={(v) =>
                          setDraft({ ...draft, default_backfill_days: v ?? 15 })
                        }
                        style={{ width: "100%" }}
                      />
                    </Form.Item>
                  </Col>
                  <Col xs={24} sm={8}>
                    <Form.Item label="采集地域板块（约31个）">
                      <Switch
                        checked={draft.include_region_boards}
                        onChange={(v) =>
                          setDraft({ ...draft, include_region_boards: v })
                        }
                        checkedChildren="开启"
                        unCheckedChildren="关闭"
                      />
                    </Form.Item>
                  </Col>
                </Row>

                <Row gutter={16}>
                  <Col xs={24} sm={8}>
                    <Form.Item label="单接口失败重试次数">
                      <InputNumber
                        min={1}
                        max={6}
                        value={draft.retry_times}
                        onChange={(v) =>
                          setDraft({ ...draft, retry_times: v ?? 3 })
                        }
                        style={{ width: "100%" }}
                      />
                    </Form.Item>
                  </Col>
                  <Col xs={24} sm={8}>
                    <Form.Item label="请求批次延时 (毫秒)">
                      <InputNumber
                        min={0}
                        max={3000}
                        step={50}
                        value={draft.batch_delay_ms}
                        onChange={(v) =>
                          setDraft({ ...draft, batch_delay_ms: v ?? 150 })
                        }
                        style={{ width: "100%" }}
                      />
                    </Form.Item>
                  </Col>
                  <Col xs={24} sm={8}>
                    <Form.Item label="HTTP 请求超时 (秒)">
                      <InputNumber
                        min={5}
                        max={60}
                        value={draft.request_timeout_secs}
                        onChange={(v) =>
                          setDraft({ ...draft, request_timeout_secs: v ?? 15 })
                        }
                        style={{ width: "100%" }}
                      />
                    </Form.Item>
                  </Col>
                </Row>

                <Row gutter={16}>
                  <Col xs={24} sm={12}>
                    <Form.Item label="东方财富网络代理模式">
                      <Select
                        value={draft.proxy_mode}
                        onChange={(v) => setDraft({ ...draft, proxy_mode: v })}
                        options={[
                          {
                            label: "直连不走代理（推荐，防止科学上网导致东财断连）",
                            value: "direct",
                          },
                          { label: "跟随系统代理", value: "system" },
                          { label: "自定义 HTTP/SOCKS5 代理", value: "custom" },
                        ]}
                      />
                    </Form.Item>
                  </Col>
                  {draft.proxy_mode === "custom" && (
                    <Col xs={24} sm={12}>
                      <Form.Item label="自定义代理地址">
                        <Input
                          placeholder="http://127.0.0.1:7890"
                          value={draft.custom_proxy_url}
                          onChange={(e) =>
                            setDraft({ ...draft, custom_proxy_url: e.target.value })
                          }
                        />
                      </Form.Item>
                    </Col>
                  )}
                  <Col xs={24} sm={12}>
                    <Form.Item
                      label="东财 push2 限流时自动启用容灾兜底"
                      extra="首选东方财富官方接口；当东财网关限流断连时自动用备用节点补齐板块与指数（涨跌停池始终直连东财）"
                    >
                      <Switch
                        checked={draft.auto_fallback_on_ratelimit}
                        onChange={(v) =>
                          setDraft({ ...draft, auto_fallback_on_ratelimit: v })
                        }
                        checkedChildren="开启"
                        unCheckedChildren="关闭"
                      />
                    </Form.Item>
                  </Col>
                </Row>

                <Divider orientation="left">热点追踪、盘中快照与系统托盘</Divider>
                <Row gutter={16}>
                  <Col xs={24} sm={12}>
                    <Form.Item label="热点主线追踪口径">
                      <Select
                        value={draft.hot_tracking_mode}
                        onChange={(v) => setDraft({ ...draft, hot_tracking_mode: v })}
                        options={[
                          {
                            label: "涨幅榜 + 资金流入榜双榜共振（推荐）",
                            value: "both",
                          },
                          { label: "仅涨幅榜 TopN", value: "pct_only" },
                          { label: "仅主力净流入榜 TopN", value: "fund_only" },
                        ]}
                      />
                    </Form.Item>
                  </Col>
                  <Col xs={24} sm={6}>
                    <Form.Item label="保留盘中快照">
                      <Switch
                        checked={draft.keep_intraday_snapshots}
                        onChange={(v) =>
                          setDraft({ ...draft, keep_intraday_snapshots: v })
                        }
                        checkedChildren="开启"
                        unCheckedChildren="关闭"
                      />
                    </Form.Item>
                  </Col>
                  <Col xs={24} sm={6}>
                    <Form.Item label="单日最多保留快照">
                      <InputNumber
                        min={2}
                        max={60}
                        disabled={!draft.keep_intraday_snapshots}
                        value={draft.max_snapshots_per_day}
                        onChange={(v) =>
                          setDraft({ ...draft, max_snapshots_per_day: v ?? 20 })
                        }
                        style={{ width: "100%" }}
                      />
                    </Form.Item>
                  </Col>
                </Row>

                <Row gutter={16}>
                  <Col xs={24} sm={8}>
                    <Form.Item
                      label="关闭窗口最小化到托盘"
                      extra="开启后点右上角 × 会缩到右下角托盘继续运行"
                    >
                      <Switch
                        checked={draft.close_to_tray}
                        onChange={(v) => setDraft({ ...draft, close_to_tray: v })}
                        checkedChildren="开启"
                        unCheckedChildren="直接退出"
                      />
                    </Form.Item>
                  </Col>
                  <Col xs={24} sm={8}>
                    <Form.Item
                      label="盘中定时自动拍快照"
                      extra="仅在交易时段 09:35~15:05 生效"
                    >
                      <Switch
                        checked={draft.intraday_auto_enabled}
                        onChange={(v) =>
                          setDraft({ ...draft, intraday_auto_enabled: v })
                        }
                      />
                    </Form.Item>
                  </Col>
                  <Col xs={24} sm={8}>
                    <Form.Item label="盘中抓拍间隔 (分钟)">
                      <InputNumber
                        min={15}
                        max={120}
                        step={5}
                        disabled={!draft.intraday_auto_enabled}
                        value={draft.intraday_interval_mins}
                        onChange={(v) =>
                          setDraft({ ...draft, intraday_interval_mins: v ?? 30 })
                        }
                        style={{ width: "100%" }}
                      />
                    </Form.Item>
                  </Col>
                </Row>

                <Divider orientation="left">盘后自动采集定时（托盘常驻时生效）</Divider>
                <Row gutter={16}>
                  <Col xs={24} sm={8}>
                    <Form.Item label="启用交易日盘后自动采集">
                      <Switch
                        checked={draft.auto_fetch_enabled}
                        onChange={(v) =>
                          setDraft({ ...draft, auto_fetch_enabled: v })
                        }
                      />
                    </Form.Item>
                  </Col>
                  <Col xs={24} sm={8}>
                    <Form.Item label="触发时间 (24小时制 HH:MM)">
                      <Input
                        value={draft.auto_fetch_time}
                        placeholder="15:35"
                        disabled={!draft.auto_fetch_enabled}
                        onChange={(e) =>
                          setDraft({ ...draft, auto_fetch_time: e.target.value })
                        }
                      />
                    </Form.Item>
                  </Col>
                </Row>

                <Space>
                  <Button
                    type="primary"
                    icon={<SaveOutlined />}
                    loading={saving}
                    onClick={() => handleSave(true)}
                  >
                    保存设置并更新热点追踪
                  </Button>
                </Space>
              </Form>
            ),
          },
          {
            key: "sentiment",
            label: "情绪模型参数",
            children: (
              <div style={{ maxWidth: 820 }}>
                <Alert
                  type="info"
                  showIcon
                  style={{ marginBottom: 16 }}
                  message={`情绪评分采用 0~100 归一化加权（当前权重总和：${weightSum.toFixed(0)}，缺失因子会自动重归一化，绝不会死板卡在 80 分）。`}
                />

                <Row gutter={24}>
                  <Col xs={24} md={12}>
                    <Card size="small" title="五因子权重配置">
                      {[
                        { key: "zt_weight", label: "涨停家数权重（满分100家）" },
                        { key: "dt_weight", label: "跌停控制权重（0跌停满分，40家0分）" },
                        { key: "zb_weight", label: "封板稳定性权重（炸板率越低分越高）" },
                        { key: "breadth_weight", label: "全市场涨跌广度权重（红盘占比）" },
                        { key: "height_weight", label: "连板空间高度权重（7板满分）" },
                      ].map((item) => {
                        const k = item.key as keyof typeof draft.sentiment_weights;
                        return (
                          <div key={item.key} style={{ marginBottom: 12 }}>
                            <div style={{ display: "flex", justifyContent: "space-between" }}>
                              <Text>{item.label}</Text>
                              <Text strong>{draft.sentiment_weights[k]}</Text>
                            </div>
                            <Slider
                              min={0}
                              max={50}
                              value={draft.sentiment_weights[k]}
                              onChange={(v) =>
                                setDraft({
                                  ...draft,
                                  sentiment_weights: {
                                    ...draft.sentiment_weights,
                                    [k]: v,
                                  },
                                })
                              }
                            />
                          </div>
                        );
                      })}
                    </Card>
                  </Col>

                  <Col xs={24} md={12}>
                    <Card size="small" title="情绪标签分级阈值 (0~100)">
                      <Form layout="vertical">
                        <Form.Item label="冰点上限（低于此值为 冰点）">
                          <InputNumber
                            min={5}
                            max={45}
                            value={draft.sentiment_thresholds.freezing_max}
                            onChange={(v) =>
                              setDraft({
                                ...draft,
                                sentiment_thresholds: {
                                  ...draft.sentiment_thresholds,
                                  freezing_max: v ?? 25,
                                },
                              })
                            }
                            style={{ width: "100%" }}
                          />
                        </Form.Item>
                        <Form.Item label="偏弱/退潮上限">
                          <InputNumber
                            min={15}
                            max={60}
                            value={draft.sentiment_thresholds.weak_max}
                            onChange={(v) =>
                              setDraft({
                                ...draft,
                                sentiment_thresholds: {
                                  ...draft.sentiment_thresholds,
                                  weak_max: v ?? 40,
                                },
                              })
                            }
                            style={{ width: "100%" }}
                          />
                        </Form.Item>
                        <Form.Item label="分歧上限">
                          <InputNumber
                            min={30}
                            max={75}
                            value={draft.sentiment_thresholds.diverge_max}
                            onChange={(v) =>
                              setDraft({
                                ...draft,
                                sentiment_thresholds: {
                                  ...draft.sentiment_thresholds,
                                  diverge_max: v ?? 55,
                                },
                              })
                            }
                            style={{ width: "100%" }}
                          />
                        </Form.Item>
                        <Form.Item label="修复/回暖上限">
                          <InputNumber
                            min={45}
                            max={85}
                            value={draft.sentiment_thresholds.warm_max}
                            onChange={(v) =>
                              setDraft({
                                ...draft,
                                sentiment_thresholds: {
                                  ...draft.sentiment_thresholds,
                                  warm_max: v ?? 70,
                                },
                              })
                            }
                            style={{ width: "100%" }}
                          />
                        </Form.Item>
                        <Form.Item label="活跃上限（达到或高于此值为 亢奋/高潮）">
                          <InputNumber
                            min={65}
                            max={98}
                            value={draft.sentiment_thresholds.active_max}
                            onChange={(v) =>
                              setDraft({
                                ...draft,
                                sentiment_thresholds: {
                                  ...draft.sentiment_thresholds,
                                  active_max: v ?? 85,
                                },
                              })
                            }
                            style={{ width: "100%" }}
                          />
                        </Form.Item>
                      </Form>
                    </Card>
                  </Col>
                </Row>

                <Space style={{ marginTop: 16 }}>
                  <Button
                    type="primary"
                    icon={<SaveOutlined />}
                    loading={saving}
                    onClick={() => handleSave(true)}
                  >
                    保存并重算全部历史情绪
                  </Button>
                  <Button
                    onClick={() =>
                      setDraft({
                        ...draft,
                        sentiment_weights: DEFAULT_WEIGHTS,
                        sentiment_thresholds: DEFAULT_THRESHOLDS,
                      })
                    }
                  >
                    恢复默认参数
                  </Button>
                </Space>
              </div>
            ),
          },
          {
            key: "storage",
            label: "外观与本地数据管理",
            children: (
              <Space direction="vertical" size={16} style={{ width: "100%", maxWidth: 860 }}>
                <Card size="small" title="界面外观设置">
                  <Row gutter={24}>
                    <Col xs={24} sm={12}>
                      <Space>
                        <Text>主题模式：</Text>
                        <Select
                          value={draft.theme_mode}
                          style={{ width: 140 }}
                          onChange={(v) => setDraft({ ...draft, theme_mode: v })}
                          options={[
                            { label: "简洁浅色", value: "light" },
                            { label: "深邃暗黑", value: "dark" },
                          ]}
                        />
                      </Space>
                    </Col>
                    <Col xs={24} sm={12}>
                      <Space>
                        <Text>虚拟表格密度：</Text>
                        <Select
                          value={draft.table_density}
                          style={{ width: 140 }}
                          onChange={(v) => setDraft({ ...draft, table_density: v })}
                          options={[
                            { label: "紧凑高信息量", value: "compact" },
                            { label: "舒适标准", value: "middle" },
                          ]}
                        />
                      </Space>
                    </Col>
                  </Row>
                  <Button
                    type="primary"
                    style={{ marginTop: 14 }}
                    loading={saving}
                    onClick={() => handleSave(false)}
                  >
                    应用外观设置
                  </Button>
                </Card>

                <Card size="small" title="本地 SQLite 存储详情（无 CSV 导出）">
                  <Descriptions bordered size="small" column={2}>
                    <Descriptions.Item label="数据目录" span={2}>
                      <Text code>{stats.data_dir}</Text>
                    </Descriptions.Item>
                    <Descriptions.Item label="数据库文件" span={2}>
                      <Text code>{stats.db_path}</Text>
                    </Descriptions.Item>
                    <Descriptions.Item label="数据库体积">
                      {fmtBytes(stats.db_size_bytes)}
                    </Descriptions.Item>
                    <Descriptions.Item label="已收录交易日">
                      {stats.sentiment_days} 天
                    </Descriptions.Item>
                    <Descriptions.Item label="板块明细记录">
                      {stats.board_daily_rows} 条
                    </Descriptions.Item>
                    <Descriptions.Item label="涨跌停池记录">
                      {stats.limit_pool_rows} 条
                    </Descriptions.Item>
                    <Descriptions.Item label="缓存板块目录">
                      {stats.catalog_count} 个
                    </Descriptions.Item>
                    <Descriptions.Item label="同步交易日历">
                      {stats.calendar_count} 天
                    </Descriptions.Item>
                    <Descriptions.Item label="已存盘中快照" span={2}>
                      {stats.snapshot_count} 个时刻点
                    </Descriptions.Item>
                  </Descriptions>

                  <Space wrap style={{ marginTop: 14 }}>
                    <Button
                      icon={<FolderOpenOutlined />}
                      onClick={() => api.openDataDir()}
                    >
                      打开本地数据目录
                    </Button>
                    <Button
                      icon={<SyncOutlined />}
                      loading={refreshingCat}
                      onClick={handleRefreshCatalog}
                    >
                      手动刷新东财板块目录
                    </Button>
                    <Button
                      icon={<ReloadOutlined />}
                      loading={recomputing}
                      onClick={handleRecompute}
                    >
                      重算全量情绪与热点
                    </Button>
                  </Space>

                  <Divider />

                  <Space wrap>
                    <Select
                      placeholder="选择要删除的交易日"
                      style={{ width: 170 }}
                      value={deleteTargetDate}
                      onChange={setDeleteTargetDate}
                      options={availableDates.map((d) => ({ label: d, value: d }))}
                    />
                    <Popconfirm
                      title={`确认删除 ${deleteTargetDate} 的所有本地数据？`}
                      onConfirm={handleDeleteDate}
                      okText="删除"
                      cancelText="取消"
                    >
                      <Button danger disabled={!deleteTargetDate} icon={<DeleteOutlined />}>
                        删除指定交易日
                      </Button>
                    </Popconfirm>
                    <Popconfirm
                      title="确认清空全部盘中快照？"
                      onConfirm={async () => {
                        await api.clearAllSnapshots();
                        onDataChanged();
                        message.success("已清空全部盘中快照");
                        loadLogs();
                      }}
                    >
                      <Button danger>清空盘中快照</Button>
                    </Popconfirm>
                    <Button danger type="dashed" onClick={handleClearAll}>
                      清空全部复盘数据
                    </Button>
                  </Space>
                </Card>
              </Space>
            ),
          },
          {
            key: "updater",
            label: "软件更新",
            children: (
              <Space direction="vertical" size={16} style={{ width: "100%", maxWidth: 860 }}>
                <Card size="small" title="版本与 GitHub 更新">
                  <Descriptions bordered size="small" column={2}>
                    <Descriptions.Item label="当前版本">
                      <Tag color="blue">v{appVersion}</Tag>
                    </Descriptions.Item>
                    <Descriptions.Item label="更新状态">
                      {updateInfo?.available ? (
                        <Tag color="red">发现新版本 v{updateInfo.latest_version}</Tag>
                      ) : lastUpdateCheck ? (
                        <Tag color="green">{lastUpdateCheck.message}</Tag>
                      ) : (
                        <Tag>尚未检查</Tag>
                      )}
                    </Descriptions.Item>
                    <Descriptions.Item label="绑定 GitHub 仓库" span={2}>
                      <Text code>{repoUrl}</Text>
                    </Descriptions.Item>
                  </Descriptions>

                  <Space wrap style={{ marginTop: 14 }}>
                    <Button
                      type="primary"
                      icon={<CloudSyncOutlined />}
                      loading={checkingUpdate}
                      onClick={onCheckUpdate}
                    >
                      立即检查更新
                    </Button>
                    {updateInfo?.available && (
                      <Button danger onClick={onOpenUpdateModal}>
                        立即更新到 v{updateInfo.latest_version}
                      </Button>
                    )}
                    <Button
                      icon={<LinkOutlined />}
                      onClick={() => api.openReleasesPage()}
                    >
                      打开 GitHub Releases
                    </Button>
                  </Space>
                </Card>

                <Card size="small" title="自动更新设置">
                  <Form layout="vertical" style={{ maxWidth: 520 }}>
                    <Form.Item label="启动时自动静默检查更新">
                      <Switch
                        checked={draft.auto_check_update}
                        onChange={(v) =>
                          setDraft({ ...draft, auto_check_update: v })
                        }
                        checkedChildren="开启"
                        unCheckedChildren="关闭"
                      />
                    </Form.Item>

                    <Form.Item label="GitHub 更新代理模式">
                      <Select
                        value={draft.update_proxy_mode}
                        onChange={(v) =>
                          setDraft({ ...draft, update_proxy_mode: v })
                        }
                        options={[
                          {
                            label: "跟随系统代理（推荐，确保能顺畅访问 GitHub）",
                            value: "system",
                          },
                          { label: "直连不走代理", value: "direct" },
                          { label: "自定义 HTTP/SOCKS5 代理", value: "custom" },
                        ]}
                      />
                    </Form.Item>

                    {draft.update_proxy_mode === "custom" && (
                      <Form.Item label="自定义更新代理地址">
                        <Input
                          placeholder="http://127.0.0.1:7890"
                          value={draft.update_proxy_url}
                          onChange={(e) =>
                            setDraft({
                              ...draft,
                              update_proxy_url: e.target.value,
                            })
                          }
                        />
                      </Form.Item>
                    )}

                    <Button
                      type="primary"
                      icon={<SaveOutlined />}
                      loading={saving}
                      onClick={() => handleSave(false)}
                    >
                      保存更新设置
                    </Button>
                  </Form>
                </Card>
              </Space>
            ),
          },
          {
            key: "logs",
            label: "运行日志",
            children: (
              <Space direction="vertical" size={10} style={{ width: "100%" }}>
                <Space>
                  <Button icon={<ReloadOutlined />} onClick={loadLogs}>
                    刷新日志
                  </Button>
                  <Popconfirm
                    title="确认清空运行日志？"
                    onConfirm={async () => {
                      await api.clearLogs();
                      loadLogs();
                    }}
                  >
                    <Button danger>清空日志</Button>
                  </Popconfirm>
                </Space>
                <Table<AppLogRecord>
                  rowKey="id"
                  size="small"
                  loading={logsLoading}
                  dataSource={logs}
                  pagination={{ pageSize: 20 }}
                  columns={[
                    { title: "时间", dataIndex: "created_at", width: 165 },
                    {
                      title: "级别",
                      dataIndex: "level",
                      width: 75,
                      render: (v: string) => (
                        <Tag
                          color={
                            v === "ERROR" ? "red" : v === "WARN" ? "orange" : "blue"
                          }
                        >
                          {v}
                        </Tag>
                      ),
                    },
                    { title: "模块", dataIndex: "module", width: 95 },
                    { title: "内容", dataIndex: "message" },
                  ]}
                />
              </Space>
            ),
          },
        ]}
      />
    </Card>
  );
};
