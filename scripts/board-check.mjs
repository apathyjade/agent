// 任务看板校验：一任务一文件（docs/tasks/items/*.md）+ Obsidian Bases 视图。
// 用法：node scripts/board-check.mjs [--fix-progress]
//
// 约定：vault 根 = 仓库的 docs/，因此 req 写 [[prd/<slug>]] 能同时被 Obsidian 与脚本解析。
// 退出码：有 error 时为 1；warning 不影响退出码。

import { existsSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { dirname, join, resolve } from 'node:path';

export const STATUSES = ['待办', '进行中', '待验收', '已完成', '已归档'];
export const TASK_TYPE = 'task';

// 阶段门：进入执行/验收必须有 change，进入验收/完成必须有 verified（提交 sha）。
const NEEDS_CHANGE = ['进行中', '待验收'];
const NEEDS_VERIFIED = ['待验收', '已完成'];
const VERIFIED_RE = /^[0-9a-f]{7,40}$/i;

// ── frontmatter ─────────────────────────────────────────────

function parseValue(raw) {
  const value = raw.trim();
  if (value === '') return '';
  if (value.startsWith('"') && value.endsWith('"') && value.length > 1) {
    return value.slice(1, -1).replace(/\\"/g, '"');
  }
  if (value.startsWith("'") && value.endsWith("'") && value.length > 1) {
    return value.slice(1, -1);
  }
  if (value.startsWith('[') && value.endsWith(']')) {
    return value
      .slice(1, -1)
      .split(',')
      .map((part) => parseValue(part))
      .filter((part) => part !== '');
  }
  return value;
}

/**
 * 解析最小 YAML 子集：`key: value` / 内联数组 / 引号标量。
 * 不支持的写法（嵌套、块数组、行内注释）记入 issues，交由校验报错。
 */
export function parseFrontmatter(text) {
  const lines = text.split(/\r?\n/);
  if ((lines[0] ?? '').trim() !== '---') {
    return { data: null, issues: [{ lineNo: 1, message: '缺少 frontmatter（文件必须以下列 --- 开头并闭合）' }] };
  }

  const end = lines.findIndex((line, index) => index > 0 && line.trim() === '---');
  if (end < 0) {
    return { data: null, issues: [{ lineNo: 1, message: 'frontmatter 未闭合，找不到结尾的 ---' }] };
  }

  const data = {};
  const issues = [];

  for (let index = 1; index < end; index += 1) {
    const raw = lines[index];
    if (raw.trim() === '' || raw.trimStart().startsWith('#')) continue;

    const match = /^([A-Za-z_][\w-]*):\s*(.*)$/.exec(raw);
    if (!match) {
      issues.push({ lineNo: index + 1, message: `无法解析的 frontmatter 行「${raw}」` });
      continue;
    }
    data[match[1]] = parseValue(match[2]);
  }

  return { data, issues };
}

/** 读取并解析一个任务文件。 */
export function readTaskFile(file, text) {
  const { data, issues } = parseFrontmatter(text);
  return { file, text, data: data ?? {}, issues };
}

// ── 写入 frontmatter 字段 ───────────────────────────────────

/**
 * 改写（或插入）第一个 frontmatter 字段，保留其余行与行尾风格。
 * 值里出现 `#`（如 docs-index#1）不会被视为注释——本文件不支持行内注释。
 */
export function setFrontmatterField(text, key, value) {
  const lines = text.split(/\r?\n/);
  const end = lines.findIndex((line, index) => index > 0 && line.trim() === '---');
  if (end < 0) return { text, changed: false };

  const next = `${key}: ${value}`;
  const at = lines.findIndex((line, index) => index > 0 && index < end && line.startsWith(`${key}:`));

  if (at >= 0) {
    if (lines[at] === next) return { text, changed: false };
    lines[at] = next;
    return { text: lines.join('\n'), changed: true };
  }

  lines.splice(end, 0, next);
  return { text: lines.join('\n'), changed: true };
}

/** 把一个 frontmatter 内联数组解析为字符串数组。 */
export function asList(value) {
  if (Array.isArray(value)) return value;
  if (typeof value === 'string' && value !== '') return [value];
  return [];
}

// ── 校验 ────────────────────────────────────────────────────

/**
 * io 由调用方注入，便于测试：
 *   reqExists(item, req)   req 指向的文件是否存在
 *   changeExists(name)     openspec/changes/<name> 是否存在
 *   archivedChange(name)   该 change 是否已归档
 *   archivedItem(id)       该 id 是否出现在归档任务里
 */
export function validateTasks(items, io) {
  const errors = [];
  const warnings = [];
  const byId = new Map();
  const statusById = new Map();

  for (const item of items) {
    const at = (message) => errors.push({ file: item.file, message });
    const warn = (message) => warnings.push({ file: item.file, message });

    for (const issue of item.issues) at(issue.message);

    const { data } = item;
    if (data.type !== TASK_TYPE) {
      at(`type 必须为 ${TASK_TYPE}（Bases 视图按它筛选）`);
    }
    if (!STATUSES.includes(data.status)) {
      at(`status 必须是 ${STATUSES.join(' / ')}，当前为「${data.status ?? '空'}」`);
    }
    if (!data.req) {
      at('缺少 req（指向需求文档）');
    } else if (!io.reqExists(item, data.req)) {
      at(`req 无法解析：${data.req}`);
    }
    if (data.progress !== undefined && !/^\d+\/\d+$/.test(String(data.progress))) {
      at(`progress 必须是 n/m，当前为「${data.progress}」`);
    }
    if (data.change && !io.changeExists(data.change) && !io.archivedChange(data.change)) {
      at(`change 不存在：${data.change}`);
    }
    if (NEEDS_CHANGE.includes(data.status) && !data.change) {
      at(`status 为「${data.status}」必须填 change（指向 openspec/changes/<name>）`);
    }
    if (NEEDS_VERIFIED.includes(data.status)) {
      if (!data.verified) {
        at(`status 为「${data.status}」必须填 verified（验收提交 sha）`);
      } else if (!VERIFIED_RE.test(String(data.verified))) {
        at(`verified 必须是 7–40 位十六进制 sha，当前为「${data.verified}」`);
      } else if (io.verifyCommit && io.verifyCommit(String(data.verified)) === false) {
        at(`verified 指向的提交不存在或不在任何分支上：${data.verified}`);
      }
    }
    if (data.req && io.reqExists(item, data.req)) {
      const reqStatus = io.reqStatus(item, data.req);
      if (reqStatus !== 'approved') {
        at(`PRD 状态必须是 approved，当前为「${reqStatus ?? '缺失'}」`);
      }
    }
    if (data.status === '待验收' && data.change) {
      const tasksText = io.tasksOf(data.change);
      if (tasksText === null) {
        at(`无法读取 change 的 tasks.md：${data.change}`);
      } else {
        const { total, done } = countTasks(tasksText);
        if (total === 0) at(`change ${data.change} 的 tasks.md 没有可勾项，无法判定完成`);
        else if (done < total) at(`change ${data.change} 的 tasks.md 还有 ${total - done} 项未勾，不能进待验收`);
      }
    }
    if (data.status === '已完成' && !data.completed) {
      warn('已完成但缺 completed 日期（归档时按当天月份）');
    }
    if (data.completed !== undefined && !/^\d{4}-\d{2}-\d{2}$/.test(String(data.completed))) {
      at(`completed 必须是 YYYY-MM-DD，当前为「${data.completed}」`);
    }

    if (data.id) {
      if (byId.has(data.id)) {
        at(`id 重复：${data.id}`);
      } else {
        byId.set(data.id, item.file);
        statusById.set(data.id, data.status);
      }
    }
  }

  for (const item of items) {
    for (const dep of asList(item.data.dep)) {
      if (byId.has(dep)) {
        if (statusById.get(dep) !== '已完成') {
          warnings.push({ file: item.file, message: `依赖 ${dep} 尚未完成` });
        }
        continue;
      }
      if (io.archivedItem(dep)) continue;
      errors.push({ file: item.file, message: `dep 指向不存在的 id：${dep}` });
    }
  }

  return { errors, warnings };
}

// ── tasks.md 进度 ──────────────────────────────────────────

export function countTasks(tasksText) {
  let total = 0;
  let done = 0;
  for (const line of tasksText.split(/\r?\n/)) {
    const match = /^\s*- \[([ xX])\]/.exec(line);
    if (!match) continue;
    total += 1;
    if (match[1].toLowerCase() === 'x') done += 1;
  }
  return { total, done };
}

/** 按 tasks.md 勾选数回写 progress；没有可数的任务时不动。 */
export function syncProgress(text, tasksText) {
  const { total, done } = countTasks(tasksText);
  if (total === 0) return { text, changed: false };
  return setFrontmatterField(text, 'progress', `${done}/${total}`);
}

// ── 文件系统接线 ────────────────────────────────────────────

function walk(dir, out = []) {
  if (!existsSync(dir)) return out;
  for (const entry of readdirSync(dir)) {
    const full = join(dir, entry);
    if (statSync(full).isDirectory()) walk(full, out);
    else if (full.endsWith('.md')) out.push(full);
  }
  return out;
}

function main() {
  const itemsDir = resolve('docs/tasks/items');
  const archiveDir = resolve('docs/tasks/archive');
  const docsRoot = resolve('docs');
  const changesDir = resolve('openspec/changes');
  const fixProgress = process.argv.includes('--fix-progress');

  if (!existsSync(itemsDir)) {
    console.error(`找不到任务目录：${itemsDir}`);
    process.exitCode = 1;
    return;
  }

  const files = walk(itemsDir);
  const readTasks = (name) => {
    const file = join(changesDir, name, 'tasks.md');
    return existsSync(file) ? readFileSync(file, 'utf8') : null;
  };

  const items = files.map((file) => readTaskFile(file, readFileSync(file, 'utf8')));

  if (fixProgress) {
    for (const item of items) {
      const change = item.data.change;
      if (!change) continue;
      const tasks = readTasks(change);
      if (!tasks) continue;
      const synced = syncProgress(item.text, tasks);
      if (!synced.changed) continue;
      writeFileSync(item.file, synced.text, 'utf8');
      item.text = synced.text;
      item.data = readTaskFile(item.file, synced.text).data;
      console.log(`已回写进度：${item.file}`);
    }
  }

  const archived = walk(archiveDir).map((file) => readFileSync(file, 'utf8'));
  const archivedIds = new Set();
  for (const text of archived) {
    const id = readTaskFile('(archive)', text).data.id;
    if (id) archivedIds.add(id);
  }
  const archivedChanges = new Set();
  for (const text of archived) {
    const change = readTaskFile('(archive)', text).data.change;
    if (change) archivedChanges.add(change);
  }

  const reqPath = (item, req) => {
    const wiki = /^\[\[([^\]|]+)(\|[^\]]*)?\]\]$/.exec(req);
    if (wiki) {
      const target = wiki[1].endsWith('.md') ? wiki[1] : `${wiki[1]}.md`;
      return resolve(docsRoot, target);
    }
    return resolve(dirname(item.file), req);
  };

  const reqExists = (item, req) => existsSync(reqPath(item, req));

  const reqStatus = (item, req) => {
    const file = reqPath(item, req);
    if (!existsSync(file)) return null;
    return readTaskFile(file, readFileSync(file, 'utf8')).data.status ?? null;
  };

  // verified 只验形状会放过手打或拼错的 sha，这里再确认提交存在且可从某个分支到达。
  const verifyCommit = (sha) => {
    try {
      const out = execFileSync('git', ['branch', '--all', '--contains', sha], {
        encoding: 'utf8',
        stdio: ['ignore', 'pipe', 'ignore'],
      });
      return out.trim() !== '';
    } catch (error) {
      // git 不存在时跳过该校验，避免把环境问题判成卡面错误
      return error?.code === 'ENOENT';
    }
  };

  const { errors, warnings } = validateTasks(items, {
    reqExists,
    reqStatus,
    tasksOf: readTasks,
    verifyCommit,
    changeExists: (name) => existsSync(join(changesDir, name)),
    archivedChange: (name) => archivedChanges.has(name),
    archivedItem: (id) => archivedIds.has(id),
  });

  for (const { file, message } of errors) console.error(`错误 ${relative(file)}: ${message}`);
  for (const { file, message } of warnings) console.warn(`警告 ${relative(file)}: ${message}`);
  console.log(`任务：${items.length} 个，${errors.length} 个错误，${warnings.length} 个警告`);

  if (errors.length > 0) process.exitCode = 1;
}

function relative(file) {
  return file.startsWith('(archive)') ? file : file.replace(`${resolve('.')}\\`, '').replace(`${resolve('.')}/`, '');
}

if (process.argv[1] && process.argv[1].endsWith('board-check.mjs')) {
  main();
}
