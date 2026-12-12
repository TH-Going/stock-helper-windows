import React, { useEffect, useMemo, useState } from "react";
import {
  Alert,
  Button,
  Card,
  Empty,
  Input,
  Popconfirm,
  Segmented,
  Select,
  Space,
  Tag,
  Typography,
  message,
} from "antd";
import {
  CameraOutlined,
  DeleteOutlined,
  SearchOutlined,
  SwapRightOutlined,
} from "@ant-design/icons";
import type { ColumnsType } from "antd/es/table";
import type { EChartsOption } from "echarts";
import { api } from "../api/tauri";
import { EChartBox } from "../components/EChartBox";
import { VirtualTableBox } from "../components/VirtualTableBox";
import type {
  AppSettings,
  IntradayBoardSnapRecord,
  IntradaySnapshotRecord,
  SnapshotDiffRow,
} from "../types";
import { fmtAmountYi, fmtPct, getPctColor } from "../utils/format";

const { Text } = Typography;

interface IntradaySnapshotPageProps {
  tradeDate: string | null;
  settings: AppSettings;
  isDark: boolean;
  refreshSignal: number;
  crawling: boolean;
  onCrawlSnapshot: () => void;
}

export const IntradaySnapshotPage: React.FC<IntradaySnapshotPageProps> = ({
  tradeDate,
  settings,
  isDark,
  refreshSignal,
  crawling,
  onCrawlSnapshot,
}) => {
  const [snapshots, setSnapshots] = useState<IntradaySnapshotRecord[]>([]);
  const [baseId, setBaseId] = useState<number | null>(null);
  const [currId, setCurrId] = useState<number | null>(null);
  const [diffRows, setDiffRows] = useState<SnapshotDiffRow[]>([]);
  const [singleBoards, setSingleBoards] = useState<IntradayBoardSnapRecord[]>([]);
  const [loading, setLoading] = useState(false);

  const [sectorFilter, setSectorFilter] = useState<string>("全部");
  const [statusFilter, setStatusFilter] = useState<string>("全部");
  const [keyword, setKeyword] = useState("");

  const loadSnapshots = async (d: string) => {
    setLoading(true);
    try {
      const list = await api.getIntradaySnapshots(d);
      setSnapshots(list);
      if (list.length >= 2) {
        setBaseId((prev) =>
          prev && list.some((x) => x.id === prev) ? prev : list[0].id
        );
        setCurrId(list[list.length - 1].id);
      } else if (list.length === 1) {
        setBaseId(list[0].id);
        setCurrId(list[0].id);
      } else {
        setBaseId(null);
        setCurrId(null);
      }
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (!tradeDate) {
      setSnapshots([]);
      setBaseId(null);
      setCurrId(null);
      return;
    }
    loadSnapshots(tradeDate);
  }, [tradeDate, refreshSignal]);

  useEffect(() => {
    if (!baseId || !currId) {
      setDiffRows([]);
      setSingleBoards([]);
      return;
    }
    if (baseId === currId) {
      setDiffRows([]);
      api.getSnapshotBoards(currId).then(setSingleBoards);
    } else {
      setSingleBoards([]);
      api.compareSnapshots(baseId, currId).then(setDiffRows);
    }
  }, [baseId, currId]);

  const handleDeleteSnapshot = async (id: number) => {
    try {
      await api.deleteIntradaySnapshot(id);
      message.success("已删除该盘中快照");
      if (tradeDate) await loadSnapshots(tradeDate);
    } catch (e) {
      message.error(`删除失败: ${String(e)}`);
    }
  };

  const chartOption = useMemo<EChartsOption | null>(() => {
    if (!snapshots.length) return null;
    const textCol = isDark ? "#cbd5e1" : "#475569";
    const splitCol = isDark ? "rgba(148,163,184,0.14)" : "rgba(15,23,42,0.08)";

    return {
      tooltip: {
        trigger: "axis",
        axisPointer: { type: "cross" },
        formatter: (params: unknown) => {
          const arr = Array.isArray(params) ? params : [];
          if (!arr.length) return "";
          const idx = arr[0].dataIndex as number;
          const s = snapshots[idx];
          if (!s) return "";
          return `
            <div style="font-size:12px;line-height:1.6">
              <b>${s.trade_date} ${s.captured_time}</b> (${s.source_note})<br/>
              情绪分：<b>${s.sentiment_score ?? "-"}</b> (${s.sentiment_label})<br/>
              两市成交额：<b>${fmtAmountYi(s.sh_sz_amount)}</b><br/>
              涨停/跌停/炸板：${s.zt_count ?? "-"} / ${s.dt_count ?? "-"} / ${s.zb_count ?? "-"}
            </div>
          `;
        },
      },
      legend: {
        data: ["情绪分", "两市成交额(亿)", "涨停家数", "炸板家数"],
        textStyle: { color: textCol, fontSize: 11 },
      },
      grid: { left: 46, right: 56, top: 36, bottom: 26 },
      xAxis: {
        type: "category",
        data: snapshots.map((s) => s.captured_time),
        axisLabel: { color: textCol, fontSize: 11 },
      },
      yAxis: [
        {
          type: "value",
          name: "情绪 / 家数",
          axisLabel: { color: textCol, fontSize: 11 },
          splitLine: { lineStyle: { color: splitCol } },
        },
        {
          type: "value",
          name: "成交额(亿)",
          axisLabel: { color: textCol, fontSize: 11 },
          splitLine: { show: false },
        },
      ],
      series: [
        {
          name: "两市成交额(亿)",
          type: "bar",
          yAxisIndex: 1,
          barMaxWidth: 22,
          itemStyle: {
            color: isDark ? "rgba(56,189,248,0.35)" : "rgba(59,130,246,0.28)",
          },
          data: snapshots.map((s) => s.sh_sz_amount),
        },
        {
          name: "情绪分",
          type: "line",
          smooth: 0.2,
          symbolSize: 7,
          lineStyle: { width: 2.5, color: "#ef4444" },
          itemStyle: { color: "#ef4444" },
          data: snapshots.map((s) => s.sentiment_score),
        },
        {
          name: "涨停家数",
          type: "line",
          smooth: 0.2,
          lineStyle: { width: 2, color: "#f97316" },
          itemStyle: { color: "#f97316" },
          data: snapshots.map((s) => s.zt_count),
        },
        {
          name: "炸板家数",
          type: "line",
          smooth: 0.2,
          lineStyle: { width: 2, type: "dashed", color: "#eab308" },
          itemStyle: { color: "#eab308" },
          data: snapshots.map((s) => s.zb_count),
        },
      ],
    };
  }, [snapshots, isDark]);

  const filteredDiffRows = useMemo(() => {
    const kw = keyword.trim().toLowerCase();
    return diffRows.filter((r) => {
      if (sectorFilter !== "全部" && r.sector_type !== sectorFilter) return false;
      if (statusFilter !== "全部" && r.status !== statusFilter) return false;
      if (kw) {
        const hit =
          r.name.toLowerCase().includes(kw) ||
          r.code.toLowerCase().includes(kw) ||
          r.lead_stock.toLowerCase().includes(kw);
        if (!hit) return false;
      }
      return true;
    });
  }, [diffRows, sectorFilter, statusFilter, keyword]);

  const filteredSingleRows = useMemo(() => {
    const kw = keyword.trim().toLowerCase();
    return singleBoards.filter((r) => {
      if (sectorFilter !== "全部" && r.sector_type !== sectorFilter) return false;
      if (kw) {
        const hit =
          r.name.toLowerCase().includes(kw) ||
          r.code.toLowerCase().includes(kw) ||
          r.lead_stock.toLowerCase().includes(kw);
        if (!hit) return false;
      }
      return true;
    });
  }, [singleBoards, sectorFilter, keyword]);

  const diffColumns: ColumnsType<SnapshotDiffRow> = useMemo(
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
        title: "异动状态",
        dataIndex: "status",
        width: 96,
        render: (v: string) => {
          const col =
            v === "新晋上榜" ? "red" : v === "持续在榜" ? "blue" : "default";
          return <Tag color={col}>{v}</Tag>;
        },
      },
      {
        title: "基准→当前涨幅",
        dataIndex: "curr_pct",
        width: 155,
        render: (_: unknown, r) => (
          <Space size={4} style={{ fontSize: 12 }}>
            <span style={{ color: getPctColor(r.base_pct, isDark) }}>
              {fmtPct(r.base_pct)}
            </span>
            <SwapRightOutlined style={{ color: "#94a3b8" }} />
            <strong style={{ color: getPctColor(r.curr_pct, isDark) }}>
              {fmtPct(r.curr_pct)}
            </strong>
          </Space>
        ),
      },
      {
        title: "Δ涨幅变化",
        dataIndex: "delta_pct",
        width: 100,
        sorter: (a, b) => (a.delta_pct ?? -999) - (b.delta_pct ?? -999),
        render: (v: number | null) => (
          <strong style={{ color: getPctColor(v, isDark) }}>{fmtPct(v)}</strong>
        ),
      },
      {
        title: "Δ主力净流入",
        dataIndex: "delta_net",
        width: 115,
        sorter: (a, b) => (a.delta_net ?? -9999) - (b.delta_net ?? -9999),
        render: (v: number | null) => (
          <span style={{ color: getPctColor(v, isDark), fontWeight: 600 }}>
            {fmtAmountYi(v, true)}
          </span>
        ),
      },
      {
        title: "当前净流入",
        dataIndex: "curr_net",
        width: 108,
        sorter: (a, b) => (a.curr_net ?? -9999) - (b.curr_net ?? -9999),
        render: (v: number | null) => (
          <span style={{ color: getPctColor(v, isDark) }}>
            {fmtAmountYi(v, true)}
          </span>
        ),
      },
      {
        title: "最佳排名变化",
        dataIndex: "rank_delta",
        width: 120,
        sorter: (a, b) => (a.rank_delta ?? -999) - (b.rank_delta ?? -999),
        render: (_: unknown, r) => (
          <Space size={4} style={{ fontSize: 12 }}>
            <span>
              #{r.base_rank ?? "-"} → #{r.curr_rank ?? "-"}
            </span>
            {r.rank_delta !== null && r.rank_delta !== 0 && (
              <Tag color={r.rank_delta > 0 ? "red" : "green"}>
                {r.rank_delta > 0 ? `↑${r.rank_delta}` : `↓${Math.abs(r.rank_delta)}`}
              </Tag>
            )}
          </Space>
        ),
      },
      {
        title: "领涨股",
        dataIndex: "lead_stock",
        width: 110,
        render: (v: string) => v || "-",
      },
    ],
    [isDark]
  );

  const singleColumns: ColumnsType<IntradayBoardSnapRecord> = useMemo(
    () => [
      {
        title: "类型",
        dataIndex: "sector_type",
        width: 72,
        render: (v: string) => <Tag color={v === "行业" ? "blue" : "purple"}>{v}</Tag>,
      },
      { title: "板块代码", dataIndex: "code", width: 92 },
      {
        title: "板块名称",
        dataIndex: "name",
        width: 150,
        render: (v: string) => <strong>{v}</strong>,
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
        sorter: (a, b) => (a.main_net_inflow ?? -9999) - (b.main_net_inflow ?? -9999),
        render: (v: number | null) => (
          <span style={{ color: getPctColor(v, isDark) }}>{fmtAmountYi(v, true)}</span>
        ),
      },
      {
        title: "涨幅排名",
        dataIndex: "pct_rank",
        width: 90,
        render: (v: number | null) => (v !== null ? `#${v}` : "-"),
      },
      {
        title: "资金排名",
        dataIndex: "fund_rank",
        width: 90,
        render: (v: number | null) => (v !== null ? `#${v}` : "-"),
      },
      {
        title: "领涨股",
        dataIndex: "lead_stock",
        width: 120,
        render: (v: string) => v || "-",
      },
    ],
    [isDark]
  );

  if (!tradeDate || (!loading && snapshots.length === 0)) {
    return (
      <Card size="small">
        <Empty
          image={Empty.PRESENTED_IMAGE_SIMPLE}
          description={
            <Space direction="vertical" size={4}>
              <Text strong>
                {tradeDate ? `${tradeDate} 暂无盘中快照记录` : "暂无交易日数据"}
              </Text>
              <Text type="secondary">
                每次点击「采集最新交易日」或开启后台定时盘中抓拍，都会自动在本地数据库留存带时间戳的盘中快照用于时段对比。
              </Text>
            </Space>
          }
        >
          <Button
            type="primary"
            icon={<CameraOutlined />}
            loading={crawling}
            onClick={onCrawlSnapshot}
          >
            立即拍一次快照
          </Button>
        </Empty>
      </Card>
    );
  }

  const snapOptions = snapshots.map((s) => ({
    label: `${s.captured_time} · 情绪${s.sentiment_score ?? "-"} · 涨停${s.zt_count ?? "-"}`,
    value: s.id,
  }));

  const isSameSnap = baseId === currId;

  return (
    <Space direction="vertical" size={12} style={{ width: "100%", height: "calc(100vh - 104px)" }}>
      <Card
        size="small"
        title={
          <Space>
            <span>盘中情绪与量能演变（{tradeDate}）</span>
            <Tag color="blue">已存 {snapshots.length} 个时刻快照</Tag>
          </Space>
        }
        extra={
          <Space wrap size={8}>
            <Button
              type="primary"
              size="small"
              icon={<CameraOutlined />}
              loading={crawling}
              onClick={onCrawlSnapshot}
            >
              立即拍一次快照
            </Button>
            {currId && (
              <Popconfirm
                title="确认删除当前右侧选中时刻的快照？"
                onConfirm={() => handleDeleteSnapshot(currId)}
              >
                <Button size="small" danger icon={<DeleteOutlined />}>
                  删除当前快照
                </Button>
              </Popconfirm>
            )}
          </Space>
        }
      >
        <EChartBox option={chartOption} height={225} isDark={isDark} />
      </Card>

      <Card
        size="small"
        style={{
          height: "calc(100vh - 418px)",
          minHeight: 300,
          display: "flex",
          flexDirection: "column",
        }}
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
            <Text strong>基准时刻：</Text>
            <Select
              style={{ width: 225 }}
              value={baseId ?? undefined}
              onChange={setBaseId}
              options={snapOptions}
            />
            <SwapRightOutlined />
            <Text strong>对比时刻：</Text>
            <Select
              style={{ width: 225 }}
              value={currId ?? undefined}
              onChange={setCurrId}
              options={snapOptions}
            />
          </Space>

          <Space wrap size={8}>
            <Segmented
              value={sectorFilter}
              onChange={(v) => setSectorFilter(String(v))}
              options={[
                { label: "全部", value: "全部" },
                { label: "行业", value: "行业" },
                { label: "概念", value: "概念" },
              ]}
            />
            {!isSameSnap && (
              <Segmented
                value={statusFilter}
                onChange={(v) => setStatusFilter(String(v))}
                options={[
                  { label: "全部状态", value: "全部" },
                  { label: "新晋上榜", value: "新晋上榜" },
                  { label: "持续在榜", value: "持续在榜" },
                  { label: "跌出榜单", value: "跌出榜单" },
                ]}
              />
            )}
            <Input
              allowClear
              prefix={<SearchOutlined />}
              placeholder="搜板块 / 领涨股"
              value={keyword}
              onChange={(e) => setKeyword(e.target.value)}
              style={{ width: 175 }}
            />
          </Space>
        </div>

        {isSameSnap && (
          <Alert
            type="info"
            showIcon
            message="当前仅有一个时刻或选择了同一时刻，下面展示该时刻快照 TopN 板块明细；再拍一次快照即可自动对比两个时刻的涨跌差与新晋异动。"
          />
        )}

        {isSameSnap ? (
          <VirtualTableBox<IntradayBoardSnapRecord>
            rowKey={(r) => `${r.sector_type}-${r.code}`}
            loading={loading}
            columns={singleColumns}
            dataSource={filteredSingleRows}
            minHeight={200}
            size={settings.table_density === "compact" ? "small" : "middle"}
          />
        ) : (
          <VirtualTableBox<SnapshotDiffRow>
            rowKey={(r) => `${r.sector_type}-${r.code}`}
            loading={loading}
            columns={diffColumns}
            dataSource={filteredDiffRows}
            minHeight={200}
            size={settings.table_density === "compact" ? "small" : "middle"}
          />
        )}
      </Card>
    </Space>
  );
};
