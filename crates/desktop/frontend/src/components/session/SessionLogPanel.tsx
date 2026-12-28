import { useEffect, useRef, useState } from 'react';
import { Button, Empty, Table, Tabs, Tag } from 'antd';
import type { TableColumnsType } from 'antd';
import { History, RefreshCw, X } from 'lucide-react';
import { getSessionTurnLog } from '../../api/session';
import type { TurnLogRecord, TurnLogSummary } from '../../types';
import { useStore } from '../../store';
import {
  EntryTimeline,
  formatDuration,
  formatStartedAt,
  getTurnPathLabel,
} from './SessionLogContent';
import { LlmTraceTable } from './LlmTraceTable';

const statusLabels: Record<TurnLogSummary['status'], string> = {
  completed: '完成',
  failed: '失败',
  cancelled: '已取消',
};

export function SessionLogPanel() {
  const open = useStore((state) => state.sessionLogOpen);
  const sessionLogs = useStore((state) => state.sessionLogs);
  const fetchSessionLogs = useStore((state) => state.fetchSessionLogs);
  const closeSessionLog = useStore((state) => state.closeSessionLog);
  const panelWidth = useStore((state) => state.panelWidth);
  const setPanelWidth = useStore((state) => state.setPanelWidth);
  const tracesByTurn = useStore((state) => state.llmTracesByTurn);
  const sessionId = useStore((state) => state.currentSession?.id);
  const [selectedId, setSelectedId] = useState<string>();
  const [turnRecord, setTurnRecord] = useState<TurnLogRecord | null>(null);
  const [recordLoading, setRecordLoading] = useState(false);
  const [tab, setTab] = useState('traces');
  const drag = useRef<{ startX: number; width: number; pointerId: number } | undefined>(undefined);

  useEffect(() => {
    if (selectedId) {
      setRecordLoading(true);
      setTurnRecord(null);
      void getSessionTurnLog(selectedId)
        .then(setTurnRecord)
        .catch((error: unknown) => {
          console.error('Failed to load turn log:', error);
        })
        .finally(() => setRecordLoading(false));
    }
  }, [selectedId]);

  if (!open) return null;

  const columns: TableColumnsType<TurnLogSummary> = [
    {
      title: '时间',
      dataIndex: 'started_at',
      width: 86,
      render: (value: string) => formatStartedAt(value),
    },
    {
      title: '路径',
      dataIndex: 'path',
      width: 88,
      render: (value: TurnLogSummary['path']) => getTurnPathLabel(value),
    },
    {
      title: '状态',
      dataIndex: 'status',
      width: 64,
      render: (value: TurnLogSummary['status']) => (
        <Tag color={value === 'completed' ? 'green' : value === 'failed' ? 'red' : 'orange'}>
          {statusLabels[value]}
        </Tag>
      ),
    },
    {
      title: '耗时',
      dataIndex: 'total_ms',
      width: 64,
      render: (value: number | null) => formatDuration(value),
    },
    { title: '条目', dataIndex: 'entry_count', width: 52 },
    {
      title: 'LLM',
      width: 50,
      render: (_value, turn) => tracesByTurn[turn.turn_id]?.length ?? '—',
    },
    {
      title: '提问',
      dataIndex: 'question',
      ellipsis: true,
      render: (value: string) => <span title={value}>{value}</span>,
    },
  ];

  const chooseTurn = (turnId: string) => {
    setSelectedId(turnId);
    setTab('traces');
  };
  const onDragStart = (event: React.PointerEvent<HTMLDivElement>) => {
    event.preventDefault();
    drag.current = { startX: event.clientX, width: panelWidth, pointerId: event.pointerId };
    document.body.style.userSelect = 'none';
    const move = (pointer: PointerEvent) => {
      if (!drag.current || pointer.pointerId !== drag.current.pointerId) return;
      setPanelWidth(drag.current.width + drag.current.startX - pointer.clientX);
    };
    const end = (pointer: PointerEvent) => {
      if (!drag.current || pointer.pointerId !== drag.current.pointerId) return;
      drag.current = undefined;
      document.body.style.userSelect = '';
      document.removeEventListener('pointermove', move);
      document.removeEventListener('pointerup', end);
      document.removeEventListener('pointercancel', end);
    };
    document.addEventListener('pointermove', move);
    document.addEventListener('pointerup', end);
    document.addEventListener('pointercancel', end);
  };

  return (
    <>
      <div
        className="fixed inset-0 z-40 bg-black/30 lg:hidden"
        onClick={closeSessionLog}
        aria-hidden="true"
      />
      <aside
        className="fixed inset-y-0 right-0 z-50 flex w-[min(90vw,900px)] flex-shrink-0 flex-col border-l border-gray-200 bg-white shadow-xl dark:border-gray-700 dark:bg-gray-900 lg:relative lg:z-auto lg:w-auto lg:shadow-none"
        style={{ width: `min(${panelWidth}px, 90vw)` }}
      >
        <div
          role="separator"
          aria-label="调整会话记录宽度"
          onPointerDown={onDragStart}
          className="absolute inset-y-0 left-0 z-10 w-1 cursor-col-resize hover:bg-purple-400/60"
        />
        <header className="flex flex-shrink-0 items-center justify-between border-b border-gray-100 px-4 py-3 dark:border-gray-700">
          <div className="flex items-center gap-2 text-sm font-medium text-gray-700 dark:text-gray-200">
            <History size={15} className="text-purple-500" />
            会话记录
          </div>
          <div className="flex items-center gap-1">
            <Button
              type="text"
              size="small"
              title="刷新"
              icon={<RefreshCw size={14} />}
              onClick={() => void fetchSessionLogs()}
            />
            <Button
              type="text"
              size="small"
              title="关闭"
              icon={<X size={14} />}
              onClick={closeSessionLog}
            />
          </div>
        </header>
        <div className="min-h-0 flex-1 overflow-y-auto p-3">
          <Table<TurnLogSummary>
            size="small"
            rowKey="turn_id"
            columns={columns}
            dataSource={sessionLogs}
            scroll={{ x: 620 }}
            pagination={{ pageSize: 10, pageSizeOptions: [10, 20, 50], showSizeChanger: true }}
            rowSelection={{
              type: 'radio',
              selectedRowKeys: selectedId ? [selectedId] : [],
              onChange: (keys) => {
                if (typeof keys[0] === 'string') chooseTurn(keys[0]);
              },
            }}
            onRow={(turn) => ({
              onClick: () => chooseTurn(turn.turn_id),
              className: 'cursor-pointer',
            })}
            locale={{
              emptyText: (
                <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="还没有可查看的记录" />
              ),
            }}
          />
          {selectedId ? (
            <section className="mt-3 border-t border-gray-100 pt-2 dark:border-gray-700">
              <Tabs
                activeKey={tab}
                onChange={setTab}
                items={[
                  {
                    key: 'traces',
                    label: 'LLM 调用',
                    children: (
                      <LlmTraceTable
                        key={`${selectedId}-${sessionId ?? ''}`}
                        turnId={selectedId}
                        sessionId={sessionId}
                      />
                    ),
                  },
                  {
                    key: 'timeline',
                    label: '时间线',
                    children: recordLoading ? (
                      <div className="py-6 text-center text-xs text-gray-400">加载中...</div>
                    ) : (
                      <EntryTimeline entries={turnRecord?.entries ?? []} />
                    ),
                  },
                ]}
              />
            </section>
          ) : (
            <div className="py-10 text-center text-xs text-gray-400 dark:text-gray-500">
              选择一个回合查看调用详情
            </div>
          )}
        </div>
      </aside>
    </>
  );
}
