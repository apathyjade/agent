import { useEffect, useState } from 'react';
import { Button, Empty, Table, Tag } from 'antd';
import type { ColumnsType } from 'antd/es/table';
import { Loader2 } from 'lucide-react';
import { useStore } from '../../store';
import { subscribeShellProcessChanged } from '../../store/shellProcessSlice';
import type { ShellProcessInfo, ShellProcessStatus } from '../../api/shellProcess';

const STATUS_CONFIG: Record<
  ShellProcessStatus['state'],
  { label: string; color: string }
> = {
  running: { label: '运行中', color: 'green' },
  exited: { label: '已退出', color: 'default' },
  killed: { label: '已结束', color: 'default' },
  failed: { label: '失败', color: 'red' },
};

function renderStatus(status: ShellProcessStatus) {
  const cfg = STATUS_CONFIG[status.state] ?? STATUS_CONFIG.exited;
  const suffix =
    status.state === 'exited' && status.value !== undefined ? ` (${status.value})` : '';
  return (
    <Tag color={cfg.color}>
      {cfg.label}
      {suffix}
    </Tag>
  );
}

function formatStartedAt(ms: number): string {
  if (!ms) return '-';
  return new Date(ms).toLocaleString('zh-CN');
}

/** 后台进程面板：列出后台 shell 进程并支持手动结束。 */
export function ShellProcessPanel() {
  const { processes, loading, loadProcesses, killProcess } = useStore();
  const [pendingId, setPendingId] = useState<string | null>(null);

  useEffect(() => {
    void loadProcesses();
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void subscribeShellProcessChanged(() => {
      void loadProcesses();
    })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch((err) => {
        console.error('subscribe shell_process_changed failed:', err);
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [loadProcesses]);

  const handleKill = async (id: string) => {
    setPendingId(id);
    try {
      await killProcess(id);
    } finally {
      setPendingId(null);
    }
  };

  const columns: ColumnsType<ShellProcessInfo> = [
    {
      title: '命令',
      dataIndex: 'command',
      key: 'command',
      ellipsis: true,
    },
    {
      title: 'PID',
      dataIndex: 'pid',
      key: 'pid',
      width: 90,
      render: (pid: number | null) => (
        <span className="font-mono text-xs">{pid ?? '-'}</span>
      ),
    },
    {
      title: '状态',
      dataIndex: 'status',
      key: 'status',
      width: 110,
      render: (status: ShellProcessStatus) => renderStatus(status),
    },
    {
      title: '启动时间',
      dataIndex: 'started_at_ms',
      key: 'started_at_ms',
      width: 180,
      render: (ms: number) => formatStartedAt(ms),
    },
    {
      title: '会话',
      dataIndex: 'session_id',
      key: 'session_id',
      width: 140,
      ellipsis: true,
      render: (sessionId: string | null) =>
        sessionId ?? <span className="text-gray-400">-</span>,
    },
    {
      title: '操作',
      key: 'actions',
      width: 90,
      render: (_, row) => (
        <Button
          danger
          size="small"
          disabled={row.status.state !== 'running' || pendingId === row.id}
          onClick={() => void handleKill(row.id)}
        >
          结束
        </Button>
      ),
    },
  ];

  if (loading && processes.length === 0) {
    return (
      <div className="flex items-center gap-2 p-4 text-sm text-gray-400">
        <Loader2 size={16} className="animate-spin" />
        加载中...
      </div>
    );
  }

  if (processes.length === 0) {
    return <Empty description="当前没有后台进程" />;
  }

  return (
    <Table
      rowKey="id"
      columns={columns}
      dataSource={processes}
      loading={loading}
      pagination={false}
      size="small"
    />
  );
}
