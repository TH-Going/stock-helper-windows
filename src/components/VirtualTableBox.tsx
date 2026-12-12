import { useEffect, useMemo, useRef, useState } from "react";
import { Table } from "antd";
import type { TableProps } from "antd";

interface VirtualTableBoxProps<T extends object> extends Omit<TableProps<T>, "scroll" | "pagination"> {
  minHeight?: number;
  offsetBottom?: number;
}

export function VirtualTableBox<T extends object>({
  columns,
  dataSource,
  minHeight = 360,
  size = "small",
  ...rest
}: VirtualTableBoxProps<T>) {
  const wrapperRef = useRef<HTMLDivElement | null>(null);
  const [bodyHeight, setBodyHeight] = useState<number>(minHeight);

  useEffect(() => {
    const el = wrapperRef.current;
    if (!el) return;

    const updateHeight = () => {
      const rect = el.getBoundingClientRect();
      const headerHeight = size === "small" ? 40 : 48;
      const next = Math.max(minHeight, Math.floor(rect.height - headerHeight - 4));
      setBodyHeight((prev) => (Math.abs(prev - next) >= 4 ? next : prev));
    };

    updateHeight();
    const ro = new ResizeObserver(updateHeight);
    ro.observe(el);
    return () => ro.disconnect();
  }, [minHeight, size]);

  const totalWidth = useMemo(() => {
    if (!columns) return 1000;
    return columns.reduce((acc, col) => {
      const w = typeof col.width === "number" ? col.width : 120;
      return acc + w;
    }, 0);
  }, [columns]);

  return (
    <div ref={wrapperRef} style={{ flex: 1, minHeight, height: "100%", overflow: "hidden" }}>
      <Table<T>
        {...rest}
        columns={columns}
        dataSource={dataSource}
        size={size}
        virtual
        pagination={false}
        scroll={{ x: totalWidth, y: bodyHeight }}
      />
    </div>
  );
}
