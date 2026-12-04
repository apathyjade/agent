// 在途 change 的阶段门校验：分级声明 + 分级必需产物 + 归档重名 + 豁免清单。
// 用法：node scripts/flow-check.mjs
//
// 分级写在 proposal.md 的 frontmatter：grade: small | standard | large。
// 既有 change 不在其中（proposal.md 无 frontmatter），由 openspec/flow-legacy.txt 一次性豁免。
// 退出码：有 error 时为 1。

import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { join, resolve } from 'node:path';

import { parseFrontmatter } from './board-check.mjs';

export const GRADES = ['small', 'standard', 'large'];

/** 从 proposal.md 文本取分级；proposalText 为 null 表示文件不存在。 */
export function gradeOf(proposalText) {
  if (proposalText === null || proposalText === undefined) {
    return { grade: null, error: '缺少 proposal.md' };
  }
  const { data, issues } = parseFrontmatter(proposalText);
  if (data === null) {
    return { grade: null, error: issues[0]?.message ?? '缺少 frontmatter' };
  }
  const grade = String(data.grade ?? '').trim();
  if (!grade) return { grade: null, error: `缺 grade（必须是 ${GRADES.join(' / ')}）` };
  if (!GRADES.includes(grade)) {
    return { grade: null, error: `grade 非法「${grade}」，必须是 ${GRADES.join(' / ')}` };
  }
  return { grade, error: null };
}

/** 按分级检查产物；返回错误消息数组。 */
export function checkChangeArtifacts(grade, files) {
  const errors = [];

  if (!files.tasks || files.tasks.trim() === '') {
    errors.push('缺少 tasks.md 或为空');
  }
  if (grade !== 'small' && files.specs.length === 0) {
    errors.push(`${grade} 必须有 specs/**/spec.md`);
  }
  if (grade === 'large') {
    if (!files.design) {
      errors.push('large 必须有 design.md');
    } else if (files.design.trim().split(/\r?\n/).length < 10) {
      errors.push('design.md 过短（< 10 行），疑似占位');
    }
  }

  return errors;
}

/** 去掉豁免项后的在途 change 名。 */
export function selectActive(names, legacy) {
  return names.filter((name) => !legacy.includes(name));
}

/** 豁免清单里已经不在途的名字（需要删行）。 */
export function staleLegacy(legacy, inFlightNames) {
  return legacy.filter((name) => !inFlightNames.includes(name));
}

/** 从卡面文本里取出被引用的 change 名（只看 items/ 下的在途卡）。 */
export function referencedChanges(cardTexts) {
  const names = new Set();
  for (const text of cardTexts) {
    const { data } = parseFrontmatter(text);
    const change = data?.change;
    if (change) names.add(String(change).trim());
  }
  return names;
}

/** 把在途 change 分成「已挂卡（严格校验）」与「未挂卡（只警告）」。 */
export function splitByReference(names, referenced) {
  return {
    strict: names.filter((name) => referenced.has(name)),
    loose: names.filter((name) => !referenced.has(name)),
  };
}

// ── 文件系统接线 ────────────────────────────────────────────

function listDirs(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir).filter((entry) => statSync(join(dir, entry)).isDirectory());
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

function readText(file) {
  return existsSync(file) ? readFileSync(file, 'utf8') : null;
}

function readCards(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir)
    .filter((entry) => entry.endsWith('.md'))
    .map((entry) => readFileSync(join(dir, entry), 'utf8'));
}

function readLegacy(file) {
  const text = readText(file);
  if (text === null) return [];
  return text
    .replace(/^\uFEFF/, '')
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line !== '' && !line.startsWith('#'));
}

function main() {
  const changesDir = resolve('openspec/changes');
  const archiveDir = join(changesDir, 'archive');
  const legacy = readLegacy(resolve('openspec/flow-legacy.txt'));
  const errors = [];
  const warnings = [];

  if (!existsSync(changesDir)) {
    console.log('未找到 openspec/changes（该目录不进库），跳过 change 校验');
    return;
  }

  const inFlight = listDirs(changesDir).filter((name) => name !== 'archive');
  const archived = listDirs(archiveDir);
  const active = selectActive(inFlight, legacy);
  const referenced = referencedChanges(readCards(resolve('docs/tasks/items')));
  const { strict, loose } = splitByReference(active, referenced);

  for (const name of loose) {
    warnings.push({
      file: join(changesDir, name),
      message: '未挂任务卡，跳过分级产物校验（卡上填 change 后生效）',
    });
  }

  for (const name of strict) {
    const dir = join(changesDir, name);
    const proposal = readText(join(dir, 'proposal.md'));
    const { grade, error } = gradeOf(proposal);
    if (error) {
      errors.push({ file: join(dir, 'proposal.md'), message: error });
      continue;
    }
    const files = {
      tasks: readText(join(dir, 'tasks.md')),
      design: readText(join(dir, 'design.md')),
      specs: walkSpecs(join(dir, 'specs')),
    };
    for (const message of checkChangeArtifacts(grade, files)) {
      errors.push({ file: dir, message });
    }
  }

  for (const name of active.filter((name) => archived.includes(name))) {
    errors.push({ file: join(changesDir, name), message: '同时存在于 changes/ 与 changes/archive/' });
  }

  for (const name of staleLegacy(legacy, inFlight)) {
    errors.push({ file: resolve('openspec/flow-legacy.txt'), message: `豁免项已不在途：${name}` });
  }

  for (const { file, message } of warnings) console.warn(`警告 ${relative(file)}: ${message}`);
  for (const { file, message } of errors) console.error(`错误 ${relative(file)}: ${message}`);
  console.log(
    `change：${inFlight.length} 个在途（豁免 ${legacy.length} 个，严格 ${strict.length} 个），${errors.length} 个错误`,
  );

  if (errors.length > 0) process.exitCode = 1;
}

function relative(file) {
  return file.replace(`${resolve('.')}\\`, '').replace(`${resolve('.')}/`, '');
}

if (process.argv[1] && process.argv[1].endsWith('flow-check.mjs')) {
  main();
}
