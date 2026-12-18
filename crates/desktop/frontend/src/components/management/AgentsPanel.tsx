import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Bot, Loader2, Plus } from 'lucide-react';
import { Button, Popconfirm, message, Table, Tag } from 'antd';
import type { ColumnsType } from 'antd/es/table';
import { ManagerPageLayout } from '../common/ManagerPageLayout';
import { AgentEditDrawer } from './AgentEditDrawer';
import { deleteAgent, getAgent, listAgents } from '../../api/agents';
import type { AgentDetail, AgentSummary } from '../../types';

const MODE_LABELS: Record<string, string> = {
  primary: '主代理',
  subagent: '子代理',
  all: '两者皆可',
};

const SOURCE_LABELS: Record<string, string> = {
  builtin: '内置',
  global: '全局',
  project: '项目',
};

/** Agent 定义列表：来源、模式与可用状态，支持新建、编辑与删除。 */
export function AgentsPanel() {
  const [agents, setAgents] = useState<AgentSummary[]>([]);
  const [loading, setLoading] = useState(true);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [drawerMode, setDrawerMode] = useState<'create' | 'edit'>('create');
  const [drawerDetail, setDrawerDetail] = useState<AgentDetail | null>(null);
  const [detailLoading, setDetailLoading] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const rows = await listAgents();
      setAgents(rows);
    } catch (error: unknown) {
      const text = error instanceof Error ? error.message : String(error);
      message.error(`读取 agent 列表失败：${text}`);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const openCreate = () => {
    setDrawerDetail(null);
    setDrawerMode('create');
    setDrawerOpen(true);
  };

  const detailRequest = useRef(0);

  const openEdit = useCallback(async (id: string) => {
    const requestId = ++detailRequest.current;
    setDetailLoading(true);
    try {
      const detail = await getAgent(id);
      if (requestId !== detailRequest.current) return;
      setDrawerDetail(detail);
      setDrawerMode('edit');
      setDrawerOpen(true);
    } catch (error: unknown) {
      if (requestId !== detailRequest.current) return;
      const text = error instanceof Error ? error.message : String(error);
      message.error(`读取 agent 详情失败：${text}`);
    } finally {
      if (requestId === detailRequest.current) setDetailLoading(false);
    }
  }, []);

  const handleDelete = async (row: AgentSummary) => {
    try {
      await deleteAgent(row.source as 'global' | 'project', row.id);
      message.success('已删除');
      await load();
    } catch (error: unknown) {
      const text = error instanceof Error ? error.message : String(error);
      message.error(`删除 agent 失败：${text}`);
    }
  };

  const subagents = useMemo(
    () => agents.filter((agent) => agent.mode !== 'primary' && !agent.hidden && !agent.disabled).length,
    [agents],
  );

  const columns: ColumnsType<AgentSummary> = [
    {
      title: 'ID',
      dataIndex: 'id',
      key: 'id',
      width: 220,
      render: (id: string) => <span className="font-mono text-xs">{id}</span>,
    },
    {
      title: '说明',
      dataIndex: 'description',
      key: 'description',
      ellipsis: true,
    },
    {
      title: '模式',
      dataIndex: 'mode',
      key: 'mode',
      width: 110,
      render: (mode: string) => MODE_LABELS[mode] ?? mode,
    },
    {
      title: '来源',
      dataIndex: 'source',
      key: 'source',
      width: 90,
      render: (source: string, row) => (
        <Tag color={source === 'project' ? 'blue' : source === 'global' ? 'purple' : 'default'}>
          {SOURCE_LABELS[source] ?? source}
          {row.path ? ` · ${row.path}` : ''}
        </Tag>
      ),
    },
    {
      title: '模型',
      dataIndex: 'model',
      key: 'model',
      width: 200,
      render: (model?: string) => model ?? <span className="text-gray-400">继承会话</span>,
    },
    {
      title: '技能',
      dataIndex: 'skills',
      key: 'skills',
      width: 180,
      render: (skills: string[]) =>
        skills.length > 0 ? (
          <div className="flex flex-wrap gap-1">
            {skills.map((skill) => (
              <Tag key={skill}>{skill}</Tag>
            ))}
          </div>
        ) : null,
    },
    {
      title: 'MCP',
      dataIndex: 'mcp_servers',
      key: 'mcp_servers',
      width: 180,
      render: (servers: string[]) =>
        servers.length > 0 ? (
          <div className="flex flex-wrap gap-1">
            {servers.map((server) => (
              <Tag key={server}>{server}</Tag>
            ))}
          </div>
        ) : null,
    },
    {
      title: '状态',
      key: 'status',
      width: 100,
      render: (_, row) => {
        if (row.disabled) return <Tag color="red">已禁用</Tag>;
        if (row.hidden) return <Tag color="orange">隐藏</Tag>;
        return <Tag color="green">可用</Tag>;
      },
    },
    {
      title: '操作',
      key: 'actions',
      width: 140,
      fixed: 'right',
      render: (_, row) => (
        <div className="flex items-center gap-1" onClick={(event) => event.stopPropagation()}>
          <Button
            type="link"
            size="small"
            loading={detailLoading}
            onClick={() => void openEdit(row.id)}
          >
            编辑
          </Button>
          {row.source !== 'builtin' && (
            <Popconfirm
              title="确认删除该 agent 定义？"
              onConfirm={() => handleDelete(row)}
            >
              <Button type="link" size="small" danger>
                删除
              </Button>
            </Popconfirm>
          )}
        </div>
      ),
    },
  ];

  return (
    <ManagerPageLayout
      icon={<Bot size={20} />}
      title="Agent 管理"
      subtitle={`共 ${agents.length} 个定义，其中 ${subagents} 个可被模型启动为子代理`}
      headerActions={
        <Button type="primary" icon={<Plus size={14} />} onClick={openCreate}>
          新建 Agent
        </Button>
      }
    >
      {loading ? (
        <div className="flex items-center gap-2 text-sm text-gray-500">
          <Loader2 size={16} className="animate-spin" /> 加载中…
        </div>
      ) : (
        <Table
          rowKey="id"
          columns={columns}
          dataSource={agents}
          pagination={false}
          size="small"
          onRow={(row) => ({
            onClick: () => void openEdit(row.id),
            style: { cursor: 'pointer' },
          })}
        />
      )}
      <AgentEditDrawer
        open={drawerOpen}
        mode={drawerMode}
        detail={drawerDetail}
        onClose={() => setDrawerOpen(false)}
        onSaved={() => void load()}
      />
    </ManagerPageLayout>
  );
}
