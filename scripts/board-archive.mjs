// 任务归档：把 status=已完成 的任务文件移入 docs/tasks/archive/YYYY-MM/。
// 用法：node scripts/board-archive.mjs [--month YYYY-MM] [--date YYYY-MM-DD]
//
// 归档 = 移动文件 + 把 status 改为「已归档」，Bases 看板按 groupOrder 自动隐藏该列。

import { existsSync, mkdirSync, readFileSync, readdirSync, statSync, unlinkSync, writeFileSync } from 'node:fs';
import { basename, join, resolve } from 'node:path';

import { readTaskFile, setFrontmatterField } from './board-check.mjs';

/** 挑出 status=已完成 的任务。 */
export function selectArchivable(items) {
  return items.filter((item) => item.data.status === '已完成');
}

/** 归档月份：优先 completed 的月份，否则用 fallback（当前月）。 */
export function archiveMonthOf(item, fallback) {
  const completed = String(item.data.completed ?? '');
  return /^\d{4}-\d{2}-\d{2}$/.test(completed) ? completed.slice(0, 7) : fallback;
}

/**
 * 归档文本：status 改为「已归档」；缺 completed 时补上归档日期。
 * 返回 { text, changed }。
 */
export function markArchived(text, date) {
  let current = text;
  let changed = false;

  const status = setFrontmatterField(current, 'status', '已归档');
  current = status.text;
  changed ||= status.changed;

  const { data } = readTaskFile('(item)', current);
  if (!data.completed) {
    const completed = setFrontmatterField(current, 'completed', date);
    current = completed.text;
    changed ||= completed.changed;
  }

  return { text: current, changed };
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
  const itemsDir = resolve('docs/tasks/items');
  const archiveRoot = resolve('docs/tasks/archive');

  if (!existsSync(itemsDir)) {
    console.error(`找不到任务目录：${itemsDir}`);
    process.exitCode = 1;
    return;
  }

  const date = argValue('--date', today());
  const fallbackMonth = argValue('--month', date.slice(0, 7));

  const items = walk(itemsDir).map((file) => readTaskFile(file, readFileSync(file, 'utf8')));
  const archivable = selectArchivable(items);

  if (archivable.length === 0) {
    console.log('无已完成任务');
    return;
  }

  for (const item of archivable) {
    const month = archiveMonthOf(item, fallbackMonth);
    const targetDir = join(archiveRoot, month);
    mkdirSync(targetDir, { recursive: true });

    const target = join(targetDir, basename(item.file));
    writeFileSync(target, markArchived(item.text, date).text, 'utf8');
    unlinkSync(item.file);
    console.log(`已归档 ${basename(item.file)} → docs/tasks/archive/${month}/`);
  }

  console.log(`共归档 ${archivable.length} 个任务`);
}

if (process.argv[1] && process.argv[1].endsWith('board-archive.mjs')) {
  main();
}
