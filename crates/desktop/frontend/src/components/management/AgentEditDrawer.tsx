import { useEffect, useState } from 'react';
import {
  Button,
  Drawer,
  Input,
  InputNumber,
  Segmented,
  Select,
  Switch,
  message,
} from 'antd';
import { parseAgent, renderAgent, saveAgent } from '../../api/agents';
import type {
  AgentDetail,
  AgentFields,
  AgentPermissionRule,
  AgentSaveInput,
  AgentModelSpec,
} from '../../types';

export interface AgentEditDrawerProps {
  open: boolean;
  mode: 'create' | 'edit';
  detail: AgentDetail | null;
  onClose: () => void;
  onSaved: (detail: AgentDetail) => void;
}

type Source = 'global' | 'project';
type View = 'form' | 'source';

const EMPTY_FIELDS: AgentFields = {
  description: '',
  mode: 'subagent',
  model: null,
  tools: [],
  skills: [],
  mcp_servers: [],
  permissions: [],
  steps: null,
  hidden: false,
  color: null,
  disabled: false,
  system: '',
};

const MODE_OPTIONS = [
  { label: '主代理（primary）', value: 'primary' },
  { label: '子代理（subagent）', value: 'subagent' },
  { label: '两者皆可（all）', value: 'all' },
];

const SOURCE_OPTIONS = [
  { label: '全局（global）', value: 'global' },
  { label: '项目（project）', value: 'project' },
];

const EFFECT_OPTIONS = [
  { label: '允许', value: 'allow' },
  { label: '询问', value: 'ask' },
  { label: '拒绝', value: 'deny' },
];

function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function fieldsFromDetail(detail: AgentDetail): AgentFields {
  return {
    description: detail.description,
    mode: detail.mode,
    model: detail.model ? { ...detail.model } : null,
    tools: [...detail.tools],
    skills: [...detail.skills],
    mcp_servers: [...detail.mcp_servers],
    permissions: detail.permissions.map((rule) => ({ ...rule })),
    steps: detail.steps,
    hidden: detail.hidden,
    color: detail.color,
    disabled: detail.disabled,
    system: detail.system,
  };
}

function normalizeFields(fields: AgentFields): AgentFields {
  const provider = fields.model?.provider.trim() ?? '';
  const modelName = fields.model?.model.trim() ?? '';
  const variant = fields.model?.variant?.trim() ?? '';
  const model: AgentModelSpec | null =
    provider !== '' || modelName !== ''
      ? { provider, model: modelName, variant: variant === '' ? null : variant }
      : null;
  const trimmedList = (items: string[]) =>
    items.map((item) => item.trim()).filter((item) => item !== '');
  return {
    ...fields,
    description: fields.description.trim(),
    model,
    tools: trimmedList(fields.tools),
    skills: trimmedList(fields.skills),
    mcp_servers: trimmedList(fields.mcp_servers),
    permissions: fields.permissions.map((rule) => ({
      action: rule.action.trim(),
      resource: rule.resource.trim(),
      effect: rule.effect,
    })),
    color: fields.color?.trim() ? fields.color.trim() : null,
  };
}

/** 校验表单；返回错误文案，通过时返回 null。 */
function validateForm(id: string, fields: AgentFields): string | null {
  const trimmedId = id.trim();
  if (trimmedId === '') return 'ID 不能为空';
  if (
    trimmedId.includes('\\') ||
    trimmedId.includes('..') ||
    trimmedId.startsWith('/') ||
    trimmedId.endsWith('/')
  ) {
    return 'ID 不能包含反斜杠、“..” 或以 “/” 开头/结尾';
  }
  if (fields.description.trim() === '') return '说明不能为空';
  const provider = fields.model?.provider.trim() ?? '';
  const modelName = fields.model?.model.trim() ?? '';
  if ((provider !== '') !== (modelName !== '')) {
    return '模型 provider 与 model 必须同时填写';
  }
  return null;
}

