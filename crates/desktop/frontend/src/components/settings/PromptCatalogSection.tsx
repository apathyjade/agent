import { useEffect, useMemo, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { RotateCcw, Save, TriangleAlert } from 'lucide-react';
import { useStore } from '../../store';
import type { PromptCatalogItem, PromptOverrideScope } from '../../api/prompts';

/** 分类展示名与固定顺序；未知分类追加在末尾。 */
const CATEGORY_LABELS: Array<[string, string]> = [
  ['task_protocol', '任务协议'],
  ['session', '会话'],
  ['role', '角色'],
  ['planner', '规划'],
  ['routing', '路由'],
  ['clarification', '澄清'],
  ['workflow', '工作流'],
  ['tool', '工具'],
];

const SOURCE_LABELS: Record<PromptCatalogItem['source'], string> = {
  builtin: '内置默认',
  global: '全局覆盖',
  project: '项目覆盖',
};

/** 与解析器耦合的分类：改动字段名会让对应解析失败。 */
const CONTRACT_NOTES: Record<string, string> = {
  task_protocol:
    '工具调用契约：必须保留任务协议段落与状态字段，删改会让任务状态机与工具审批失配。',
  planner: '必须返回约定 JSON（rationale / steps / edges），改字段名会让计划解析失败。',
  routing: '路由提示词：影响任务拆解与执行路径选择，改动可能改变路由结果。',
  workflow: '必须输出 name / trigger / steps 的 YAML schema，改结构会让工作流无法加载。',
  role: '角色身份文案：只影响措辞与行为倾向，没有结构契约。',
  session: '会话默认提示：只影响语气与开头行为，没有结构契约。',
  clarification: '澄清追问文案：只影响问题措辞，没有结构契约。',
  tool: '工具描述文案：会被模型当作工具说明阅读。',
};

/** 按分类分组，保持固定顺序。 */
function groupByCategory(items: PromptCatalogItem[]): Array<[string, PromptCatalogItem[]]> {
  const buckets = new Map<string, PromptCatalogItem[]>();
  for (const item of items) {
    const list = buckets.get(item.category) ?? [];
    list.push(item);
    buckets.set(item.category, list);
  }
  const ordered: Array<[string, PromptCatalogItem[]]> = [];
  for (const [key] of CATEGORY_LABELS) {
    const list = buckets.get(key);
    if (list && list.length > 0) {
      ordered.push([key, list]);
      buckets.delete(key);
    }
  }
  for (const [key, list] of buckets) {
    ordered.push([key, list]);
  }
  return ordered;
}

function categoryLabel(category: string): string {
  return CATEGORY_LABELS.find(([key]) => key === category)?.[1] ?? category;
}

/** 内置提示词管理：分类列表 + 正文编辑 + 覆盖保存/恢复默认。 */
export function PromptCatalogSection() {
  const promptCatalog = useStore((s) => s.promptCatalog);
  const promptCatalogLoading = useStore((s) => s.promptCatalogLoading);
  const promptCatalogError = useStore((s) => s.promptCatalogError);
  const fetchPromptCatalog = useStore((s) => s.fetchPromptCatalog);
  const savePromptOverride = useStore((s) => s.savePromptOverride);
  const resetPromptOverride = useStore((s) => s.resetPromptOverride);
  const resetAllPromptOverrides = useStore((s) => s.resetAllPromptOverrides);

  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [draft, setDraft] = useState('');
  const [scope, setScope] = useState<PromptOverrideScope>('global');
  const [pendingReset, setPendingReset] = useState<{ item: PromptCatalogItem } | null>(null);
  const [confirmResetAll, setConfirmResetAll] = useState(false);
  // 内置提示词与解析器耦合：选中后先只读，确认「高级编辑」才解锁。
  const [unlockTarget, setUnlockTarget] = useState<PromptCatalogItem | null>(null);
  const [unlockedId, setUnlockedId] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    fetchPromptCatalog();
  }, [fetchPromptCatalog]);

  // daemon 写盘后会广播；收到即重新拉取，避免两个窗口各自改覆盖后视图过期。
  useEffect(() => {
    const unlisten = listen('prompt_catalog_updated', () => {
      fetchPromptCatalog();
    });
    return () => {
      unlisten.then((off) => off()).catch(() => undefined);
    };
  }, [fetchPromptCatalog]);

  const groups = useMemo(() => groupByCategory(promptCatalog), [promptCatalog]);
  const selected = promptCatalog.find((item) => item.id === selectedId) ?? null;

  useEffect(() => {
    setDraft(selected?.body ?? '');
    // 换条目即回到只读，避免顺手把上一条的解锁状态带过来。
    setUnlockedId(null);
    setUnlockTarget(null);
  }, [selectedId, selected?.body]);

  const editable = selected !== null && unlockedId === selected.id;

  const applyReset = async (item: PromptCatalogItem) => {
    setPendingReset(null);
    try {
      await resetPromptOverride(item.id, scope);
      setNotice(`已恢复 ${item.title}（${SOURCE_LABELS[scope]}已删除）`);
    } catch (err) {
      setNotice(`恢复失败：${String(err)}`);
    }
  };

  const applyResetAll = async () => {
    setConfirmResetAll(false);
    try {
      await resetAllPromptOverrides(scope);
      setNotice(`已清空${SOURCE_LABELS[scope]}的全部覆盖`);
    } catch (err) {
      setNotice(`清空失败：${String(err)}`);
    }
  };

  const save = async () => {
    if (!selected) return;
    try {
      await savePromptOverride(selected.id, draft, scope);
      setNotice(`已保存到${SOURCE_LABELS[scope]}：${selected.id}`);
    } catch (err) {
      setNotice(`保存失败：${String(err)}`);
    }
  };

  return (
    <section className="space-y-3">
      <div className="flex items-start justify-between gap-3">
        <div>
          <div className="flex items-center gap-2">
            <h3 className="text-sm font-medium text-gray-900 dark:text-gray-100">内置提示词</h3>
            <span className="text-[10px] px-1.5 py-0.5 rounded-full bg-amber-100 dark:bg-amber-900/40 text-amber-700 dark:text-amber-300">
              高级
            </span>
          </div>
          <p className="text-xs text-gray-500 dark:text-gray-400 mt-1">
            内置默认随程序发布；全局与项目覆盖层优先于内置。保存写文件后立即热加载，
            「恢复默认」删除对应覆盖文件即可回落。这类提示与解析器耦合，默认只读，
            点「编辑」并确认后才能改。
          </p>
        </div>
        <div className="flex items-center gap-2">
          <label className="text-xs text-gray-500 dark:text-gray-400">保存范围</label>
          <select
            value={scope}
            onChange={(event) => setScope(event.target.value as PromptOverrideScope)}
            className="text-xs px-2 py-1 rounded-lg border border-gray-200 dark:border-gray-600 bg-white dark:bg-gray-800"
          >
            <option value="global">全局</option>
            <option value="project">项目</option>
          </select>
          <button
            onClick={() => setConfirmResetAll(true)}
            className="px-2 py-1 text-xs rounded-lg border border-red-200 dark:border-red-900 text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-900/20"
          >
            恢复全部
          </button>
        </div>
      </div>

      <div className="flex items-start gap-2 p-2 rounded-lg bg-amber-50 dark:bg-amber-900/20 text-xs text-amber-700 dark:text-amber-300">
        <TriangleAlert size={14} className="mt-0.5 shrink-0" />
        <span>
          关键类别（任务协议、会话、角色、规划、路由、澄清）拒绝保存空白或纯占位符正文；
          清空覆盖后立即回落到上一层。
        </span>
      </div>

      {confirmResetAll && (
        <div className="flex items-center justify-between gap-2 p-3 rounded-lg border border-red-200 dark:border-red-900 bg-red-50 dark:bg-red-900/20 text-xs">
          <span className="text-red-700 dark:text-red-300">
            确认清空{SOURCE_LABELS[scope]}的全部覆盖？该层所有自定义正文都会丢失。
          </span>
          <div className="flex gap-2">
            <button
              onClick={applyResetAll}
              className="px-2 py-1 rounded-lg bg-red-600 text-white hover:bg-red-700"
            >
              确认清空
            </button>
            <button
              onClick={() => setConfirmResetAll(false)}
              className="px-2 py-1 rounded-lg border border-gray-200 dark:border-gray-600"
            >
              取消
            </button>
          </div>
        </div>
      )}

      {notice && (
        <p className="text-xs text-gray-500 dark:text-gray-400" role="status">
          {notice}
        </p>
      )}
      {promptCatalogError && (
        <p className="text-xs text-red-600 dark:text-red-400">加载失败：{promptCatalogError}</p>
      )}

      <div className="grid grid-cols-1 lg:grid-cols-3 gap-3">
        <div className="lg:col-span-1 space-y-3 max-h-[28rem] overflow-y-auto pr-1">
          {promptCatalogLoading && (
            <p className="text-xs text-gray-400">正在加载提示词…</p>
          )}
          {groups.map(([category, items]) => (
            <div key={category} className="space-y-1">
              <h4 className="text-xs font-medium text-gray-400 uppercase tracking-wide">
                {categoryLabel(category)}
              </h4>
              {items.map((item) => (
                <button
                  key={item.id}
                  onClick={() => setSelectedId(item.id)}
                  className={`w-full text-left px-2 py-1.5 rounded-lg border transition-colors ${
                    item.id === selectedId
                      ? 'border-purple-300 dark:border-purple-700 bg-purple-50 dark:bg-purple-900/20'
                      : 'border-transparent hover:bg-gray-50 dark:hover:bg-gray-700/40'
                  }`}
                >
                  <div className="flex items-center gap-1.5">
                    <span className="text-xs text-gray-800 dark:text-gray-200">{item.title}</span>
                    {item.invalid && (
                      <span className="text-[10px] px-1.5 py-0.5 rounded-full bg-red-100 dark:bg-red-900/40 text-red-600 dark:text-red-400">
                        覆盖无效
                      </span>
                    )}
                  </div>
                  <div className="text-[10px] text-gray-400">
                    {item.id} · {SOURCE_LABELS[item.source]}
                  </div>
                </button>
              ))}
            </div>
          ))}
        </div>

        <div className="lg:col-span-2 space-y-2">
          {selected ? (
            <>
              <div className="flex items-center justify-between gap-2">
                <div>
                  <h4 className="text-sm text-gray-900 dark:text-gray-100">{selected.title}</h4>
                  <p className="text-[11px] text-gray-400">
                    {selected.id} · {SOURCE_LABELS[selected.source]}
                    {selected.path ? ` · ${selected.path}` : ''}
                  </p>
                </div>
                <div className="flex items-center gap-2">
                  {!editable && (
                    <button
                      onClick={() => setUnlockTarget(selected)}
                      className="flex items-center gap-1 px-2 py-1 text-xs rounded-lg border border-amber-300 dark:border-amber-800 text-amber-700 dark:text-amber-300 hover:bg-amber-50 dark:hover:bg-amber-900/20"
                    >
                      编辑
                    </button>
                  )}
                  <button
                    onClick={() => setPendingReset({ item: selected })}
                    disabled={selected.source === 'builtin'}
                    title={
                      selected.source === 'builtin'
                        ? '当前已是内置默认，无需恢复'
                        : `删除${SOURCE_LABELS[scope]}覆盖并回落`
                    }
                    className="flex items-center gap-1 px-2 py-1 text-xs rounded-lg border border-gray-200 dark:border-gray-600 disabled:opacity-40 disabled:cursor-not-allowed hover:bg-gray-50 dark:hover:bg-gray-700/40"
                  >
                    <RotateCcw size={12} />
                    恢复默认
                  </button>
                  <button
                    onClick={save}
                    disabled={!editable}
                    title={editable ? '写入覆盖层' : '先点「编辑」确认后才能保存'}
                    className="flex items-center gap-1 px-2 py-1 text-xs rounded-lg bg-purple-600 text-white hover:bg-purple-700 disabled:opacity-40 disabled:cursor-not-allowed"
                  >
                    <Save size={12} />
                    保存
                  </button>
                </div>
              </div>

              {unlockTarget && (
                <div className="flex items-center justify-between gap-2 p-3 rounded-lg border border-amber-300 dark:border-amber-800 bg-amber-50 dark:bg-amber-900/20 text-xs">
                  <span className="text-amber-800 dark:text-amber-300">
                    确认编辑「{unlockTarget.title}」？{CONTRACT_NOTES[unlockTarget.category] ??
                      '改动会直接影响模型输入。'}
                    改坏后可用「恢复默认」回落。
                  </span>
                  <div className="flex gap-2">
                    <button
                      onClick={() => {
                        setUnlockedId(unlockTarget.id);
                        setUnlockTarget(null);
                      }}
                      className="px-2 py-1 rounded-lg bg-amber-600 text-white hover:bg-amber-700"
                    >
                      确认编辑
                    </button>
                    <button
                      onClick={() => setUnlockTarget(null)}
                      className="px-2 py-1 rounded-lg border border-gray-200 dark:border-gray-600"
                    >
                      取消
                    </button>
                  </div>
                </div>
              )}

              {pendingReset && (
                <div className="flex items-center justify-between gap-2 p-3 rounded-lg border border-red-200 dark:border-red-900 bg-red-50 dark:bg-red-900/20 text-xs">
                  <span className="text-red-700 dark:text-red-300">
                    确认把「{pendingReset.item.title}」恢复到上一层的默认正文？将删除
                    {SOURCE_LABELS[scope]}的覆盖文件。
                  </span>
                  <div className="flex gap-2">
                    <button
                      onClick={() => applyReset(pendingReset.item)}
                      className="px-2 py-1 rounded-lg bg-red-600 text-white hover:bg-red-700"
                    >
                      确认恢复
                    </button>
                    <button
                      onClick={() => setPendingReset(null)}
                      className="px-2 py-1 rounded-lg border border-gray-200 dark:border-gray-600"
                    >
                      取消
                    </button>
                  </div>
                </div>
              )}

              {selected.description && (
                <p className="text-[11px] text-gray-400">{selected.description}</p>
              )}
              <p className="text-[11px] text-amber-700 dark:text-amber-300">
                {CONTRACT_NOTES[selected.category] ?? '改动会直接影响模型输入。'}
              </p>
              <textarea
                value={draft}
                onChange={(event) => setDraft(event.target.value)}
                readOnly={!editable}
                rows={16}
                spellCheck={false}
                className={`w-full font-mono text-xs p-3 rounded-xl border bg-white dark:bg-gray-800 text-gray-800 dark:text-gray-200 ${
                  editable
                    ? 'border-gray-200 dark:border-gray-600'
                    : 'border-gray-100 dark:border-gray-700 opacity-70'
                }`}
              />
            </>
          ) : (
            <p className="text-xs text-gray-400">从左侧选择一条提示词查看并编辑正文。</p>
          )}
        </div>
      </div>
    </section>
  );
}
