// 批量改写 Rust 源码中的 crate 路径前缀。
// 用法：
//   node scripts/rewrite-crate-paths.mjs "crate::error=crate::core::error" "crate::db=crate::core::db"
//   node scripts/rewrite-crate-paths.mjs --map "a=b,c=d" --roots crates/desktop/src,crates/desktop/tests
//
// 规则：把 `From` 按字面量转义后匹配，并要求其后面不是单词字符
// （等价于 PowerShell 版的 `(?![\w])`），避免 `crate::db` 命中 `crate::dbx`。
// 文件按 UTF-8 读写，BOM 与行尾（CRLF/LF）原样保留。

import { readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const DEFAULT_ROOTS = ['crates/desktop/src', 'crates/desktop/tests'];

function splitList(value) {
  if (!value) return [];
  return value
    .split(',')
    .map((s) => s.trim())
    .filter(Boolean);
}

function parseArgs(argv) {
  const maps = [];
  const roots = [...DEFAULT_ROOTS];

  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === '--map' || arg === '-m') {
      maps.push(...splitList(argv[++i]));
    } else if (arg === '--roots' || arg === '-r') {
      roots.length = 0;
      roots.push(...splitList(argv[++i]));
    } else if (arg.startsWith('--map=')) {
      maps.push(...splitList(arg.slice('--map='.length)));
    } else if (arg.startsWith('--roots=')) {
      roots.length = 0;
      roots.push(...splitList(arg.slice('--roots='.length)));
    } else {
      maps.push(...splitList(arg));
    }
  }

  const pairs = maps.map((entry) => {
    const at = entry.indexOf('=');
    if (at <= 0 || at === entry.length - 1) {
      throw new Error(`invalid mapping (expected From=To): ${entry}`);
    }
    return { from: entry.slice(0, at), to: entry.slice(at + 1) };
  });

  if (pairs.length === 0) throw new Error('no mapping given');
  if (roots.length === 0) throw new Error('no roots given');
  return { pairs, roots };
}

function escapeRegExp(text) {
  return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function collectRustFiles(dir, out = []) {
  let entries;
  try {
    entries = readdirSync(dir, { withFileTypes: true });
  } catch (err) {
    if (err.code === 'ENOENT') return out;
    throw err;
  }
  for (const entry of entries) {
    const full = join(dir, entry.name);
    if (entry.isDirectory()) collectRustFiles(full, out);
    else if (entry.isFile() && entry.name.endsWith('.rs')) out.push(full);
  }
  return out;
}

function main() {
  const { pairs, roots } = parseArgs(process.argv.slice(2));
  const patterns = pairs.map((p) => ({
    to: p.to,
    re: new RegExp(`${escapeRegExp(p.from)}(?![\\w])`, 'g'),
  }));

  let changed = 0;
  let scanned = 0;

  for (const root of roots) {
    for (const file of collectRustFiles(root)) {
      scanned++;
      const before = readFileSync(file, 'utf8');
      let after = before;
      for (const { re, to } of patterns) after = after.replace(re, to);
      if (after !== before) {
        if (!statSync(file).isFile()) continue;
        writeFileSync(file, after, 'utf8');
        changed++;
        console.log(`rewrote ${file}`);
      }
    }
  }

  console.log(`mappings: ${pairs.length}, files scanned: ${scanned}, files changed: ${changed}`);
}

try {
  main();
} catch (err) {
  console.error(err instanceof Error ? err.message : String(err));
  process.exit(1);
}
