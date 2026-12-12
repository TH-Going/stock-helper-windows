import React, { useEffect, useMemo, useState } from "react";
import { Card, Input, Segmented, Select, Space, Tag, Typography } from "antd";
import { SearchOutlined } from "@ant-design/icons";
import type { ColumnsType } from "antd/es/table";
import { api } from "../api/tauri";
import { VirtualTableBox } from "../components/VirtualTableBox";
import type { AppSettings, LimitPoolRecord } from "../types";
import { fmtAmountYi, fmtNum, fmtPct, getPctColor } from "../utils/format";

const { Text } = Typography;

interface LimitPoolPageProps {
  tradeDate: string | null;
  settings: AppSettings;
  isDark: boolean;
  refreshSignal: number;
}

export const LimitPoolPage: React.FC<LimitPoolPageProps> = ({
  tradeDate,
  settings,
  isDark,
  refreshSignal,
}) => {
  const [poolType, setPoolType] = useState<"ZT" | "DT" | "ZB">("ZT");
  const [rows, setRows] = useState<LimitPoolRecord[]>([]);
  const [loading, setLoading] = useState(false);
  const [industryFilter, setIndustryFilter] = useState<string>("全部");
  const [minBoards, setMinBoards] = useState<number>(0);
  const [keyword, setKeyword] = useState("");

  useEffect(() => {
    if (!tradeDate) {
      setRows([]);
      return;
    }
    let cancelled = false;
    setLoading(true);
    api
      .getLimitPool(tradeDate, poolType)
      .then((res) => {
        if (!cancelled) {
          setRows(res);
          setIndustryFilter("全部");
        }
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [tradeDate, poolType, refreshSignal]);

  const industryOptions = useMemo(() => {
    const counts = new Map<string, number>();
    for (const r of rows) {
      const ind = r.industry || "其他";
      counts.set(ind, (counts.get(ind) ?? 0) + 1);
    }
    const sorted = Array.from(counts.entries()).sort((a, b) => b[1] - a[1]);
    return [
      { label: `全部行业 (${rows.length})`, value: "全部" },
      ...sorted.map(([ind, cnt]) => ({ label: `${ind} (${cnt})`, value: ind })),
    ];
  }, [rows]);

  const filteredRows = useMemo(() => {
    const kw = keyword.trim().toLowerCase();
    return rows.filter((r) => {
      if (industryFilter !== "全部" && (r.industry || "其他") !== industryFilter) {
        return false;
      }
      if (poolType === "ZT" && minBoards > 0 && r.continuous_days < minBoards) {
        return false;
      }
      if (kw) {
        const hit =
          r.name.toLowerCase().includes(kw) ||
          r.code.toLowerCase().includes(kw) ||
          r.industry.toLowerCase().includes(kw);
        if (!hit) return false;
      }
      return true;
    });
  }, [rows, industryFilter, minBoards, keyword, poolType]);

  const columns: ColumnsType<LimitPoolRecord> = useMemo(
    () => [
      {
        title: "代码",
        dataIndex: "code",
        width: 82,
      },
      {
        title: "股票名称",
        dataIndex: "name",
        width: 105,
        render: (v: string) => <strong>{v}</strong>,
      },
      {
        title: "所属行业",
        dataIndex: "industry",
        width: 105,
        render: (v: string) => <Tag>{v || "其他"}</Tag>,
      },
      {
        title: poolType === "DT" ? "连跌天" : "连板数",
        dataIndex: "continuous_days",
        width: 82,
        sorter: (a, b) => a.continuous_days - b.continuous_days,
        render: (v: number) => {
          if (poolType === "ZB") return <Tag color="gold">炸板</Tag>;
          if (poolType === "DT") return <Tag color="green">{v}跌停</Tag>;
          if (v >= 3) return <Tag color="red">{v}连板</Tag>;
          if (v === 2) return <Tag color="orange">2连板</Tag>;
          return <Tag color="blue">首板</Tag>;
        },
      },
      {
        title: "涨跌幅",
        dataIndex: "pct_change",
        width: 88,
        sorter: (a, b) => (a.pct_change ?? -99) - (b.pct_change ?? -99),
        render: (v: number | null) => (
          <strong style={{ color: getPctColor(v, isDark) }}>{fmtPct(v)}</strong>
        ),
      },
      {
        title: "最新价",
        dataIndex: "price",
        width: 78,
        sorter: (a, b) => (a.price ?? 0) - (b.price ?? 0),
        render: (v: number | null) => fmtNum(v),
      },
      {
        title: poolType === "DT" ? "封单额" : "封板资金",
        dataIndex: "seal_amount",
        width: 98,
        sorter: (a, b) => (a.seal_amount ?? 0) - (b.seal_amount ?? 0),
        render: (v: number | null) => fmtAmountYi(v),
      },
      {
        title: "首封时间",
        dataIndex: "first_limit_time",
        width: 90,
        sorter: (a, b) => a.first_limit_time.localeCompare(b.first_limit_time),
        render: (v: string) => v || "-",
      },
      {
        title: "末封时间",
        dataIndex: "last_limit_time",
        width: 90,
        render: (v: string) => v || "-",
      },
      {
        title: poolType === "DT" ? "撬板次数" : "炸板次数",
        dataIndex: "open_times",
        width: 84,
        sorter: (a, b) => a.open_times - b.open_times,
      },
      {
        title: "换手率",
        dataIndex: "turnover_rate",
        width: 82,
        sorter: (a, b) => (a.turnover_rate ?? 0) - (b.turnover_rate ?? 0),
        render: (v: number | null) => (v !== null ? `${fmtNum(v)}%` : "-"),
      },
      {
        title: "成交额",
        dataIndex: "turnover_amount",
        width: 95,
        sorter: (a, b) => (a.turnover_amount ?? 0) - (b.turnover_amount ?? 0),
        render: (v: number | null) => fmtAmountYi(v),
      },
      {
        title: "流通市值",
        dataIndex: "market_cap",
        width: 98,
        sorter: (a, b) => (a.market_cap ?? 0) - (b.market_cap ?? 0),
        render: (v: number | null) => fmtAmountYi(v),
      },
      {
        title: "涨停统计",
        dataIndex: "zttj",
        width: 96,
        render: (v: string) => v || "-",
      },
    ],
    [poolType, isDark]
  );

  return (
    <Card
      size="small"
      style={{ height: "calc(100vh - 104px)", display: "flex", flexDirection: "column" }}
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
            value={poolType}
            onChange={(v) => setPoolType(v as "ZT" | "DT" | "ZB")}
            options={[
              { label: "涨停池", value: "ZT" },
              { label: "炸板池", value: "ZB" },
              { label: "跌停池", value: "DT" },
            ]}
          />
          <Select
            showSearch
            value={industryFilter}
            onChange={setIndustryFilter}
            options={industryOptions}
            style={{ width: 175 }}
          />
          {poolType === "ZT" && (
            <Segmented
              value={minBoards}
              onChange={(v) => setMinBoards(Number(v))}
              options={[
                { label: "全部连板", value: 0 },
                { label: "2板+", value: 2 },
                { label: "3板+", value: 3 },
              ]}
            />
          )}
        </Space>

        <Space wrap size={10}>
          <Input
            allowClear
            prefix={<SearchOutlined />}
            placeholder="搜代码 / 名称 / 行业"
            value={keyword}
            onChange={(e) => setKeyword(e.target.value)}
            style={{ width: 200 }}
          />
          <Text type="secondary" style={{ fontSize: 12 }}>
            共 {filteredRows.length} 只个股
          </Text>
        </Space>
      </div>

      <VirtualTableBox<LimitPoolRecord>
        rowKey={(r) => `${r.pool_type}-${r.code}`}
        loading={loading}
        columns={columns}
        dataSource={filteredRows}
        size={settings.table_density === "compact" ? "small" : "middle"}
      />
    </Card>
  );
};
