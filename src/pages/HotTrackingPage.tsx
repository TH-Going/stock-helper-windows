import React, { useEffect, useMemo, useState } from "react";
import { Card, Input, Segmented, Space, Switch, Tag, Typography } from "antd";
import { FireOutlined, SearchOutlined } from "@ant-design/icons";
import type { ColumnsType } from "antd/es/table";
import type { EChartsOption } from "echarts";
import { api } from "../api/tauri";
import { EChartBox } from "../components/EChartBox";
import { VirtualTableBox } from "../components/VirtualTableBox";
import type { AppSettings, HotTrackingRecord } from "../types";
import { fmtAmountYi, fmtPct, getPctColor, getStageTagColor } from "../utils/format";

const { Text } = Typography;

interface HotTrackingPageProps {
  settings: AppSettings;
  isDark: boolean;
  refreshSignal: number;
}

export const HotTrackingPage: React.FC<HotTrackingPageProps> = ({
  settings,
  isDark,
  refreshSignal,
}) => {
  const [rows, setRows] = useState<HotTrackingRecord[]>([]);
  const [loading, setLoading] = useState(false);
  const [sectorType, setSectorType] = useState<string>("全部");
  const [stageFilter, setStageFilter] = useState<string>("全部");
  const [onlyTodayHit, setOnlyTodayHit] = useState(false);
  const [onlyResonance, setOnlyResonance] = useState(false);
  const [keyword, setKeyword] = useState("");

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    api
      .getHotTracking(sectorType === "全部" ? null : sectorType)
      .then((res) => {
        if (!cancelled) setRows(res);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [sectorType, refreshSignal]);

  const filteredRows = useMemo(() => {
    const kw = keyword.trim().toLowerCase();
    return rows.filter((r) => {
      if (onlyTodayHit && !r.is_today_hit) return false;
      if (onlyResonance && !r.is_today_resonance && r.resonance_hits <= 0) return false;
      if (stageFilter !== "全部" && r.stage !== stageFilter) return false;
      if (kw) {
        const hit =
          r.name.toLowerCase().includes(kw) || r.code.toLowerCase().includes(kw);
        if (!hit) return false;
      }
      return true;
    });
  }, [rows, onlyTodayHit, onlyResonance, stageFilter, keyword]);

  const chartOption = useMemo<EChartsOption | null>(() => {
    const top = [...filteredRows]
      .sort(
        (a, b) =>
          Number(b.is_today_resonance) - Number(a.is_today_resonance) ||
          b.current_streak - a.current_streak ||
          b.recent_5d_hits - a.recent_5d_hits ||
          b.total_hits - a.total_hits
      )
      .slice(0, 12);
    if (!top.length) return null;
    const rev = [...top].reverse();
    const textCol = isDark ? "#cbd5e1" : "#475569";
    return {
      tooltip: {
        trigger: "axis",
        axisPointer: { type: "shadow" },
        formatter: (params: unknown) => {
          const arr = Array.isArray(params) ? params : [];
          if (!arr.length) return "";
          const idx = arr[0].dataIndex as number;
          const item = rev[idx];
          return `
            <div style="font-size:12px;line-height:1.6">
              <b>${item.name}</b> (${item.sector_type} · ${item.stage})<br/>
              来源：<b>${item.hit_sources || "历史曾上榜"}</b> · 最佳排名：<b>#${item.best_rank ?? "-"}</b><br/>
              当前连续上榜：<b>${item.current_streak} 天</b>（历史最长 ${item.max_streak} 天）<br/>
              累计上榜 ${item.total_hits} 次 / 双榜共振 ${item.resonance_hits} 次<br/>
              最新涨跌：${fmtPct(item.latest_pct)} / 净流入：${fmtAmountYi(item.latest_net_inflow, true)}
            </div>
          `;
        },
      },
      legend: {
        data: ["当前连续上榜天数", "近5日上榜次数", "累计双榜共振次数"],
        textStyle: { color: textCol, fontSize: 11 },
      },
      grid: { left: 16, right: 32, top: 30, bottom: 18, containLabel: true },
      xAxis: {
        type: "value",
        minInterval: 1,
        axisLabel: { color: textCol, fontSize: 11 },
      },
      yAxis: {
        type: "category",
        data: rev.map((r) => `${r.name}`),
        axisLabel: { color: textCol, fontSize: 11, width: 95, overflow: "truncate" },
      },
      series: [
        {
          name: "当前连续上榜天数",
          type: "bar",
          barMaxWidth: 11,
          itemStyle: { color: "#ef4444", borderRadius: [0, 3, 3, 0] },
          data: rev.map((r) => r.current_streak),
        },
        {
          name: "近5日上榜次数",
          type: "bar",
          barMaxWidth: 11,
          itemStyle: { color: "#f59e0b", borderRadius: [0, 3, 3, 0] },
          data: rev.map((r) => r.recent_5d_hits),
        },
        {
          name: "累计双榜共振次数",
          type: "bar",
          barMaxWidth: 11,
          itemStyle: { color: "#8b5cf6", borderRadius: [0, 3, 3, 0] },
          data: rev.map((r) => r.resonance_hits),
        },
      ],
    };
  }, [filteredRows, isDark]);

  const columns: ColumnsType<HotTrackingRecord> = useMemo(
    () => [
      {
        title: "类型",
        dataIndex: "sector_type",
        width: 68,
        render: (v: string) => <Tag color={v === "行业" ? "blue" : "purple"}>{v}</Tag>,
      },
      {
        title: "板块名称",
        dataIndex: "name",
        width: 145,
        render: (v: string, r) => (
          <Space size={4}>
            <strong>{v}</strong>
            <Text type="secondary" style={{ fontSize: 11 }}>
              {r.code}
            </Text>
          </Space>
        ),
      },
      {
        title: "当日上榜来源",
        dataIndex: "hit_sources",
        width: 108,
        render: (v: string, r) => {
          if (!r.is_today_hit || !v) return <Text type="secondary">-</Text>;
          if (v === "双榜共振") {
            return (
              <Tag color="red" icon={<FireOutlined />}>
                双榜共振
              </Tag>
            );
          }
          return <Tag color={v === "涨幅榜" ? "volcano" : "cyan"}>{v}</Tag>;
        },
      },
      {
        title: "主线阶段",
        dataIndex: "stage",
        width: 100,
        render: (v: string) => <Tag color={getStageTagColor(v)}>{v}</Tag>,
      },
      {
        title: "当前连榜",
        dataIndex: "current_streak",
        width: 88,
        sorter: (a, b) => a.current_streak - b.current_streak,
        render: (v: number) => (
          <strong style={{ color: v >= 3 ? "#cf1322" : v > 0 ? "#ea580c" : "#94a3b8" }}>
            {v} 天
          </strong>
        ),
      },
      {
        title: "最佳排名",
        dataIndex: "best_rank",
        width: 84,
        sorter: (a, b) => (a.best_rank ?? 999) - (b.best_rank ?? 999),
        render: (v: number | null) =>
          v !== null ? <Tag color={v <= 3 ? "gold" : "default"}>#{v}</Tag> : "-",
      },
      {
        title: "共振次数",
        dataIndex: "resonance_hits",
        width: 86,
        sorter: (a, b) => a.resonance_hits - b.resonance_hits,
        render: (v: number) => (v > 0 ? <strong style={{ color: "#8b5cf6" }}>{v} 次</strong> : "0"),
      },
      {
        title: "历史最长",
        dataIndex: "max_streak",
        width: 84,
        sorter: (a, b) => a.max_streak - b.max_streak,
        render: (v: number) => `${v} 天`,
      },
      {
        title: "近5日/累计",
        dataIndex: "recent_5d_hits",
        width: 92,
        sorter: (a, b) => a.recent_5d_hits - b.recent_5d_hits,
        render: (v: number, r) => `${v} / ${r.total_hits}`,
      },
      {
        title: "最新涨跌幅",
        dataIndex: "latest_pct",
        width: 96,
        sorter: (a, b) => (a.latest_pct ?? -999) - (b.latest_pct ?? -999),
        render: (v: number | null) => (
          <span style={{ color: getPctColor(v, isDark), fontWeight: 600 }}>{fmtPct(v)}</span>
        ),
      },
      {
        title: "最新净流入",
        dataIndex: "latest_net_inflow",
        width: 105,
        sorter: (a, b) => (a.latest_net_inflow ?? -9999) - (b.latest_net_inflow ?? -9999),
        render: (v: number | null) => (
          <span style={{ color: getPctColor(v, isDark) }}>{fmtAmountYi(v, true)}</span>
        ),
      },
      {
        title: "最近上榜日",
        dataIndex: "last_date",
        width: 104,
        sorter: (a, b) => a.last_date.localeCompare(b.last_date),
      },
    ],
    [isDark]
  );

  const modeLabel =
    settings.hot_tracking_mode === "both"
      ? "涨幅榜 + 资金流入榜双榜共振"
      : settings.hot_tracking_mode === "fund_only"
      ? "资金流入榜"
      : "涨幅榜";

  return (
    <Space direction="vertical" size={12} style={{ width: "100%", height: "calc(100vh - 104px)" }}>
      <Card
        size="small"
        title={`主线热点活跃排行（基于连续交易日 ${modeLabel} Top${settings.top_n} 自动重算）`}
      >
        <EChartBox
          option={chartOption}
          height={250}
          isDark={isDark}
          emptyText="暂无热点追踪记录，请先采集至少 1 个交易日的板块数据"
        />
      </Card>

      <Card
        size="small"
        style={{ height: "calc(100vh - 438px)", minHeight: 300, display: "flex", flexDirection: "column" }}
        styles={{
          body: { flex: 1, display: "flex", flexDirection: "column", overflow: "hidden", gap: 10 },
        }}
      >
        <div
          style={{
            display: "flex",
            flexWrap: "wrap",
            gap: 10,
            alignItems: "center",
            justifyContent: "space-between",
          }}
        >
          <Space wrap size={8}>
            <Segmented
              value={sectorType}
              onChange={(v) => setSectorType(String(v))}
              options={[
                { label: "全部", value: "全部" },
                { label: "行业", value: "行业" },
                { label: "概念", value: "概念" },
              ]}
            />
            <Segmented
              value={stageFilter}
              onChange={(v) => setStageFilter(String(v))}
              options={[
                { label: "全部阶段", value: "全部" },
                { label: "主线候选", value: "主线候选" },
                { label: "强化", value: "强化" },
                { label: "异动/启动", value: "异动/启动" },
                { label: "休整/断榜", value: "休整/断榜" },
              ]}
            />
          </Space>
          <Space wrap size={10}>
            <Space size={6}>
              <Switch size="small" checked={onlyTodayHit} onChange={setOnlyTodayHit} />
              <Text style={{ fontSize: 13 }}>仅看今日在榜</Text>
            </Space>
            <Space size={6}>
              <Switch size="small" checked={onlyResonance} onChange={setOnlyResonance} />
              <Text style={{ fontSize: 13 }}>仅看双榜共振</Text>
            </Space>
            <Input
              allowClear
              prefix={<SearchOutlined />}
              placeholder="搜板块名 / 代码"
              value={keyword}
              onChange={(e) => setKeyword(e.target.value)}
              style={{ width: 175 }}
            />
            <Text type="secondary" style={{ fontSize: 12 }}>
              共 {filteredRows.length} 个热点板块
            </Text>
          </Space>
        </div>

        <VirtualTableBox<HotTrackingRecord>
          rowKey="board_key"
          loading={loading}
          columns={columns}
          dataSource={filteredRows}
          minHeight={210}
          size={settings.table_density === "compact" ? "small" : "middle"}
        />
      </Card>
    </Space>
  );
};
