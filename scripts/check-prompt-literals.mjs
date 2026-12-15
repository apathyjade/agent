// 提示词字面量守卫：禁止在代码里硬编码发往模型的提示词正文。
// 用法：node scripts/check-prompt-literals.mjs
//
// 规则：crates/**/*.rs 中出现提示词开头标记即报错，除非命中白名单：
//  - crates/core/src/prompts/builtin/**：提示词正文的唯一去处；
//  - 集成测试目录（crates/*/tests/**）与 `#[cfg(test)]` 之后的代码；
//  - crates/features/src/persona/seeds.rs：写进数据库的人格种子数据，不是发往模型的系统提示模板。
//
// 退出码：有违规时为 1。

import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative, resolve, sep } from 'node:path';

const ROOT = resolve(import.meta.dirname, '..');
const SCAN_ROOT = join(ROOT, 'crates');
const PROMPT_DIR = join('crates', 'core', 'src', 'prompts');
const ALLOW_FILES = new Set([normalize(join('crates', 'features', 'src', 'persona', 'seeds.rs'))]);

// 提示词开头标记：命中即视为「把系统提示写进了代码」。
const MARKERS = [
  '"You are',
  '"You must',
  '"You should',
  '"You will ',
  '你是一个',
  '[Task protocol:',
];

// 覆盖写入的目标标识：这类字符串是元数据，不是提示词正文。
const IGNORE_SUFFIXES = ['// prompt-literal-ok'];

function normalize(path) {
  return path.split(/[\\/]/).join(sep);
}

function walk(dir, out = []) {
  for (const entry of readdirSync(dir)) {
    const path = join(dir, entry);
    if (statSync(path).isDirectory()) {
      if (entry === 'target' || entry === 'node_modules') continue;
      walk(path, out);
    } else if (entry.endsWith('.rs')) {
      out.push(path);
    }
  }
  return out;
}

/** 测试文件里允许出现提示词样例。 */
function isTestPath(rel) {
  const parts = rel.split(sep);
  return parts.includes('tests');
}

/** `#[cfg(test)]` 之后的代码是测试夹具，不再扫描。 */
function codeLines(source) {
  const lines = source.split(/\r?\n/);
  const cut = lines.findIndex((line) => /^\s*#\[cfg\(test\)\]/.test(line));
  return cut === -1 ? lines : lines.slice(0, cut);
}

const violations = [];

for (const file of walk(SCAN_ROOT)) {
  const rel = normalize(relative(ROOT, file));
  if (rel.startsWith(PROMPT_DIR) || ALLOW_FILES.has(rel) || isTestPath(rel)) continue;

  const lines = codeLines(readFileSync(file, 'utf8'));
  lines.forEach((line, index) => {
    if (IGNORE_SUFFIXES.some((suffix) => line.includes(suffix))) return;
    const marker = MARKERS.find((needle) => line.includes(needle));
    if (!marker) return;
    violations.push(`${rel}:${index + 1}: 硬编码提示词（命中 ${marker}）`);
  });
}

if (violations.length === 0) {
  console.log('prompt-literals: ok');
  process.exit(0);
}

console.error('prompt-literals: 发现硬编码提示词，请迁到 crates/core/src/prompts/builtin/：');
for (const line of violations) {
  console.error(`  ${line}`);
}
process.exit(1);