/** Agent 编辑抽屉：表单与 Markdown 源码双模式，支持内置定义复制覆盖。 */
export function AgentEditDrawer({ open, mode, detail, onClose, onSaved }: AgentEditDrawerProps) {
  const [view, setView] = useState<View>('form');
  const [source, setSource] = useState<Source>('project');
  const [id, setId] = useState('');
  const [fields, setFields] = useState<AgentFields>(EMPTY_FIELDS);
  const [raw, setRaw] = useState('');
  const [plainDetail, setPlainDetail] = useState<AgentDetail | null>(null);
  const [editable, setEditable] = useState(true);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!open) return;
    if (mode === 'edit' && detail) {
      setSource(detail.source === 'global' ? 'global' : 'project');
      setId(detail.id);
      setFields(fieldsFromDetail(detail));
      setRaw(detail.raw);
      setPlainDetail(detail);
      setEditable(detail.editable);
    } else {
      setSource('project');
      setId('');
      setFields({
        ...EMPTY_FIELDS,
        tools: [],
        skills: [],
        mcp_servers: [],
        permissions: [],
      });
      setRaw('');
      setPlainDetail(null);
      setEditable(true);
    }
    setView('form');
    setBusy(false);
  }, [open, mode, detail]);

  const patchFields = (patch: Partial<AgentFields>) => {
    setFields((prev) => ({ ...prev, ...patch }));
  };

  const handleModelChange = (key: keyof AgentModelSpec, value: string) => {
    setFields((prev) => {
      const next: AgentModelSpec = {
        provider: prev.model?.provider ?? '',
        model: prev.model?.model ?? '',
        variant: prev.model?.variant ?? null,
      };
      if (key === 'variant') {
        next.variant = value === '' ? null : value;
      } else {
        next[key] = value;
      }
      const empty =
        next.provider === '' &&
        next.model === '' &&
        (next.variant === null || next.variant === '');
      return { ...prev, model: empty ? null : next };
    });
  };

  const updatePermission = (index: number, patch: Partial<AgentPermissionRule>) => {
    setFields((prev) => ({
      ...prev,
      permissions: prev.permissions.map((rule, i) =>
        i === index ? { ...rule, ...patch } : rule,
      ),
    }));
  };

  const addPermission = () => {
    setFields((prev) => ({
      ...prev,
      permissions: [...prev.permissions, { action: '', resource: '', effect: 'ask' }],
    }));
  };

  const removePermission = (index: number) => {
    setFields((prev) => ({
      ...prev,
      permissions: prev.permissions.filter((_, i) => i !== index),
    }));
  };

  const handleViewChange = async (next: View) => {
    if (next === view) return;
    if (next === 'source') {
      try {
        const result = await renderAgent(normalizeFields(fields));
        setRaw(result.raw);
        setView('source');
      } catch (error) {
        message.error(`切换到源码模式失败：${errorText(error)}`);
      }
      return;
    }
    try {
      const result = await parseAgent(raw);
      setFields(result.fields);
      setView('form');
    } catch (error) {
      message.error(`解析源码失败：${errorText(error)}`);
    }
  };

  const handleSave = async () => {
    const trimmedId = id.trim();
    if (validateForm(id, fields) !== null) {
      // 源码模式下说明与模型以原文为准，只校验 ID。
      if (view === 'form') {
        message.error(validateForm(id, fields) ?? '');
        return;
      }
      if (trimmedId === '') {
        message.error('ID 不能为空');
        return;
      }
      if (
        trimmedId.includes('\\') ||
        trimmedId.includes('..') ||
        trimmedId.startsWith('/') ||
        trimmedId.endsWith('/')
      ) {
        message.error('ID 不能包含反斜杠、“..” 或以 “/” 开头/结尾');
        return;
      }
    }
    const input: AgentSaveInput =
      view === 'form'
        ? {
            source,
            id: trimmedId,
            mode: 'fields',
            fields: normalizeFields(fields),
          }
        : {
            source,
            id: trimmedId,
            mode: 'raw',
            raw,
          };
    if (plainDetail) {
      input.original_id = plainDetail.id;
    }
    setBusy(true);
    try {
      const saved = await saveAgent(input);
      message.success('已保存');
      onSaved(saved);
      onClose();
    } catch (error) {
      message.error(`保存失败：${errorText(error)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleCopyBuiltin = async (target: Source) => {
    setBusy(true);
    try {
      const saved = await saveAgent({
        source: target,
        id: id.trim(),
        mode: 'fields',
        fields: normalizeFields(fields),
      });
      message.success('已复制为可编辑定义');
      setPlainDetail(saved);
      setEditable(true);
      setSource(saved.source === 'global' ? 'global' : 'project');
      setId(saved.id);
      setFields(fieldsFromDetail(saved));
      setRaw(saved.raw);
      setView('form');
      onSaved(saved);
    } catch (error) {
      message.error(`复制失败：${errorText(error)}`);
    } finally {
      setBusy(false);
    }
  };

  const readOnly = !editable;
  const sourceLocked = readOnly || mode === 'edit';
  const title =
    mode === 'create'
      ? '新建 Agent'
      : readOnly
        ? `查看内置 Agent：${plainDetail?.id ?? id}`
        : `编辑 Agent：${plainDetail?.id ?? id}`;

  const footer = readOnly ? (
    <div className="flex justify-end gap-2">
      <Button onClick={() => void handleCopyBuiltin('global')} loading={busy}>
        复制为全局
      </Button>
      <Button type="primary" onClick={() => void handleCopyBuiltin('project')} loading={busy}>
        复制为项目
      </Button>
    </div>
  ) : (
    <div className="flex justify-end gap-2">
      <Button onClick={onClose} disabled={busy}>
        取消
      </Button>
      <Button type="primary" onClick={() => void handleSave()} loading={busy}>
        保存
      </Button>
    </div>
  );

  return (
    <Drawer
      open={open}
      onClose={onClose}
      size={720}
      destroyOnHidden
      title={title}
      footer={footer}
    >
      <div className="flex flex-col gap-4">
        <div className="flex items-center justify-between">
          <Segmented
            options={[
              { label: '表单', value: 'form' },
              { label: '源码', value: 'source' },
            ]}
            value={view}
            onChange={(value) => void handleViewChange(value as View)}
          />
          <span className="text-xs text-gray-500">
            {view === 'form' ? '结构化表单编辑' : 'Markdown 源码编辑'}
          </span>
        </div>

        {view === 'form' && (
          <div className="grid grid-cols-2 gap-3">
            <div className="flex flex-col gap-1">
              <label className="text-xs text-gray-500" htmlFor="agent-source">
                来源
              </label>
              <Select
                id="agent-source"
                aria-label="agent-source"
                value={source}
                options={SOURCE_OPTIONS}
                disabled={sourceLocked}
                onChange={(value) => setSource(value as Source)}
              />
            </div>
            <div className="flex flex-col gap-1">
              <label className="text-xs text-gray-500" htmlFor="agent-id">
                ID
              </label>
              <Input
                id="agent-id"
                aria-label="agent-id"
                className="font-mono"
                value={id}
                disabled={readOnly}
                placeholder="如 team/reviewer"
                onChange={(event) => setId(event.target.value)}
              />
            </div>
            <div className="col-span-2 flex flex-col gap-1">
              <label className="text-xs text-gray-500" htmlFor="agent-description">
                说明
              </label>
              <Input
                id="agent-description"
                aria-label="agent-description"
                value={fields.description}
                disabled={readOnly}
                onChange={(event) => patchFields({ description: event.target.value })}
              />
            </div>
            <div className="flex flex-col gap-1">
              <label className="text-xs text-gray-500" htmlFor="agent-mode">
                模式
              </label>
              <Select
                id="agent-mode"
                aria-label="agent-mode"
                value={fields.mode}
                options={MODE_OPTIONS}
                disabled={readOnly}
                onChange={(value) => patchFields({ mode: value })}
              />
            </div>
            <div className="flex flex-col gap-1">
              <label className="text-xs text-gray-500" htmlFor="agent-steps">
                最大步数
              </label>
              <InputNumber
                id="agent-steps"
                aria-label="agent-steps"
                className="w-full"
                min={1}
                value={fields.steps}
                disabled={readOnly}
                placeholder="继承默认"
                onChange={(value) =>
                  patchFields({ steps: typeof value === 'number' ? value : null })
                }
              />
            </div>
            <div className="flex flex-col gap-1">
              <label className="text-xs text-gray-500" htmlFor="agent-model-provider">
                模型 provider
              </label>
              <Input
                id="agent-model-provider"
                aria-label="agent-model-provider"
                value={fields.model?.provider ?? ''}
                disabled={readOnly}
                placeholder="继承会话"
                onChange={(event) => handleModelChange('provider', event.target.value)}
              />
            </div>
            <div className="flex flex-col gap-1">
              <label className="text-xs text-gray-500" htmlFor="agent-model-model">
                模型 model
              </label>
              <Input
                id="agent-model-model"
                aria-label="agent-model-model"
                value={fields.model?.model ?? ''}
                disabled={readOnly}
                onChange={(event) => handleModelChange('model', event.target.value)}
              />
            </div>
            <div className="flex flex-col gap-1">
              <label className="text-xs text-gray-500" htmlFor="agent-model-variant">
                模型 variant
              </label>
              <Input
                id="agent-model-variant"
                aria-label="agent-model-variant"
                value={fields.model?.variant ?? ''}
                disabled={readOnly}
                onChange={(event) => handleModelChange('variant', event.target.value)}
              />
            </div>
            <div className="flex flex-col gap-1">
              <label className="text-xs text-gray-500" htmlFor="agent-color">
                颜色
              </label>
              <Input
                id="agent-color"
                aria-label="agent-color"
                value={fields.color ?? ''}
                disabled={readOnly}
                onChange={(event) =>
                  patchFields({ color: event.target.value === '' ? null : event.target.value })
                }
              />
            </div>
            <div className="flex flex-col gap-1">
              <label className="text-xs text-gray-500" htmlFor="agent-skills">
                技能（回车添加）
              </label>
              <Select
                id="agent-skills"
                aria-label="agent-skills"
                mode="tags"
                value={fields.skills}
                disabled={readOnly}
                tokenSeparators={[',']}
                onChange={(values: string[]) => patchFields({ skills: values })}
              />
            </div>
            <div className="flex flex-col gap-1">
              <label className="text-xs text-gray-500" htmlFor="agent-mcp-servers">
                MCP Server（回车添加）
              </label>
              <Select
                id="agent-mcp-servers"
                aria-label="agent-mcp-servers"
                mode="tags"
                value={fields.mcp_servers}
                disabled={readOnly}
                tokenSeparators={[',']}
                onChange={(values: string[]) => patchFields({ mcp_servers: values })}
              />
            </div>
            <div className="col-span-2 flex flex-col gap-1">
              <label className="text-xs text-gray-500" htmlFor="agent-tools">
                工具（回车添加）
              </label>
              <Select
                id="agent-tools"
                aria-label="agent-tools"
                mode="tags"
                value={fields.tools}
                disabled={readOnly}
                tokenSeparators={[',']}
                onChange={(values: string[]) => patchFields({ tools: values })}
              />
            </div>
            <div className="col-span-2 flex items-center gap-6">
              <div className="flex items-center gap-2">
                <Switch
                  aria-label="agent-hidden"
                  checked={fields.hidden}
                  disabled={readOnly}
                  onChange={(checked) => patchFields({ hidden: checked })}
                />
                <span className="text-sm">隐藏（不进入子代理可见列表）</span>
              </div>
              <div className="flex items-center gap-2">
                <Switch
                  aria-label="agent-disabled"
                  checked={fields.disabled}
                  disabled={readOnly}
                  onChange={(checked) => patchFields({ disabled: checked })}
                />
                <span className="text-sm">禁用</span>
              </div>
            </div>

            <div className="col-span-2 flex flex-col gap-2">
              <div className="flex items-center justify-between">
                <span className="text-xs text-gray-500">权限规则</span>
                <Button size="small" disabled={readOnly} onClick={addPermission}>
                  添加规则
                </Button>
              </div>
              {fields.permissions.map((rule, index) => (
                <div key={index} className="flex items-center gap-2">
                  <Input
                    aria-label="agent-permission-action"
                    placeholder="action（如 edit）"
                    value={rule.action}
                    disabled={readOnly}
                    onChange={(event) =>
                      updatePermission(index, { action: event.target.value })
                    }
                  />
                  <Input
                    aria-label="agent-permission-resource"
                    placeholder="resource（如 *）"
                    value={rule.resource}
                    disabled={readOnly}
                    onChange={(event) =>
                      updatePermission(index, { resource: event.target.value })
                    }
                  />
                  <Select
                    aria-label="agent-permission-effect"
                    className="w-28"
                    value={rule.effect}
                    options={EFFECT_OPTIONS}
                    disabled={readOnly}
                    onChange={(value) =>
                      updatePermission(index, {
                        effect: value as AgentPermissionRule['effect'],
                      })
                    }
                  />
                  <Button
                    size="small"
                    danger
                    disabled={readOnly}
                    onClick={() => removePermission(index)}
                  >
                    删除
                  </Button>
                </div>
              ))}
            </div>

            <div className="col-span-2 flex flex-col gap-1">
              <label className="text-xs text-gray-500" htmlFor="agent-system">
                系统提示词
              </label>
              <Input.TextArea
                id="agent-system"
                aria-label="agent-system"
                className="font-mono"
                rows={10}
                value={fields.system}
                disabled={readOnly}
                onChange={(event) => patchFields({ system: event.target.value })}
              />
            </div>
          </div>
        )}

        {view === 'source' && (
          <div className="flex flex-col gap-1">
            <label className="text-xs text-gray-500" htmlFor="agent-raw">
              Markdown 源码（frontmatter + 正文）
            </label>
            <Input.TextArea
              id="agent-raw"
              aria-label="agent-raw"
              className="font-mono"
              rows={24}
              value={raw}
              disabled={readOnly}
              onChange={(event) => setRaw(event.target.value)}
            />
          </div>
        )}
      </div>
    </Drawer>
  );
}
