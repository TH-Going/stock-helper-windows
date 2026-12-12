import React, { useCallback, useEffect, useRef } from "react";
import * as echarts from "echarts";
import { Empty } from "antd";

interface EChartBoxProps {
  option: echarts.EChartsOption | null;
  height?: number | string;
  isDark?: boolean;
  emptyText?: string;
  onChartClick?: (params: unknown) => void;
}

export const EChartBox: React.FC<EChartBoxProps> = ({
  option,
  height = 300,
  isDark = false,
  emptyText = "暂无可视化数据",
  onChartClick,
}) => {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const chartRef = useRef<echarts.ECharts | null>(null);
  const clickHandlerRef = useRef(onChartClick);
  clickHandlerRef.current = onChartClick;

  const ensureInstance = useCallback(() => {
    const el = containerRef.current;
    if (!el) return null;
    if (chartRef.current) return chartRef.current;

    const instance = echarts.init(el, isDark ? "dark" : undefined, {
      renderer: "canvas",
    });
    instance.on("click", (params) => {
      clickHandlerRef.current?.(params);
    });
    chartRef.current = instance;
    return instance;
  }, [isDark]);

  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;

    if (chartRef.current) {
      chartRef.current.dispose();
      chartRef.current = null;
    }

    const instance = ensureInstance();
    const ro = new ResizeObserver(() => {
      chartRef.current?.resize();
    });
    ro.observe(el);

    return () => {
      ro.disconnect();
      if (instance && chartRef.current === instance) {
        instance.dispose();
        chartRef.current = null;
      } else {
        instance?.dispose();
      }
    };
  }, [isDark, ensureInstance]);

  useEffect(() => {
    const instance = ensureInstance();
    if (!instance) return;

    if (!option) {
      instance.clear();
      return;
    }

    const mergedOption: echarts.EChartsOption = {
      backgroundColor: "transparent",
      ...option,
    };

    if (option.tooltip && !Array.isArray(option.tooltip)) {
      mergedOption.tooltip = {
        confine: true,
        extraCssText:
          "max-width: 260px; white-space: normal; word-break: break-word; line-height: 1.5;",
        ...option.tooltip,
      };
    }

    instance.setOption(mergedOption, { notMerge: true, lazyUpdate: false });
    const rafId = requestAnimationFrame(() => {
      instance.resize();
    });
    return () => cancelAnimationFrame(rafId);
  }, [option, isDark, ensureInstance]);

  return (
    <div style={{ position: "relative", width: "100%", height }}>
      <div
        ref={containerRef}
        style={{
          width: "100%",
          height: "100%",
          visibility: option ? "visible" : "hidden",
        }}
      />
      {!option && (
        <div
          style={{
            position: "absolute",
            inset: 0,
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
          }}
        >
          <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description={emptyText} />
        </div>
      )}
    </div>
  );
};
