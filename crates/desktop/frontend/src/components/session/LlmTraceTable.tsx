import { useEffect, useMemo, useRef, useState } from 'react';
import { Button, Input, Select, Spin, Switch, Table, Tabs, Tag, Tooltip } from 'antd';
import type { TableColumnsType } from 'antd';
import { RefreshCw } from 'lucide-react';
import { getSessionLlmTrace } from '../../api/session';
import type { LlmTraceRecord, LlmTraceSummary } from '../../types';
import { useStore } from '../../store';
import { formatDuration, formatTime } from './SessionLogContent';
import { RawPayloadViewer } from './RawPayloadViewer';

const stageLabels: Record<string, string> = {
  route: '路由',
  plan: '计划',
  execute: '执行',
  review: '评审',
  tool_round: '工具轮次',
};

function labelStage(stage: string): string {
  if (stage.startsWith('worker:')) return `工作者：${stage.slice(7)}`;
  return stageLabels[stage] ?? stage;
}

export function LlmTraceTable({ turnId, sessionId }: { turnId: string; sessionId?: string }) {
  const traces = useStore((state) => state.llmTracesByTurn[turnId] ?? []);
  const fetchLlmTraces = useStore((state) => state.fetchLlmTraces);
  const [stage, setStage] = useState<string>();
  const [errorsOnly, setErrorsOnly] = useState(false);
  const [keyword, setKeyword] = useState('');
  const [pageSize, setPageSize] = useState(10);
  const [refreshKey, setRefreshKey] = useState(0);
  const [records, setRecords] = useState<Record<string, LlmTraceRecord>>({});
  const [loadingIds, setLoadingIds] = useState<string[]>([]);
  const requested = useRef(new Set<string>());
  const [expandedId, setExpandedId] = useState<string>();

  useEffect(() => {
    if (traces.length === 0 || refreshKey > 0) void fetchLlmTraces(turnId);
  }, [fetchLlmTraces, refreshKey, traces.length, turnId]);

  const loadRecord = (id: string) => {
    if (records[id] || requested.current.has(id)) return;
    requested.current.add(id);
    setLoadingIds((current) => [...current, id]);
    void getSessionLlmTrace(id)
      .then((record) => {
        if (record) setRecords((current) => ({ ...current, [id]: record }));
      })
      .catch((error: unknown) => {
        console.error('Failed to load LLM trace:', error);
        requested.current.delete(id);
      })
      .finally(() => {
        setLoadingIds((current) => current.filter((value) => value !== id));
      });
  };

  const filtered = useMemo(() => {
    const query = keyword.trim().toLocaleLowerCase();
    return traces.filter((trace) => {
      if (stage && trace.stage !== stage) return false;
      if (errorsOnly && !trace.is_error) return false;
      if (!query) return true;
      return [trace.stage, trace.model_id ?? '', trace.error ?? ''].some((value) =>
        value.toLocaleLowerCase().includes(query),
      );
    });
  }, [errorsOnly, keyword, stage, traces]);

  const columns: TableColumnsType<LlmTraceSummary> = [
    { title: '序号', dataIndex: 'seq', width: 58 },
    { title: '阶段', dataIndex: 'stage', width: 105, render: (value: string) => labelStage(value) },
    {
      title: '轮次',
      dataIndex: 'round',
      width: 55,
      render: (value: number | null) => value ?? '—',
    },
    {
      title: '模型',
      dataIndex: 'model_id',
      ellipsis: true,
      render: (value: string | null) => value ?? '—',
    },
    {
      title: '耗时',
      dataIndex: 'elapsed_ms',
      width: 68,
      render: (value: number | null) => formatDuration(value),
    },
    {
      title: 'Token',
      width: 88,
      render: (_value, trace) => `${trace.request_tokens ?? '—'} / ${trace.response_tokens ?? '—'}`,
    },
    {
      title: '状态',
      dataIndex: 'is_error',
      width: 72,
      render: (_value: boolean, trace) =>
        trace.is_error ? (
          <Tooltip title={trace.error ?? '调用失败'}>
            <Tag color="red">错误</Tag>
          </Tooltip>
        ) : (
          <Tag color="green">成功</Tag>
        ),
    },
    {
      title: '截断',
      dataIndex: 'is_truncated',
      width: 52,
      render: (value: boolean) => (value ? '是' : '—'),
    },
    {
      title: '时间',
      dataIndex: 'started_at',
      width: 82,
      render: (value: string) => formatTime(value),
    },
  ];

  const expand = (record: LlmTraceSummary, open: boolean) => {
    setExpandedId(open ? record.id : undefined);
    if (open) loadRecord(record.id);
  };

  return (
    <div className="min-w-0">
      <div className="mb-2 flex flex-wrap items-center gap-2">
        <Select
          allowClear
          size="small"
          placeholder="全部阶段"
          value={stage}
          onChange={setStage}
          className="w-32"
          options={[...new Set(traces.map((item) => item.stage))].map((value) => ({
            value,
            label: labelStage(value),
          }))}
        />
        <label className="flex items-center gap-1.5 text-xs text-gray-600 dark:text-gray-300">
          <Switch size="small" checked={errorsOnly} onChange={setErrorsOnly} />
          仅看错误
        </label>
        <Input
          size="small"
          allowClear
          value={keyword}
          onChange={(event) => setKeyword(event.target.value)}
          placeholder="搜索阶段、模型或错误"
          className="max-w-52"
        />
        <Button
          size="small"
          icon={<RefreshCw size={12} />}
          onClick={() => setRefreshKey((value) => value + 1)}
        >
          刷新
        </Button>
      </div>
      <Table<LlmTraceSummary>
        size="small"
        rowKey="id"
        columns={columns}
        dataSource={filtered}
        pagination={{
          pageSize,
          showSizeChanger: true,
          pageSizeOptions: [10, 20, 50],
          onShowSizeChange: (_page, size) => setPageSize(size),
        }}
        expandable={{
          expandedRowKeys: expandedId ? [expandedId] : [],
          onExpand: (open, record) => expand(record, open),
          expandedRowRender: (record) => {
            const detail = records[record.id];
            if (loadingIds.includes(record.id))
              return (
                <div className="py-4 text-center">
                  <Spin size="small" />
                </div>
              );
            if (!detail) return <div className="py-2 text-xs text-gray-400">暂无原文内容</div>;
            return (
              <Tabs
                size="small"
                items={[
                  {
                    key: 'request',
                    label: '请求原文',
                    children: (
                      <RawPayloadViewer
                        payload={detail.request_json}
                        truncated={detail.is_truncated}
                      />
                    ),
                  },
                  {
                    key: 'response',
                    label: '响应原文',
                    children: (
                      <RawPayloadViewer
                        payload={detail.response_json}
                        truncated={detail.is_truncated}
                      />
                    ),
                  },
                ]}
              />
            );
          },
        }}
        onRow={(record) => ({
          onClick: () => expand(record, expandedId !== record.id),
          className: 'cursor-pointer',
        })}
        locale={{ emptyText: sessionId ? '当前回合没有 LLM 调用记录' : '没有 LLM 调用记录' }}
      />
    </div>
  );
}
