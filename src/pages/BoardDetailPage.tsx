import React, { useEffect, useMemo, useState } from "react";
import {
  Card,
  Input,
  Modal,
  Progress,
  Segmented,
  Space,
  Switch,
  Tag,
  Typography,
} from "antd";
import { SearchOutlined, LineChartOutlined } from "@ant-design/icons";
import type { ColumnsType } from "antd/es/table";
import type { EChartsOption } from "echarts";
import { api } from "../api/tauri";
import { EChartBox } from "../components/EChartBox";
import { VirtualTableBox } from "../components/VirtualTableBox";
import type { AppSettings, BoardDailyRecord } from "../types";
import { fmtAmountYi, fmtNum, fmtPct, getPctColor } from "../utils/format";

const { Text } = Typography;

interface BoardDetailPageProps {
  tradeDate: string | null;
  settings: AppSettings;
  isDark: boolean;
  refreshSignal: number;
}

export const BoardDetailPage: React.FC<BoardDetailPageProps> = ({
  tradeDate,
  settings,
  isDark,
  refreshSignal,
}) => {
  const [rows, setRows] = useState<BoardDailyRecord[]>([]);
  const [loading, setLoading] = useState(false);
  const [sectorType, setSectorType] = useState<string>("全部");
  const [viewMode, setViewMode] = useState<
    "all" | "pct_top" | "pct_bottom" | "fund_in" | "fund_out"
  >("all");
  const [onlyNetPositive, setOnlyNetPositive] = useState(false);
  const [keyword, setKeyword] = useState("");

  const [selectedBoard, setSelectedBoard] = useState<BoardDailyRecord | null>(null);
  const [boardHistory, setBoardHistory] = useState<BoardDailyRecord[]>([]);
  const [historyLoading, setHistoryLoading] = useState(false);

  useEffect(() => {
    if (!tradeDate) {
      setRows([]);
      return;
    }
    let cancelled = false;
    setLoading(true);
    api
      .getBoardDaily(tradeDate, sectorType === "全部" ? null : sectorType)
      .then((res) => {
        if (!cancelled) setRows(res);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [tradeDate, sectorType, refreshSignal]);

  const handleOpenHistory = (rec: BoardDailyRecord) => {
    setSelectedBoard(rec);
    setHistoryLoading(true);
    api
      .getBoardHistory(rec.code, rec.sector_type, 30)
      .then((res) => setBoardHistory(res))
      .finally(() => setHistoryLoading(false));
  };

  const filteredRows = useMemo(() => {
    const kw = keyword.trim().toLowerCase();
    let list = rows.filter((r) => {
      if (onlyNetPositive && (r.main_net_inflow ?? 0) <= 0) return false;
      if (kw) {
        const hit =
          r.name.toLowerCase().includes(kw) ||
          r.code.toLowerCase().includes(kw) ||
          r.lead_stock.toLowerCase().includes(kw);
        if (!hit) return false;
      }
      return true;
    });

    const topN = settings.top_n || 10;
    if (viewMode === "pct_top") {
      list = [...list]
        .filter((r) => r.pct_change !== null)
        .sort((a, b) => (b.pct_change ?? 0) - (a.pct_change ?? 0))
        .slice(0, topN);
    } else if (viewMode === "pct_bottom") {
      list = [...list]
        .filter((r) => r.pct_change !== null)
        .sort((a, b) => (a.pct_change ?? 0) - (b.pct_change ?? 0))
        .slice(0, topN);
    } else if (viewMode === "fund_in") {
      list = [...list]
        .filter((r) => r.main_net_inflow !== null)
        .sort((a, b) => (b.main_net_inflow ?? 0) - (a.main_net_inflow ?? 0))
        .slice(0, topN);
    } else if (viewMode === "fund_out") {
      list = [...list]
        .filter((r) => r.main_net_inflow !== null)
        .sort((a, b) => (a.main_net_inflow ?? 0) - (b.main_net_inflow ?? 0))
        .slice(0, topN);
    }
    return list;
  }, [rows, keyword, onlyNetPositive, viewMode, settings.top_n]);

  const columns: ColumnsType<BoardDailyRecord> = useMemo(
    () => [
      {
        title: "类型",
        dataIndex: "sector_type",
        width: 72,
        render: (v: string) => (
          <Tag color={v === "行业" ? "blue" : v === "概念" ? "purple" : "cyan"}>{v}</Tag>
        ),
      },
      {
        title: "板块代码",
        dataIndex: "code",
        width: 96,
      },
      {
        title: "板块名称",
        dataIndex: "name",
        width: 155,
        render: (v: string, rec) => (
          <Space size={4}>
            <a onClick={() => handleOpenHistory(rec)} style={{ fontWeight: 600 }}>
              {v}
            </a>
            <LineChartOutlined
              style={{ fontSize: 12, color: "#94a3b8", cursor: "pointer" }}
              onClick={() => handleOpenHistory(rec)}
            />
          </Space>
        ),
      },
      {
        title: "涨跌幅",
        dataIndex: "pct_change",
        width: 95,
        sorter: (a, b) => (a.pct_change ?? -999) - (b.pct_change ?? -999),
        render: (v: number | null) => (
          <strong style={{ color: getPctColor(v, isDark) }}>{fmtPct(v)}</strong>
        ),
      },
      {
        title: "主力净流入",
        dataIndex: "main_net_inflow",
        width: 112,
        sorter: (a, b) => (a.main_net_inflow ?? -99999) - (b.main_net_inflow ?? -99999),
        render: (v: number | null) => (
          <span style={{ color: getPctColor(v, isDark), fontWeight: 500 }}>
            {fmtAmountYi(v, true)}
          </span>
        ),
      },
      {
        title: "净流入占比",
        dataIndex: "main_net_ratio",
        width: 102,
        sorter: (a, b) => (a.main_net_ratio ?? -999) - (b.main_net_ratio ?? -999),
        render: (v: number | null) => (
          <span style={{ color: getPctColor(v, isDark) }}>{fmtPct(v)}</span>
        ),
      },
      {
        title: "成交额",
        dataIndex: "turnover_amount",
        width: 105,
        sorter: (a, b) => (a.turnover_amount ?? -1) - (b.turnover_amount ?? -1),
        render: (v: number | null) => fmtAmountYi(v),
      },
      {
        title: "换手率",
        dataIndex: "turnover_rate",
        width: 85,
        sorter: (a, b) => (a.turnover_rate ?? -1) - (b.turnover_rate ?? -1),
        render: (v: number | null) => (v !== null ? `${fmtNum(v)}%` : "-"),
      },
      {
        title: "涨/跌家数",
        dataIndex: "up_count",
        width: 135,
        render: (_: unknown, rec) => {
          const up = rec.up_count ?? 0;
          const down = rec.down_count ?? 0;
          const total = up + down;
          const pct = total > 0 ? (up / total) * 100 : 50;
          return (
            <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
              <span style={{ fontSize: 12, minWidth: 46 }}>
                <span style={{ color: "#cf1322" }}>{up}</span>/
                <span style={{ color: "#15803d" }}>{down}</span>
              </span>
              <Progress
                percent={pct}
                showInfo={false}
                size="small"
                strokeColor="#ef4444"
                trailColor="#22c55e"
                style={{ width: 56, margin: 0 }}
              />
            </div>
          );
        },
      },
      {
        title: "领涨股",
        dataIndex: "lead_stock",
        width: 165,
        render: (v: string, rec) =>
          v ? (
            <Space size={4}>
              <span>{v}</span>
              {rec.lead_stock_pct !== null && (
                <span style={{ color: getPctColor(rec.lead_stock_pct, isDark), fontSize: 12 }}>
                  ({fmtPct(rec.lead_stock_pct)})
                </span>
              )}
            </Space>
          ) : (
            "-"
          ),
      },
      {
        title: "涨幅排名",
        dataIndex: "pct_rank",
        width: 88,
        sorter: (a, b) => (a.pct_rank ?? 9999) - (b.pct_rank ?? 9999),
        render: (v: number | null) => (v !== null ? `#${v}` : "-"),
      },
      {
        title: "资金排名",
        dataIndex: "fund_rank",
        width: 88,
        sorter: (a, b) => (a.fund_rank ?? 9999) - (b.fund_rank ?? 9999),
        render: (v: number | null) => (v !== null ? `#${v}` : "-"),
      },
    ],
    [isDark]
  );

  const historyChartOption = useMemo<EChartsOption | null>(() => {
    if (!boardHistory.length) return null;
    const textCol = isDark ? "#cbd5e1" : "#475569";
    return {
      tooltip: { trigger: "axis", axisPointer: { type: "cross" } },
      legend: {
        data: ["涨跌幅(%)", "主力净流入(亿)"],
        textStyle: { color: textCol },
      },
      grid: { left: 46, right: 50, top: 38, bottom: 28 },
      xAxis: {
        type: "category",
        data: boardHistory.map((b) => b.trade_date.slice(5)),
        axisLabel: { color: textCol },
      },
      yAxis: [
        {
          type: "value",
          name: "涨跌幅(%)",
          axisLabel: { color: textCol },
        },
        {
          type: "value",
          name: "净流入(亿)",
          axisLabel: { color: textCol },
          splitLine: { show: false },
        },
      ],
      series: [
        {
          name: "主力净流入(亿)",
          type: "bar",
          yAxisIndex: 1,
          barMaxWidth: 20,
          data: boardHistory.map((b) => ({
            value: b.main_net_inflow ?? 0,
            itemStyle: {
              color: (b.main_net_inflow ?? 0) >= 0 ? "rgba(239,68,68,0.55)" : "rgba(22,163,74,0.55)",
            },
          })),
        },
        {
          name: "涨跌幅(%)",
          type: "line",
          smooth: 0.2,
          lineStyle: { width: 2.5, color: "#3b82f6" },
          itemStyle: { color: "#3b82f6" },
          data: boardHistory.map((b) => b.pct_change ?? 0),
        },
      ],
    };
  }, [boardHistory, isDark]);

  const typeOptions = useMemo(() => {
    const base = [
      { label: "全部", value: "全部" },
      { label: "行业", value: "行业" },
      { label: "概念", value: "概念" },
    ];
    if (settings.include_region_boards) {
      base.push({ label: "地域", value: "地域" });
    }
    return base;
  }, [settings.include_region_boards]);

  return (
    <Card
      size="small"
      style={{ height: "calc(100vh - 104px)", display: "flex", flexDirection: "column" }}
      styles={{
        body: {
          flex: 1,
          display: "flex",
          flexDirection: "column",
          overflow: "hidden",
          gap: 10,
        },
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
            options={typeOptions}
          />
          <Segmented
            value={viewMode}
            onChange={(v) => setViewMode(v as typeof viewMode)}
            options={[
              { label: "全量板块", value: "all" },
              { label: `涨幅 Top${settings.top_n}`, value: "pct_top" },
              { label: `跌幅 Top${settings.top_n}`, value: "pct_bottom" },
              { label: `净流入 Top${settings.top_n}`, value: "fund_in" },
              { label: `净流出 Top${settings.top_n}`, value: "fund_out" },
            ]}
          />
        </Space>

        <Space wrap size={10}>
          <Space size={6}>
            <Switch
              size="small"
              checked={onlyNetPositive}
              onChange={setOnlyNetPositive}
            />
            <Text style={{ fontSize: 13 }}>仅看净流入&gt;0</Text>
          </Space>
          <Input
            allowClear
            prefix={<SearchOutlined />}
            placeholder="搜板块名 / 代码 / 领涨股"
            value={keyword}
            onChange={(e) => setKeyword(e.target.value)}
            style={{ width: 220 }}
          />
          <Text type="secondary" style={{ fontSize: 12 }}>
            共 {filteredRows.length} 个板块（点击板块可看多日趋势）
          </Text>
        </Space>
      </div>

      <VirtualTableBox<BoardDailyRecord>
        rowKey={(r) => `${r.sector_type}-${r.code}`}
        loading={loading}
        columns={columns}
        dataSource={filteredRows}
        size={settings.table_density === "compact" ? "small" : "middle"}
      />

      <Modal
        open={!!selectedBoard}
        title={
          selectedBoard
            ? `${selectedBoard.name} (${selectedBoard.code} · ${selectedBoard.sector_type}) 多日趋势`
            : ""
        }
        onCancel={() => setSelectedBoard(null)}
        footer={null}
        width={760}
      >
        {historyLoading ? (
          <div style={{ height: 320, display: "flex", alignItems: "center", justifyContent: "center" }}>
            <Text type="secondary">加载历史表现中...</Text>
          </div>
        ) : (
          <EChartBox
            option={historyChartOption}
            height={320}
            isDark={isDark}
            emptyText="该板块仅采集了单日数据，后续每日复盘后将自动形成连续曲线"
          />
        )}
      </Modal>
    </Card>
  );
};
