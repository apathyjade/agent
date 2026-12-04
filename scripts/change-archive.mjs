// 归档一个 change：校验分级产物与 tasks.md 勾选，再把目录移入 changes/archive/。
// 用法：node scripts/change-archive.mjs <name>
//
// 只做本地目录移动，不碰 git；卡面归档另用 cargo make board-archive。

import { existsSync, mkdirSync, readFileSync, readdirSync, renameSync, statSync } from 'node:fs';
import { join, resolve } from 'node:path';

import { countTasks } from './board-check.mjs';
import { checkChangeArtifacts, gradeOf } from './flow-check.mjs';

/** archive 下的目标路径（始终用 /，便于跨平台断言与输出）。 */
export function archiveTarget(name) {
  return `openspec/changes/archive/${name}`;
}

/** 归档前校验：分级产物齐备 + tasks.md 可勾且全勾。 */
export function checkArchivable(grade, files) {
  const errors = checkChangeArtifacts(grade, files);
  const { total, done } = countTasks(files.tasks ?? '');
  if (total === 0) {
    errors.push('tasks.md 没有可勾项，拒绝归档');
  } else if (done < total) {
    errors.push(`tasks.md 还有 ${total - done} 项未勾，拒绝归档`);
  }
  return errors;
}

// ── 文件系统接线 ────────────────────────────────────────────

function readText(file) {
  return existsSync(file) ? readFileSync(file, 'utf8') : null;
}

function walkSpecs(dir, out = []) {
  if (!existsSync(dir)) return out;
  for (const entry of readdirSync(dir)) {
    const full = join(dir, entry);
    if (statSync(full).isDirectory()) walkSpecs(full, out);
    else if (entry === 'spec.md') out.push(readFileSync(full, 'utf8'));
  }
  return out;
}

function main() {
  const name = process.argv.slice(2).find((arg) => !arg.startsWith('--'));
  if (!name) {
    console.error('用法：cargo make change-archive <name>');
    process.exitCode = 1;
    return;
  }

  const dir = resolve('openspec/changes', name);
  const target = join(resolve('openspec/changes/archive'), name);

  if (!existsSync(dir)) {
    console.error(`change 不存在：${name}`);
    process.exitCode = 1;
    return;
  }
  if (existsSync(target)) {
    console.error(`归档目录已存在同名 change：${archiveTarget(name)}`);
    process.exitCode = 1;
    return;
  }

  const { grade, error } = gradeOf(readText(join(dir, 'proposal.md')));
  if (error) {
    console.error(`错误 ${name}: ${error}`);
    process.exitCode = 1;
    return;
  }

  const files = {
    tasks: readText(join(dir, 'tasks.md')),
    design: readText(join(dir, 'design.md')),
    specs: walkSpecs(join(dir, 'specs')),
  };
  const errors = checkArchivable(grade, files);
  if (errors.length > 0) {
    for (const message of errors) console.error(`错误 ${name}: ${message}`);
    process.exitCode = 1;
    return;
  }

  mkdirSync(resolve('openspec/changes/archive'), { recursive: true });
  renameSync(dir, target);
  console.log(`已归档 ${name} → ${archiveTarget(name)}/`);
  console.log('下一步：cargo make board-archive');
}

if (process.argv[1] && process.argv[1].endsWith('change-archive.mjs')) {
  main();
}
