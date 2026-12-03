// 任务看板校验：列/勾选/字段/链接/依赖/change 进度。
// 用法：node scripts/board-check.mjs [--fix-progress]
//
// 看板：docs/tasks/BOARD.md，相对链接以该文件所在目录为基准。
// 退出码：有 error 时为 1；warning 不影响退出码。

import { existsSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';

export const COLUMNS = ['待办', '进行中', '待验收', '已完成（本周）'];
export const DONE_COLUMN = COLUMNS[COLUMNS.length - 1];

const CARD_RE = /^(\s*)- \[([ xX])\] (.+?)\s*$/;
const COLUMN_RE = /^##\s+(.+?)\s*$/;
const FIELD_SEP = ' — ';
const PROGRESS_RE = /^(\d+)\/(\d+)$/;

// ── 解析 ────────────────────────────────────────────────────

/**
 * 把看板文本解析为列与卡片。
 * 无法识别的字段记在 card.unknownFields，交给校验环节报错。
 */
export function parseBoard(text) {
  const columns = [];
  let current = null;
  const issues = [];

  text.split(/\r?\n/).forEach((line, index) => {
    const lineNo = index + 1;

    const columnMatch = COLUMN_RE.exec(line);
    if (columnMatch) {
      current = { name: columnMatch[1], lineNo, cards: [] };
      columns.push(current);
      return;
    }

    const cardMatch = CARD_RE.exec(line);
    if (!cardMatch) return;

    const [, indentText, mark, body] = cardMatch;
    const parts = body.split(FIELD_SEP);
    const card = {
      lineNo,
      title: parts[0].trim(),
      checked: mark.toLowerCase() === 'x',
      indent: indentText.length > 0,
      req: null,
      id: null,
      deps: [],
      change: null,
      progress: null,
      unknownFields: [],
    };

    for (const raw of parts.slice(1)) {
      const field = raw.trim();

      const req = /^\[req\]\((.+)\)$/.exec(field);
      if (req) {
        card.req = req[1];
        continue;
      }
      const id = /^id:(\S+)$/.exec(field);
      if (id) {
        card.id = id[1];
        continue;
      }
      const dep = /^dep:(\S.*)$/.exec(field);
      if (dep) {
        card.deps = dep[1]
          .split(',')
          .map((d) => d.trim())
          .filter(Boolean);
        continue;
      }
      const change = /^change:(\S+)$/.exec(field);
      if (change) {
        card.change = change[1];
        continue;
      }
      const progress = PROGRESS_RE.exec(field);
      if (progress) {
        card.progress = field;
        continue;
      }
      if (field) card.unknownFields.push(field);
    }

    if (!current) {
      issues.push({ lineNo, message: '卡片出现在任何列标题之前' });
      return;
    }
    current.cards.push(card);
  });

  return { columns, issues };
}

// ── 校验 ────────────────────────────────────────────────────

/**
 * io 由调用方注入，便于测试：
 *   linkExists(target)  相对 BOARD.md 的链接是否存在
 *   changeExists(name)  openspec/changes/<name> 是否存在
 *   archivedChange(n)   已归档的 change
 *   archivedItem(id)    id 是否出现在归档文件里
 */
export function validateBoard(board, io) {
  const errors = [];
  const warnings = [];
  const allCards = board.columns.flatMap((column) => column.cards.map((card) => ({ column, card })));

  for (const issue of board.issues) errors.push(issue);

  const names = board.columns.map((column) => column.name);
  for (const expected of COLUMNS) {
    if (!names.includes(expected)) {
      errors.push({ lineNo: 0, message: `缺少列：${expected}` });
    }
  }
  for (const name of names) {
    if (!COLUMNS.includes(name)) {
      errors.push({ lineNo: 0, message: `未知列：${name}` });
    }
  }

  const byId = new Map();
  for (const { column, card } of allCards) {
    const where = `${column.name} · ${card.title}`;

    if (card.indent) {
      errors.push({ lineNo: card.lineNo, message: `${where}：看板只允许一级卡片，禁止子项缩进` });
    }
    if (card.checked && column.name !== DONE_COLUMN) {
      errors.push({ lineNo: card.lineNo, message: `${where}：只有「${DONE_COLUMN}」列可以勾选` });
    }
    if (!card.checked && column.name === DONE_COLUMN) {
      errors.push({ lineNo: card.lineNo, message: `${where}：已完成列的卡片未勾选（需 - [x]）` });
    }
    if (!card.req) {
      errors.push({ lineNo: card.lineNo, message: `${where}：缺少 [req](…) 链接` });
    } else if (!io.linkExists(card.req.split('#')[0])) {
      errors.push({ lineNo: card.lineNo, message: `${where}：req 链接不存在（${card.req}）` });
    }
    for (const field of card.unknownFields) {
      errors.push({ lineNo: card.lineNo, message: `${where}：无法识别的字段「${field}」` });
    }

    if (card.id) {
      if (byId.has(card.id)) {
        errors.push({ lineNo: card.lineNo, message: `${where}：id 重复（${card.id}）` });
      } else {
        byId.set(card.id, { column, card });
      }
    }

    if (card.change && !io.changeExists(card.change) && !io.archivedChange(card.change)) {
      errors.push({ lineNo: card.lineNo, message: `${where}：change 不存在（${card.change}）` });
    }
  }

  for (const { column, card } of allCards) {
    for (const dep of card.deps) {
      const target = byId.get(dep);
      if (target) {
        if (!target.card.checked) {
          warnings.push({
            lineNo: card.lineNo,
            message: `${column.name} · ${card.title}：依赖 ${dep} 尚未完成`,
          });
        }
        continue;
      }
      if (io.archivedItem(dep)) continue;
      errors.push({ lineNo: card.lineNo, message: `${column.name} · ${card.title}：dep 指向不存在的 id（${dep}）` });
    }
  }

  return { errors, warnings };
}

// ── 进度回写 ────────────────────────────────────────────────

function countTasks(tasksText) {
  const lines = tasksText.split(/\r?\n/);
  let total = 0;
  let done = 0;
  for (const line of lines) {
    const match = /^\s*- \[([ xX])\]/.exec(line);
    if (!match) continue;
    total += 1;
    if (match[1].toLowerCase() === 'x') done += 1;
  }
  return { total, done };
}

/**
 * 按 changes/<name>/tasks.md 的勾选数回写卡片进度。
 * readTasks 返回 null 时保留原进度，避免把进度清零。
 */
export function syncProgress(text, readTasks) {
  let changed = false;
  const lines = text.split(/\r?\n/).map((line) => {
    const match = CARD_RE.exec(line);
    if (!match) return line;

    const body = match[3];
    const changeField = /(?:^| — )change:(\S+)/.exec(body);
    if (!changeField) return line;

    const tasks = readTasks(changeField[1]);
    if (!tasks) return line;

    const { total, done } = countTasks(tasks);
    if (total === 0) return line;

    const next = `${done}/${total}`;
    const current = /(?:^| — )(\d+\/\d+)$/.exec(body);
    if (current && current[1] === next) return line;

    const updated = current
      ? line.slice(0, line.length - current[1].length) + next
      : `${line}${FIELD_SEP}${next}`;
    changed = true;
    return updated;
  });

  return { text: lines.join('\n'), changed };
}

// ── CLI ─────────────────────────────────────────────────────

function walkFiles(dir, out = []) {
  if (!existsSync(dir)) return out;
  for (const entry of readdirSync(dir)) {
    const full = join(dir, entry);
    if (statSync(full).isDirectory()) walkFiles(full, out);
    else out.push(full);
  }
  return out;
}

function main() {
  const boardPath = resolve('docs/tasks/BOARD.md');
  if (!existsSync(boardPath)) {
    console.error(`找不到任务看板：${boardPath}`);
    process.exitCode = 1;
    return;
  }

  const baseDir = dirname(boardPath);
  const changesDir = resolve('openspec/changes');
  const archiveDir = resolve('docs/tasks/archive');
  const fixProgress = process.argv.includes('--fix-progress');

  const readTasks = (name) => {
    const file = join(changesDir, name, 'tasks.md');
    return existsSync(file) ? readFileSync(file, 'utf8') : null;
  };
  const archivedChangeFiles = walkFiles(join(changesDir, 'archive'));
  const archivedBoard = walkFiles(archiveDir)
    .filter((p) => p.endsWith('.md'))
    .map((p) => readFileSync(p, 'utf8'))
    .join('\n');

  let text = readFileSync(boardPath, 'utf8');

  if (fixProgress) {
    const synced = syncProgress(text, readTasks);
    if (synced.changed) {
      writeFileSync(boardPath, synced.text, 'utf8');
      text = synced.text;
      console.log('已回写 tasks.md 进度');
    }
  }

  const board = parseBoard(text);
  const { errors, warnings } = validateBoard(board, {
    linkExists: (target) => existsSync(resolve(baseDir, target)),
    changeExists: (name) => existsSync(join(changesDir, name)),
    archivedChange: (name) => archivedChangeFiles.some((p) => p.includes(`/${name}/`) || p.endsWith(`${name}/tasks.md`)),
    archivedItem: (id) => archivedBoard.includes(`id:${id}`),
  });

  const totalCards = board.columns.reduce((n, column) => n + column.cards.length, 0);
  for (const { lineNo, message } of errors) console.error(`错误 L${lineNo}: ${message}`);
  for (const { lineNo, message } of warnings) console.warn(`警告 L${lineNo}: ${message}`);
  console.log(`任务看板：${totalCards} 张卡片，${errors.length} 个错误，${warnings.length} 个警告`);

  if (errors.length > 0) process.exitCode = 1;
}

if (process.argv[1] && process.argv[1].endsWith('board-check.mjs')) {
  main();
}
