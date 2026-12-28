import { readdirSync, readFileSync, statSync } from 'node:fs';
import { basename, extname, join, relative } from 'node:path';

import { collectComments } from './comment-lib.mjs';

const ROOT = process.cwd();
const SKIP_DIRS = new Set([
  '.git',
  'node_modules',
  'target',
  'dist',
  'gen',
  'docs',
  'openspec',
  '.superpowers',
  '.omo',
  '.opencode',
  'log',
  '.playwright-cli',
]);
const CODE_EXTS = new Set([
  '.rs',
  '.ts',
  '.tsx',
  '.js',
  '.mjs',
  '.cjs',
  '.jsx',
  '.css',
  '.toml',
  '.yml',
  '.yaml',
]);

function isTarget(file) {
  const name = basename(file);
  if (name === '.gitignore') return true;
  const ext = extname(file).toLowerCase();
  const normalized = file.split('\\').join('/');
  if (ext === '.json') return normalized.includes('/.vscode/');
  return CODE_EXTS.has(ext);
}

function walk(dir, out = []) {
  for (const entry of readdirSync(dir)) {
    if (SKIP_DIRS.has(entry)) continue;
    const full = join(dir, entry);
    if (statSync(full).isDirectory()) walk(full, out);
    else if (isTarget(full)) out.push(full);
  }
  return out;
}

function lineOf(text, index) {
  let line = 1;
  for (let i = 0; i < index; i += 1) {
    if (text[i] === '\n') line += 1;
  }
  return line;
}

const files = walk(ROOT).sort();
const offenders = [];

for (const file of files) {
  const text = readFileSync(file, 'utf8');
  const ranges = collectComments(file, text);
  for (const range of ranges) {
    const startLine = lineOf(text, range.start);
    const snippet = text.slice(range.start, range.end).split(/\r?\n/)[0].trim().slice(0, 120);
    offenders.push({
      file: relative(ROOT, file).split('\\').join('/'),
      line: startLine,
      snippet,
    });
  }
}

if (offenders.length === 0) {
  console.log(`OK — ${files.length} 个文件中未发现代码注释。`);
  process.exit(0);
}

console.log(`发现 ${offenders.length} 处代码注释（${files.length} 个文件已扫描）：\n`);
for (const offender of offenders) {
  console.log(`${offender.file}:${offender.line}  ${offender.snippet}`);
}
process.exit(1);
