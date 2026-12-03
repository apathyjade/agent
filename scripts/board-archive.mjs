// 任务看板归档：把「已完成（本周）」的卡片移入按月归档文件。
// 用法：node scripts/board-archive.mjs [--month YYYY-MM] [--date YYYY-MM-DD]
//
// 归档行把进度冻结为 `change:<name> (n/m)`，因为 opsx-archive 后 changes/ 会消失。

import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

import { DONE_COLUMN } from './board-check.mjs';

const COLUMN_RE = /^##\s+(.+?)\s*$/;
const CARD_RE = /^- \[([ xX])\] (.+?)\s*$/;
const FIELD_SEP = ' — ';
const TRAILING_PROGRESS_RE = /(\d+\/\d+)$/;

/**
 * 把卡片体内的进度改写为冻结写法：
 *   `change:b5 — 7/7` → `change:b5 (7/7)`
 *   `… — 7/7`        → `… — (7/7)`
 * 已冻结的写法保持不变。
 */
export function freezeProgress(body) {
  const withChange = /(change:\S+) — (\d+\/\d+)$/.exec(body);
  if (withChange) {
    return `${body.slice(0, withChange.index)}${withChange[1]} (${withChange[2]})`;
  }
  const bare = TRAILING_PROGRESS_RE.exec(body);
  if (bare && !body.endsWith(`(${bare[1]})`)) {
    return `${body.slice(0, bare.index)}(${bare[1]})`;
  }
  return body;
}

/**
 * 从看板文本中取走「已完成」列里已勾选的卡片。
 * 返回剩余看板文本、被取走的卡片行（原始）、归档行（带日期与冻结进度）。
 */
export function splitCompleted(text, date) {
  const board = [];
  const archivedLines = [];
  let inDone = false;

  for (const line of text.split(/\r?\n/)) {
    const column = COLUMN_RE.exec(line);
    if (column) {
      inDone = column[1] === DONE_COLUMN;
      board.push(line);
      continue;
    }

    const card = CARD_RE.exec(line);
    if (inDone && card && card[1].toLowerCase() === 'x') {
      const body = freezeProgress(card[2]);
      archivedLines.push(`- [x] ${body}${FIELD_SEP}归档 ${date}`);
      continue;
    }

    board.push(line);
  }

  return { board: board.join('\n'), archivedLines };
}

/**
 * 把归档行并入当月归档文件内容。
 * 文件不存在（空串）时生成月份标题；已有内容时追加到末尾，不重复标题。
 */
export function mergeArchive(existing, lines, month) {
  const header = `# 任务归档 ${month}`;
  const fresh = lines.filter((line) => !existing.includes(line));

  if (existing.trim() === '') {
    return `${header}\n\n${fresh.join('\n')}\n`;
  }

  const body = existing.replace(/\s+$/, '');
  if (fresh.length === 0) return `${body}\n`;
  return `${body}\n${fresh.join('\n')}\n`;
}

// ── CLI ─────────────────────────────────────────────────────

function argValue(name, fallback) {
  const index = process.argv.indexOf(name);
  return index >= 0 && process.argv[index + 1] ? process.argv[index + 1] : fallback;
}

function today() {
  const now = new Date();
  const pad = (value) => String(value).padStart(2, '0');
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
}

function main() {
  const boardPath = resolve('docs/tasks/BOARD.md');
  if (!existsSync(boardPath)) {
    console.error(`找不到任务看板：${boardPath}`);
    process.exitCode = 1;
    return;
  }

  const date = argValue('--date', today());
  const month = argValue('--month', date.slice(0, 7));
  const archiveDir = resolve('docs/tasks/archive');
  const archivePath = join(archiveDir, `${month}.md`);

  const text = readFileSync(boardPath, 'utf8');
  const { board, archivedLines } = splitCompleted(text, date);

  if (archivedLines.length === 0) {
    console.log('无已完成卡片');
    return;
  }

  mkdirSync(archiveDir, { recursive: true });
  const existing = existsSync(archivePath) ? readFileSync(archivePath, 'utf8') : '';

  writeFileSync(boardPath, board, 'utf8');
  writeFileSync(archivePath, mergeArchive(existing, archivedLines, month), 'utf8');
  console.log(`已归档 ${archivedLines.length} 张卡片到 ${archivePath}`);
}

if (process.argv[1] && process.argv[1].endsWith('board-archive.mjs')) {
  main();
}
