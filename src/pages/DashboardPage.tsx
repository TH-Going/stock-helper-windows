import React, { useMemo, useState } from "react";
import {
  Button,
  Card,
  Col,
  Empty,
  Progress,
  Row,
  Segmented,
  Space,
  Spin,
  Statistic,
  Tag,
  Typography,
} from "antd";
import {
  CloudDownloadOutlined,
  HistoryOutlined,
  RiseOutlined,
  FireOutlined,
  ThunderboltOutlined,
} from "@ant-design/icons";
import type { EChartsOption } from "echarts";
import { EChartBox } from "../components/EChartBox";
import type { AppSettings, BoardDailyRecord, DashboardData } from "../types";
import {
  fmtAmountYi,
  fmtPct,
  getPctColor,
  getSentimentAccentColor,
  getSentimentTagColor,
} from "../utils/format";

const { Text, Title } = Typography;

interface DashboardPageProps {
  data: DashboardData | null;
  loading: boolean;
  isDark: boolean;
  settings: AppSettings;
  historyDays: number;
  onChangeHistoryDays: (days: number) => void;
  onCrawlLatest: () => void;
  onCrawlAndBackfill: () => void;
  crawling: boolean;
}

export const DashboardPage: React.FC<DashboardPageProps> = ({
  data,
  loading,
  isDark,
  settings,
  historyDays,
  onChangeHistoryDays,
  onCrawlLatest,
  onCrawlAndBackfill,
  crawling,
}) => {
  const [quadrantType, setQuadrantType] = useState<"行业" | "概念">("行业");
  const [rankMode, setRankMode] = useState<
    "hy_pct" | "gn_pct" | "hy_in" | "gn_in" | "hy_out"
  >("hy_pct");

  const current = data?.current ?? null;
  const previous = data?.previous ?? null;
  const history = data?.history ?? [];

  const gridTextColor = isDark ? "#cbd5e1" : "#475569";
  const splitLineColor = isDark ? "rgba(148,163,184,0.14)" : "rgba(15,23,42,0.08)";

  // 1. 情绪分 & 两市成交额历史双轴趋势图
  const sentimentTrendOption = useMemo<EChartsOption | null>(() => {
    if (!history.length) return null;
    const dates = history.map((d) => d.trade_date.slice(5));
    const fullDates = history.map((d) => d.trade_date);
    const scores = history.map((d) => d.sentiment_score);
    const amounts = history.map((d) => d.sh_sz_amount);

    return {
      tooltip: {
        trigger: "axis",
        axisPointer: { type: "cross" },
        formatter: (params: unknown) => {
          const list = Array.isArray(params) ? params : [];
          if (!list.length) return "";
          const idx = list[0].dataIndex as number;
          const rec = history[idx];
          if (!rec) return "";
          return `
            <div style="font-size:12px;line-height:1.6">
              <b>${fullDates[idx]}</b> ${rec.is_backfill ? "(历史回补)" : ""}<br/>
              情绪分：<b>${rec.sentiment_score ?? "-"}</b> (${rec.sentiment_label})<br/>
              两市成交额：<b>${fmtAmountYi(rec.sh_sz_amount)}</b><br/>
              涨停/跌停/炸板：${rec.zt_count ?? "-"} / ${rec.dt_count ?? "-"} / ${rec.zb_count ?? "-"}
            </div>
          `;
        },
      },
      legend: {
        data: ["情绪评分", "两市成交额(亿)"],
        top: 2,
        textStyle: { color: gridTextColor, fontSize: 12 },
      },
      grid: { left: 46, right: 56, top: 38, bottom: history.length > 20 ? 52 : 28 },
      dataZoom:
        history.length > 20
          ? [{ type: "inside", start: 0, end: 100 }, { type: "slider", height: 18, bottom: 6 }]
          : undefined,
      xAxis: {
        type: "category",
        data: dates,
        axisLabel: { color: gridTextColor, fontSize: 11 },
      },
      yAxis: [
        {
          type: "value",
          name: "情绪分",
          min: 0,
          max: 100,
          axisLabel: { color: gridTextColor, fontSize: 11 },
          splitLine: { lineStyle: { color: splitLineColor } },
        },
        {
          type: "value",
          name: "成交额(亿)",
          axisLabel: { color: gridTextColor, fontSize: 11 },
          splitLine: { show: false },
        },
      ],
      series: [
        {
          name: "两市成交额(亿)",
          type: "bar",
          yAxisIndex: 1,
          barMaxWidth: 20,
          itemStyle: {
            color: isDark ? "rgba(56, 189, 248, 0.35)" : "rgba(59, 130, 246, 0.28)",
            borderRadius: [3, 3, 0, 0],
          },
          data: amounts,
        },
        {
          name: "情绪评分",
          type: "line",
          smooth: 0.25,
          symbolSize: 6,
          lineStyle: { width: 2.5, color: "#ef4444" },
          itemStyle: { color: "#ef4444" },
          markArea: {
            silent: true,
            data: [
              [
                { yAxis: 0, itemStyle: { color: "rgba(8, 145, 178, 0.08)" } },
                { yAxis: settings.sentiment_thresholds.freezing_max },
              ],
              [
                { yAxis: settings.sentiment_thresholds.active_max, itemStyle: { color: "rgba(220, 38, 38, 0.08)" } },
                { yAxis: 100 },
              ],
            ],
          },
          markLine: {
            silent: true,
            symbol: "none",
            lineStyle: { type: "dashed", color: "#94a3b8", width: 1 },
            data: [{ yAxis: 50 }],
          },
          data: scores,
        },
      ],
    };
  }, [history, isDark, gridTextColor, splitLineColor, settings.sentiment_thresholds]);

  // 2. 涨跌停 / 炸板家数 & 最高连板高度演变图
  const limitTrendOption = useMemo<EChartsOption | null>(() => {
    if (!history.length) return null;
    const dates = history.map((d) => d.trade_date.slice(5));
    return {
      tooltip: { trigger: "axis", axisPointer: { type: "shadow" } },
      legend: {
        data: ["涨停家数", "炸板家数", "跌停家数", "最高连板"],
        top: 2,
        textStyle: { color: gridTextColor, fontSize: 12 },
      },
      grid: { left: 42, right: 44, top: 38, bottom: 28 },
      xAxis: {
        type: "category",
        data: dates,
        axisLabel: { color: gridTextColor, fontSize: 11 },
      },
      yAxis: [
        {
          type: "value",
          name: "家数",
          axisLabel: { color: gridTextColor, fontSize: 11 },
          splitLine: { lineStyle: { color: splitLineColor } },
        },
        {
          type: "value",
          name: "连板",
          minInterval: 1,
          axisLabel: { color: gridTextColor, fontSize: 11 },
          splitLine: { show: false },
        },
      ],
      series: [
        {
          name: "涨停家数",
          type: "bar",
          barMaxWidth: 16,
          itemStyle: { color: "#ef4444", borderRadius: [3, 3, 0, 0] },
          data: history.map((d) => d.zt_count),
        },
        {
          name: "炸板家数",
          type: "bar",
          barMaxWidth: 16,
          itemStyle: { color: "#f59e0b", borderRadius: [3, 3, 0, 0] },
          data: history.map((d) => d.zb_count),
        },
        {
          name: "跌停家数",
          type: "bar",
          barMaxWidth: 16,
          itemStyle: { color: "#16a34a", borderRadius: [3, 3, 0, 0] },
          data: history.map((d) => d.dt_count),
        },
        {
          name: "最高连板",
          type: "line",
          yAxisIndex: 1,
          smooth: 0.2,
          symbolSize: 7,
          lineStyle: { width: 2.5, color: "#8b5cf6" },
          itemStyle: { color: "#8b5cf6" },
          data: history.map((d) => d.max_height),
        },
      ],
    };
  }, [history, gridTextColor, splitLineColor]);

  // 3. 板块涨跌幅 × 主力净流入四象限气泡图
  const quadrantBoards: BoardDailyRecord[] =
    quadrantType === "行业"
      ? data?.industry_boards ?? []
      : data?.concept_boards ?? [];

  const quadrantOption = useMemo<EChartsOption | null>(() => {
    const valid = quadrantBoards.filter(
      (b) => b.pct_change !== null && b.main_net_inflow !== null
    );
    if (!valid.length) return null;

    // 概念576个全画会较拥挤，取成交额前160或涨跌幅/资金绝对值靠前160个保持可读性
    const picked =
      valid.length > 180
        ? [...valid]
            .sort(
              (a, b) =>
                (b.turnover_amount ?? 0) - (a.turnover_amount ?? 0)
            )
            .slice(0, 160)
        : valid;

    const maxAmt = Math.max(
      1,
      ...picked.map((b) => b.turnover_amount ?? 1)
    );

    const points = picked.map((b) => ({
      name: b.name,
      value: [
        b.pct_change ?? 0,
        b.main_net_inflow ?? 0,
        b.turnover_amount ?? 0,
        b.lead_stock || "-",
        b.lead_stock_pct ?? 0,
      ],
      itemStyle: {
        color:
          (b.pct_change ?? 0) >= 0 && (b.main_net_inflow ?? 0) >= 0
            ? "rgba(239, 68, 68, 0.78)"
            : (b.pct_change ?? 0) >= 0 && (b.main_net_inflow ?? 0) < 0
            ? "rgba(245, 158, 11, 0.72)"
            : (b.pct_change ?? 0) < 0 && (b.main_net_inflow ?? 0) >= 0
            ? "rgba(59, 130, 246, 0.72)"
            : "rgba(34, 197, 94, 0.72)",
      },
    }));

    return {
      tooltip: {
        trigger: "item",
        formatter: (p: unknown) => {
          const item = p as { name: string; value: [number, number, number, string, number] };
          const [pct, net, amt, lead, leadPct] = item.value;
          return `
            <div style="font-size:12px;line-height:1.6">
              <b>${item.name}</b><br/>
              涨跌幅：<b>${fmtPct(pct)}</b><br/>
              主力净流入：<b>${fmtAmountYi(net, true)}</b><br/>
              成交额：<b>${fmtAmountYi(amt)}</b><br/>
              领涨股：${lead} (${fmtPct(leadPct)})
            </div>
          `;
        },
      },
      grid: { left: 54, right: 24, top: 32, bottom: 38 },
      xAxis: {
        type: "value",
        name: "涨跌幅(%)",
        nameLocation: "middle",
        nameGap: 24,
        axisLabel: { color: gridTextColor, fontSize: 11 },
        splitLine: { lineStyle: { color: splitLineColor } },
      },
      yAxis: {
        type: "value",
        name: "主力净流入(亿)",
        axisLabel: { color: gridTextColor, fontSize: 11 },
        splitLine: { lineStyle: { color: splitLineColor } },
      },
      series: [
        {
          type: "scatter",
          data: points,
          symbolSize: (val: number[]) => {
            const amt = val[2] || 0;
            return Math.max(7, Math.min(34, 7 + Math.sqrt(amt / maxAmt) * 27));
          },
          label: {
            show: true,
            position: "top",
            fontSize: 10,
            color: gridTextColor,
            formatter: (p: unknown) => {
              const item = p as { name: string; value: number[] };
              const [pct, net] = item.value;
              if (Math.abs(pct) >= 2.2 || Math.abs(net) >= 8) {
                return item.name;
              }
              return "";
            },
          },
          markLine: {
            silent: true,
            symbol: "none",
            lineStyle: { type: "dashed", color: "#94a3b8", width: 1 },
            data: [{ xAxis: 0 }, { yAxis: 0 }],
          },
        },
      ],
    };
  }, [quadrantBoards, gridTextColor, splitLineColor]);

  // 4. 板块涨幅榜 & 资金流入/流出榜排行水平柱图
  const boardRankOption = useMemo<EChartsOption | null>(() => {
    const ind = data?.industry_boards ?? [];
    const con = data?.concept_boards ?? [];
    const topN = settings.top_n || 10;

    let list: BoardDailyRecord[] = [];
    let isFund = false;
    let metricName = "涨跌幅(%)";

    if (rankMode === "hy_pct") {
      list = [...ind]
        .filter((b) => b.pct_change !== null)
        .sort((a, b) => (b.pct_change ?? 0) - (a.pct_change ?? 0))
        .slice(0, topN);
    } else if (rankMode === "gn_pct") {
      list = [...con]
        .filter((b) => b.pct_change !== null)
        .sort((a, b) => (b.pct_change ?? 0) - (a.pct_change ?? 0))
        .slice(0, topN);
    } else if (rankMode === "hy_in") {
      isFund = true;
      metricName = "主力净流入(亿)";
      list = [...ind]
        .filter((b) => b.main_net_inflow !== null)
        .sort((a, b) => (b.main_net_inflow ?? 0) - (a.main_net_inflow ?? 0))
        .slice(0, topN);
    } else if (rankMode === "gn_in") {
      isFund = true;
      metricName = "主力净流入(亿)";
      list = [...con]
        .filter((b) => b.main_net_inflow !== null)
        .sort((a, b) => (b.main_net_inflow ?? 0) - (a.main_net_inflow ?? 0))
        .slice(0, topN);
    } else {
      isFund = true;
      metricName = "主力净流出(亿)";
      list = [...ind]
        .filter((b) => b.main_net_inflow !== null)
        .sort((a, b) => (a.main_net_inflow ?? 0) - (b.main_net_inflow ?? 0))
        .slice(0, topN);
    }

    if (!list.length) return null;
    const rev = [...list].reverse();

    return {
      tooltip: {
        trigger: "axis",
        axisPointer: { type: "shadow" },
        formatter: (params: unknown) => {
          const arr = Array.isArray(params) ? params : [];
          if (!arr.length) return "";
          const idx = arr[0].dataIndex as number;
          const b = rev[idx];
          return `
            <div style="font-size:12px;line-height:1.6">
              <b>${b.name}</b> (${b.code})<br/>
              涨跌幅：<b>${fmtPct(b.pct_change)}</b><br/>
              主力净流入：<b>${fmtAmountYi(b.main_net_inflow, true)}</b><br/>
              成交额：<b>${fmtAmountYi(b.turnover_amount)}</b><br/>
              领涨股：${b.lead_stock || "-"} (${fmtPct(b.lead_stock_pct)})
            </div>
          `;
        },
      },
      grid: { left: 12, right: 58, top: 14, bottom: 26, containLabel: true },
      xAxis: {
        type: "value",
        name: metricName,
        axisLabel: { color: gridTextColor, fontSize: 11 },
        splitLine: { lineStyle: { color: splitLineColor } },
      },
      yAxis: {
        type: "category",
        data: rev.map((b) => b.name),
        axisLabel: { color: gridTextColor, fontSize: 11, width: 90, overflow: "truncate" },
      },
      series: [
        {
          type: "bar",
          barMaxWidth: 16,
          data: rev.map((b) => {
            const v = isFund ? b.main_net_inflow ?? 0 : b.pct_change ?? 0;
            return {
              value: Number(v.toFixed(2)),
              label: {
                position: v >= 0 ? "right" : "left",
              },
              itemStyle: {
                color: v >= 0 ? "#ef4444" : "#16a34a",
                borderRadius: v >= 0 ? [0, 4, 4, 0] : [4, 0, 0, 4],
              },
            };
          }),
          label: {
            show: true,
            fontSize: 11,
            color: gridTextColor,
            formatter: (p: unknown) => {
              const item = p as { value: number };
              return isFund ? `${item.value}亿` : `${item.value}%`;
            },
          },
        },
      ],
    };
  }, [data?.industry_boards, data?.concept_boards, rankMode, settings.top_n, gridTextColor, splitLineColor]);

  // 5. 当日连板梯队分布柱图
  const ladderOption = useMemo<EChartsOption | null>(() => {
    const buckets = data?.ladder_distribution ?? [];
    if (!buckets.length) return null;
    return {
      tooltip: {
        trigger: "axis",
        axisPointer: { type: "shadow" },
        formatter: (params: unknown) => {
          const arr = Array.isArray(params) ? params : [];
          if (!arr.length) return "";
          const idx = arr[0].dataIndex as number;
          const b = buckets[idx];
          const preview = b.stocks.slice(0, 12).join("、");
          const suffix = b.stocks.length > 12 ? ` 等${b.stocks.length}只` : "";
          return `<div style="max-width:240px;white-space:normal;word-break:break-all;font-size:12px;line-height:1.5"><b>${b.label}：${b.count} 家</b><br/><span style="font-size:11px">${preview}${suffix}</span></div>`;
        },
      },
      grid: { left: 38, right: 16, top: 26, bottom: 28 },
      xAxis: {
        type: "category",
        data: buckets.map((b) => b.label),
        axisLabel: { color: gridTextColor, fontSize: 11 },
      },
      yAxis: {
        type: "value",
        minInterval: 1,
        axisLabel: { color: gridTextColor, fontSize: 11 },
        splitLine: { lineStyle: { color: splitLineColor } },
      },
      series: [
        {
          type: "bar",
          barMaxWidth: 28,
          data: buckets.map((b) => ({
            value: b.count,
            itemStyle: {
              color: b.days >= 3 ? "#dc2626" : b.days === 2 ? "#f97316" : "#3b82f6",
              borderRadius: [4, 4, 0, 0],
            },
          })),
          label: {
            show: true,
            position: "top",
            color: gridTextColor,
            fontSize: 11,
          },
        },
      ],
    };
  }, [data?.ladder_distribution, gridTextColor, splitLineColor]);

  // 6. 涨停行业集中度分布图
  const ztIndustryOption = useMemo<EChartsOption | null>(() => {
    const list = data?.limit_industry_distribution ?? [];
    if (!list.length) return null;
    const rev = [...list].reverse();
    return {
      tooltip: { trigger: "axis", axisPointer: { type: "shadow" } },
      grid: { left: 82, right: 34, top: 14, bottom: 24 },
      xAxis: {
        type: "value",
        minInterval: 1,
        axisLabel: { color: gridTextColor, fontSize: 11 },
        splitLine: { lineStyle: { color: splitLineColor } },
      },
      yAxis: {
        type: "category",
        data: rev.map((i) => i.industry),
        axisLabel: { color: gridTextColor, fontSize: 11, width: 74, overflow: "truncate" },
      },
      series: [
        {
          type: "bar",
          barMaxWidth: 16,
          itemStyle: { color: "#e11d48", borderRadius: [0, 4, 4, 0] },
          data: rev.map((i) => i.count),
          label: { show: true, position: "right", color: gridTextColor, fontSize: 11 },
        },
      ],
    };
  }, [data?.limit_industry_distribution, gridTextColor, splitLineColor]);

  // 7. 热点主线阶段环形图
  const hotStageOption = useMemo<EChartsOption | null>(() => {
    const list = data?.hot_stage_distribution ?? [];
    if (!list.length) return null;
    const colorMap: Record<string, string> = {
      主线候选: "#dc2626",
      强化: "#f97316",
      "异动/启动": "#eab308",
      "休整/断榜": "#94a3b8",
    };
    return {
      tooltip: { trigger: "item", formatter: "{b}: {c} 个 ({d}%)" },
      legend: {
        bottom: 0,
        textStyle: { color: gridTextColor, fontSize: 11 },
      },
      series: [
        {
          type: "pie",
          radius: ["44%", "68%"],
          center: ["50%", "44%"],
          label: { show: true, formatter: "{b}\n{c}", fontSize: 11, color: gridTextColor },
          data: list.map((item) => ({
            name: item.stage,
            value: item.count,
            itemStyle: { color: colorMap[item.stage] || "#64748b" },
          })),
        },
      ],
    };
  }, [data?.hot_stage_distribution, gridTextColor]);

  if (!loading && (!data || (!data.current && history.length === 0))) {
    return (
      <Card style={{ marginTop: 12 }}>
        <Empty
          image={Empty.PRESENTED_IMAGE_SIMPLE}
          description={
            <Space direction="vertical" size={4}>
              <Title level={5} style={{ margin: 0 }}>
                本地尚未收录任何 A 股复盘数据
              </Title>
              <Text type="secondary">
                所有数据均直接对接东方财富官方接口并存储在程序同级目录 SQLite 数据库中（不导出零散文件）。
              </Text>
            </Space>
          }
        >
          <Space wrap>
            <Button
              type="primary"
              size="large"
              icon={<CloudDownloadOutlined />}
              loading={crawling}
              onClick={onCrawlLatest}
            >
              立即采集最新交易日
            </Button>
            <Button
              size="large"
              icon={<HistoryOutlined />}
              loading={crawling}
              onClick={onCrawlAndBackfill}
            >
              采集最新 + 回补近 {settings.default_backfill_days} 日历史情绪
            </Button>
          </Space>
        </Empty>
      </Card>
    );
  }

  const up = current?.up_count ?? 0;
  const down = current?.down_count ?? 0;
  const flat = current?.flat_count ?? 0;
  const totalBreadth = up + down + flat;
  const upRatio = totalBreadth > 0 ? Math.round((up / totalBreadth) * 1000) / 10 : null;
  const scoreDiff =
    current?.sentiment_score != null && previous?.sentiment_score != null
      ? Number((current.sentiment_score - previous.sentiment_score).toFixed(1))
      : null;
  const amtDiff =
    current?.sh_sz_amount != null && previous?.sh_sz_amount != null
      ? Number((current.sh_sz_amount - previous.sh_sz_amount).toFixed(2))
      : null;

  return (
    <Spin spinning={loading}>
      <Space direction="vertical" size={12} style={{ width: "100%" }}>
        {/* 顶部 6 张核心 KPI 卡 */}
        <Row gutter={[12, 12]}>
          <Col xs={24} sm={12} md={8} xl={4}>
            <Card size="small" hoverable>
              <Statistic
                title={
                  <Space size={6}>
                    <FireOutlined style={{ color: getSentimentAccentColor(current?.sentiment_label || "") }} />
                    <span>市场情绪评分</span>
                  </Space>
                }
                value={current?.sentiment_score ?? "-"}
                precision={current?.sentiment_score != null ? 1 : 0}
                valueStyle={{
                  color: getSentimentAccentColor(current?.sentiment_label || ""),
                  fontWeight: 700,
                }}
                suffix={
                  <Tag
                    color={getSentimentTagColor(current?.sentiment_label || "")}
                    style={{ marginLeft: 6 }}
                  >
                    {current?.sentiment_label || "暂无"}
                  </Tag>
                }
              />
              <Text type="secondary" style={{ fontSize: 12 }}>
                较上日：
                {scoreDiff === null
                  ? "-"
                  : `${scoreDiff > 0 ? "+" : ""}${scoreDiff}`}
              </Text>
            </Card>
          </Col>

          <Col xs={24} sm={12} md={8} xl={4}>
            <Card size="small" hoverable>
              <Statistic
                title="涨停 / 跌停 / 炸板"
                value={current?.zt_count ?? "-"}
                valueStyle={{ color: "#cf1322", fontWeight: 700 }}
                suffix={
                  <span style={{ fontSize: 14, color: gridTextColor }}>
                    {" "}
                    / <span style={{ color: "#15803d" }}>{current?.dt_count ?? "-"}</span> /{" "}
                    <span style={{ color: "#d97706" }}>{current?.zb_count ?? "-"}</span>
                  </span>
                }
              />
              <Text type="secondary" style={{ fontSize: 12 }}>
                炸板率：
                {current?.zb_rate != null ? `${(current.zb_rate * 100).toFixed(1)}%` : "-"}
              </Text>
            </Card>
          </Col>

          <Col xs={24} sm={12} md={8} xl={4}>
            <Card size="small" hoverable>
              <Statistic
                title={
                  <Space size={6}>
                    <ThunderboltOutlined style={{ color: "#ea580c" }} />
                    <span>最高连板空间</span>
                  </Space>
                }
                value={current?.max_height ?? "-"}
                suffix={current?.max_height != null ? "板" : ""}
                valueStyle={{ color: "#ea580c", fontWeight: 700 }}
              />
              <Text
                type="secondary"
                ellipsis={{ tooltip: current?.max_height_stocks }}
                style={{ fontSize: 12, display: "block" }}
              >
                龙头：{current?.max_height_stocks || "-"}
              </Text>
            </Card>
          </Col>

          <Col xs={24} sm={12} md={8} xl={4}>
            <Card size="small" hoverable>
              <div style={{ display: "flex", justifyContent: "space-between", marginBottom: 4 }}>
                <Text type="secondary" style={{ fontSize: 13 }}>
                  市场广度 (涨/跌)
                </Text>
                <Text strong style={{ fontSize: 12 }}>
                  {upRatio !== null ? `红盘 ${upRatio}%` : current?.is_backfill ? "回补日无广度" : "-"}
                </Text>
              </div>
              {totalBreadth > 0 ? (
                <>
                  <div style={{ fontSize: 18, fontWeight: 700, marginBottom: 6 }}>
                    <span style={{ color: "#cf1322" }}>{up}</span>
                    <span style={{ color: "#94a3b8", margin: "0 6px" }}>/</span>
                    <span style={{ color: "#15803d" }}>{down}</span>
                  </div>
                  <Progress
                    percent={upRatio ?? 0}
                    showInfo={false}
                    strokeColor="#ef4444"
                    trailColor="#22c55e"
                    size="small"
                  />
                </>
              ) : (
                <Text type="secondary" style={{ fontSize: 12 }}>
                  {current?.is_backfill ? "历史回补日仅含指数成交额与涨跌停" : "暂无数据"}
                </Text>
              )}
            </Card>
          </Col>

          <Col xs={24} sm={12} md={8} xl={4}>
            <Card size="small" hoverable>
              <Statistic
                title="两市成交额"
                value={current?.sh_sz_amount ?? "-"}
                precision={current?.sh_sz_amount != null ? 0 : 0}
                suffix={current?.sh_sz_amount != null ? "亿" : ""}
                valueStyle={{ fontWeight: 700 }}
              />
              <Text type="secondary" style={{ fontSize: 12 }}>
                全A：{fmtAmountYi(current?.total_amount)}
                {amtDiff !== null && (
                  <span style={{ marginLeft: 6, color: getPctColor(amtDiff, isDark) }}>
                    ({amtDiff > 0 ? "+" : ""}
                    {amtDiff.toFixed(0)}亿)
                  </span>
                )}
              </Text>
            </Card>
          </Col>

          <Col xs={24} sm={12} md={8} xl={4}>
            <Card size="small" hoverable>
              <div style={{ display: "flex", alignItems: "center", gap: 6, marginBottom: 6 }}>
                <RiseOutlined style={{ color: "#3b82f6" }} />
                <Text type="secondary" style={{ fontSize: 13 }}>
                  主要指数表现
                </Text>
              </div>
              <Space direction="vertical" size={2} style={{ width: "100%", fontSize: 12 }}>
                <div style={{ display: "flex", justifyContent: "space-between" }}>
                  <span>上证指数</span>
                  <strong style={{ color: getPctColor(current?.sh_pct, isDark) }}>
                    {fmtPct(current?.sh_pct)}
                  </strong>
                </div>
                <div style={{ display: "flex", justifyContent: "space-between" }}>
                  <span>深证成指</span>
                  <strong style={{ color: getPctColor(current?.sz_pct, isDark) }}>
                    {fmtPct(current?.sz_pct)}
                  </strong>
                </div>
                <div style={{ display: "flex", justifyContent: "space-between" }}>
                  <span>北证50</span>
                  <strong style={{ color: getPctColor(current?.bj_pct, isDark) }}>
                    {fmtPct(current?.bj_pct)}
                  </strong>
                </div>
              </Space>
            </Card>
          </Col>
        </Row>

        {/* 第一排图表：情绪&量能历史走势 + 涨跌停&高度演变 */}
        <Row gutter={[12, 12]}>
          <Col xs={24} lg={13}>
            <Card
              size="small"
              title="市场情绪分 & 两市成交额历史走势"
              extra={
                <Segmented
                  size="small"
                  value={historyDays}
                  onChange={(v) => onChangeHistoryDays(Number(v))}
                  options={[
                    { label: "近15日", value: 15 },
                    { label: "近30日", value: 30 },
                    { label: "近60日", value: 60 },
                    { label: "全部", value: 0 },
                  ]}
                />
              }
            >
              <EChartBox option={sentimentTrendOption} height={300} isDark={isDark} />
            </Card>
          </Col>
          <Col xs={24} lg={11}>
            <Card size="small" title="涨跌停 / 炸板家数 & 最高连板演变">
              <EChartBox option={limitTrendOption} height={300} isDark={isDark} />
            </Card>
          </Col>
        </Row>

        {/* 第二排图表：板块涨跌×主力净流入四象限 + 板块榜单对比 */}
        <Row gutter={[12, 12]}>
          <Col xs={24} lg={13}>
            <Card
              size="small"
              title="板块涨跌幅 × 主力净流入四象限分布"
              extra={
                <Segmented
                  size="small"
                  value={quadrantType}
                  onChange={(v) => setQuadrantType(v as "行业" | "概念")}
                  options={[
                    { label: "行业板块", value: "行业" },
                    { label: "概念板块(成交前160)", value: "概念" },
                  ]}
                />
              }
            >
              <EChartBox
                option={quadrantOption}
                height={330}
                isDark={isDark}
                emptyText="当前日期为历史回补日，未采集板块截面；请切换到完整采集日"
              />
            </Card>
          </Col>
          <Col xs={24} lg={11}>
            <Card
              size="small"
              title={`板块 Top${settings.top_n} 多维排行`}
              extra={
                <Segmented
                  size="small"
                  value={rankMode}
                  onChange={(v) => setRankMode(v as typeof rankMode)}
                  options={[
                    { label: "行业涨幅", value: "hy_pct" },
                    { label: "概念涨幅", value: "gn_pct" },
                    { label: "行业流入", value: "hy_in" },
                    { label: "概念流入", value: "gn_in" },
                    { label: "行业流出", value: "hy_out" },
                  ]}
                />
              }
            >
              <EChartBox
                option={boardRankOption}
                height={330}
                isDark={isDark}
                emptyText="当前日期暂无板块榜单数据"
              />
            </Card>
          </Col>
        </Row>

        {/* 第三排图表：连板梯队 + 涨停行业集中度 + 主线热点阶段分布 */}
        <Row gutter={[12, 12]}>
          <Col xs={24} md={8}>
            <Card size="small" title="当日连板梯队分布">
              <EChartBox option={ladderOption} height={260} isDark={isDark} />
            </Card>
          </Col>
          <Col xs={24} md={9}>
            <Card size="small" title="涨停股行业集中度 (Top12)">
              <EChartBox option={ztIndustryOption} height={260} isDark={isDark} />
            </Card>
          </Col>
          <Col xs={24} md={7}>
            <Card size="small" title="主线热点阶段分布">
              <EChartBox option={hotStageOption} height={260} isDark={isDark} />
            </Card>
          </Col>
        </Row>
      </Space>
    </Spin>
  );
};
