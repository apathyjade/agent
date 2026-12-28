import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative, resolve, sep } from 'node:path';

const ROOT = resolve(import.meta.dirname, '..');
const SCAN_ROOT = join(ROOT, 'crates');
const PROMPT_DIR = join('crates', 'core', 'src', 'prompts');
const ALLOW_FILES = new Set([normalize(join('crates', 'features', 'src', 'persona', 'seeds.rs'))]);

const MARKERS = [
  '"You are',
  '"You must',
  '"You should',
  '"You will ',
  '你是一个',
  '[Task protocol:',
];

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

function isTestPath(rel) {
  const parts = rel.split(sep);
  return parts.includes('tests');
}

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
