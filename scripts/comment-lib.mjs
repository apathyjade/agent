import { createRequire } from 'node:module';
import { basename, extname, join } from 'node:path';
import { pathToFileURL } from 'node:url';

const TS_ENTRY = pathToFileURL(join(process.cwd(), 'crates', 'desktop', 'frontend', 'package.json'));
let cachedTs = null;

function loadTs() {
  if (!cachedTs) {
    const require = createRequire(TS_ENTRY.href);
    cachedTs = require('typescript');
  }
  return cachedTs;
}

function classifyRustLine(text, start, end) {
  const head = text.slice(start, Math.min(end, start + 3));
  if (head.startsWith('//!')) return 'module-doc';
  if (head.startsWith('///') && !head.startsWith('////')) return 'doc';
  return 'line';
}

function collectRust(text) {
  const ranges = [];
  const n = text.length;
  let i = 0;

  const isIdentChar = (ch) => ch !== undefined && /[A-Za-z0-9_]/.test(ch);

  while (i < n) {
    const c = text[i];
    const next = text[i + 1];

    if (c === '/' && next === '/') {
      const start = i;
      i += 2;
      while (i < n && text[i] !== '\n' && text[i] !== '\r') i += 1;
      ranges.push({ start, end: i, kind: classifyRustLine(text, start, i) });
      continue;
    }

    if (c === '/' && next === '*') {
      const start = i;
      i += 2;
      let depth = 1;
      while (i < n && depth > 0) {
        if (text[i] === '/' && text[i + 1] === '*') {
          depth += 1;
          i += 2;
        } else if (text[i] === '*' && text[i + 1] === '/') {
          depth -= 1;
          i += 2;
        } else {
          i += 1;
        }
      }
      ranges.push({ start, end: i, kind: 'block' });
      continue;
    }

    const prefixOk = !isIdentChar(text[i - 1]);
    if (prefixOk && (c === 'r' || ((c === 'b' || c === 'c') && next === 'r'))) {
      let j = i;
      if (c === 'b' || c === 'c') j += 1;
      if (text[j] === 'r') {
        let k = j + 1;
        while (text[k] === '#') k += 1;
        if (text[k] === '"') {
          const hashes = k - (j + 1);
          const close = `"${'#'.repeat(hashes)}`;
          const end = text.indexOf(close, k + 1);
          i = end < 0 ? n : end + close.length;
          continue;
        }
      }
    }

    if (c === '"' || ((c === 'b' || c === 'c') && next === '"')) {
      i = c === '"' ? i + 1 : i + 2;
      while (i < n) {
        if (text[i] === '\\') {
          i += 2;
          continue;
        }
        if (text[i] === '"') {
          i += 1;
          break;
        }
        i += 1;
      }
      continue;
    }

    if (c === "'") {
      const j = i + 1;
      if (text[j] === '\\') {
        let k = j + 1;
        if (text[k] === 'x') k += 3;
        else if (text[k] === 'u') {
          const close = text.indexOf('}', k);
          k = close < 0 ? k + 1 : close + 1;
        } else k += 1;
        if (text[k] === "'") {
          i = k + 1;
          continue;
        }
      } else if (j < n && text[j] !== "'" && text[j] !== '\n' && text[j] !== '\r') {
        const cp = text.codePointAt(j);
        const len = cp !== undefined && cp > 0xffff ? 2 : 1;
        if (text[j + len] === "'") {
          i = j + len + 1;
          continue;
        }
      }
      i += 1;
      continue;
    }

    i += 1;
  }

  return ranges;
}

function collectTsComments(file, text) {
  const ts = loadTs();
  let kind = ts.ScriptKind.TS;
  if (file.endsWith('.tsx')) kind = ts.ScriptKind.TSX;
  else if (/\.(js|mjs|cjs|jsx)$/.test(file)) kind = ts.ScriptKind.JSX;

  const sourceFile = ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true, kind);
  const found = new Map();

  const add = (commentRanges, commentKind) => {
    if (!commentRanges) return;
    for (const range of commentRanges) {
      if (range.pos === 0 && text.startsWith('#!')) continue;
      const key = `${range.pos}-${range.end}`;
      if (found.has(key)) continue;
      found.set(key, { start: range.pos, end: range.end, kind: commentKind, pos: range.pos });
    }
  };

  const visit = (node) => {
    add(ts.getLeadingCommentRanges(text, node.pos), 'line');
    add(ts.getTrailingCommentRanges(text, node.end), 'line');
    add(ts.getLeadingCommentRanges(text, node.getFullStart()), 'line');
    const children = node.getChildren(sourceFile);
    for (const child of children) visit(child);
  };

  visit(sourceFile);

  const ranges = [...found.values()].map((range) => {
    const slice = text.slice(range.start, range.end);
    let commentKind = range.kind;
    if (slice.startsWith('/*')) commentKind = 'block';
    return { start: range.start, end: range.end, kind: commentKind };
  });

  return { ts, sourceFile, ranges };
}

function collectTs(text, file) {
  return collectTsComments(file, text).ranges;
}

function collectCss(text) {
  const ranges = [];
  const n = text.length;
  let i = 0;
  while (i < n) {
    const c = text[i];
    if (c === '"' || c === "'") {
      const quote = c;
      i += 1;
      while (i < n) {
        if (text[i] === '\\') {
          i += 2;
          continue;
        }
        if (text[i] === quote) {
          i += 1;
          break;
        }
        i += 1;
      }
      continue;
    }
    if (c === '/' && text[i + 1] === '*') {
      const start = i;
      i += 2;
      while (i < n && !(text[i] === '*' && text[i + 1] === '/')) i += 1;
      if (i < n) i += 2;
      ranges.push({ start, end: i, kind: 'block' });
      continue;
    }
    i += 1;
  }
  return ranges;
}

function collectToml(text) {
  const ranges = [];
  const n = text.length;
  let i = 0;
  while (i < n) {
    const c = text[i];
    if (text.startsWith('"""', i) || text.startsWith("'''", i)) {
      const delim = text.slice(i, i + 3);
      i += 3;
      while (i < n) {
        if (delim === '"""' && text[i] === '\\') {
          i += 2;
          continue;
        }
        if (text.startsWith(delim, i)) {
          i += 3;
          break;
        }
        i += 1;
      }
      continue;
    }
    if (c === '"' || c === "'") {
      const quote = c;
      i += 1;
      while (i < n) {
        if (quote === '"' && text[i] === '\\') {
          i += 2;
          continue;
        }
        if (text[i] === quote) {
          i += 1;
          break;
        }
        if (text[i] === '\n' || text[i] === '\r') break;
        i += 1;
      }
      continue;
    }
    if (c === '#') {
      const start = i;
      while (i < n && text[i] !== '\n' && text[i] !== '\r') i += 1;
      ranges.push({ start, end: i, kind: 'hash' });
      continue;
    }
    i += 1;
  }
  return ranges;
}

function collectYaml(text) {
  const ranges = [];
  const lines = text.split(/\r?\n/);
  let offset = 0;
  let blockIndent = null;

  for (const line of lines) {
    const lineStart = offset;
    const lineEnd = offset + line.length;
    offset = lineEnd + (text[lineEnd] === '\r' ? 2 : 1);
    if (blockIndent !== null) {
      if (line.trim() === '') continue;
      const indent = line.length - line.trimStart().length;
      if (indent > blockIndent) continue;
      blockIndent = null;
    }

    let quote = null;
    let i = 0;
    while (i < line.length) {
      const c = line[i];
      if (quote === "'") {
        if (c === "'" && line[i + 1] === "'") i += 2;
        else if (c === "'") {
          quote = null;
          i += 1;
        } else i += 1;
        continue;
      }
      if (quote === '"') {
        if (c === '\\') i += 2;
        else if (c === '"') {
          quote = null;
          i += 1;
        } else i += 1;
        continue;
      }
      if (c === '"' || c === "'") {
        quote = c;
        i += 1;
        continue;
      }
      if (c === '#') {
        const prev = i === 0 ? ' ' : line[i - 1];
        if (i === 0 || /\s/.test(prev)) {
          ranges.push({ start: lineStart + i, end: lineEnd, kind: 'hash' });
          break;
        }
      }
      i += 1;
    }

    const withoutComment = line.replace(/\s+#.*$/, '');
    if (/:\s*[|>][+-]?\d*\s*$/.test(withoutComment)) {
      blockIndent = line.length - line.trimStart().length;
    }
  }
  return ranges;
}

function collectJsonc(text) {
  const ranges = [];
  const n = text.length;
  let i = 0;
  while (i < n) {
    const c = text[i];
    if (c === '"') {
      i += 1;
      while (i < n) {
        if (text[i] === '\\') {
          i += 2;
          continue;
        }
        if (text[i] === '"') {
          i += 1;
          break;
        }
        i += 1;
      }
      continue;
    }
    if (c === '/' && text[i + 1] === '/') {
      const start = i;
      i += 2;
      while (i < n && text[i] !== '\n' && text[i] !== '\r') i += 1;
      ranges.push({ start, end: i, kind: 'line' });
      continue;
    }
    if (c === '/' && text[i + 1] === '*') {
      const start = i;
      i += 2;
      while (i < n && !(text[i] === '*' && text[i + 1] === '/')) i += 1;
      if (i < n) i += 2;
      ranges.push({ start, end: i, kind: 'block' });
      continue;
    }
    i += 1;
  }
  return ranges;
}

function collectGitignore(text) {
  const ranges = [];
  const re = /\r?\n/g;
  let last = 0;
  let match;
  const lines = [];
  while ((match = re.exec(text)) !== null) {
    lines.push({ start: last, text: text.slice(last, match.index) });
    last = match.index + match[0].length;
  }
  if (last < text.length) lines.push({ start: last, text: text.slice(last) });
  for (const line of lines) {
    const hash = line.text.indexOf('#');
    if (hash >= 0 && line.text.slice(0, hash).trim() === '') {
      ranges.push({ start: line.start + hash, end: line.start + line.text.length, kind: 'hash' });
    }
  }
  return ranges;
}

export function collectComments(file, text) {
  const normalized = file.split('\\').join('/');
  const name = basename(normalized);
  const ext = extname(normalized).toLowerCase();

  if (name === '.gitignore') return collectGitignore(text);
  if (ext === '.rs') return collectRust(text);
  if (['.ts', '.tsx', '.js', '.mjs', '.cjs', '.jsx'].includes(ext)) {
    return collectTs(text, normalized);
  }
  if (ext === '.css') return collectCss(text);
  if (ext === '.toml') return collectToml(text);
  if (ext === '.yml' || ext === '.yaml') return collectYaml(text);
  if (ext === '.json' && /(^|\/)\.vscode\//.test(normalized)) return collectJsonc(text);
  return [];
}

function mergeRanges(ranges) {
  const sorted = [...ranges].sort((a, b) => a.start - b.start || b.end - a.end);
  const merged = [];
  for (const range of sorted) {
    const last = merged[merged.length - 1];
    if (last && range.start <= last.end) {
      if (range.end > last.end) {
        last.end = range.end;
        if (range.kind === 'jsx-container') last.kind = 'jsx-container';
      }
      continue;
    }
    merged.push({ ...range });
  }
  return merged;
}

function collectJsxContainers(file, text, commentRanges) {
  const normalized = file.split('\\').join('/');
  const ext = extname(normalized).toLowerCase();
  if (!['.ts', '.tsx', '.js', '.mjs', '.cjs', '.jsx'].includes(ext)) return [];
  const ts = loadTs();
  let kind = ts.ScriptKind.TS;
  if (normalized.endsWith('.tsx')) kind = ts.ScriptKind.TSX;
  else if (/\.(js|mjs|cjs|jsx)$/.test(normalized)) kind = ts.ScriptKind.JSX;
  const sourceFile = ts.createSourceFile(normalized, text, ts.ScriptTarget.Latest, true, kind);
  const containers = [];
  const visit = (node) => {
    if (ts.isJsxExpression(node) && !node.expression) {
      const start = node.getStart(sourceFile);
      const end = node.getEnd();
      const hasComment = commentRanges.some((range) => range.start >= start && range.end <= end);
      if (hasComment) containers.push({ start, end, kind: 'jsx-container' });
    }
    for (const child of node.getChildren(sourceFile)) visit(child);
  };
  visit(sourceFile);
  return containers;
}

export function getRemovalRanges(file, text) {
  const comments = collectComments(file, text);
  const containers = collectJsxContainers(file, text, comments);
  return mergeRanges([...comments, ...containers]);
}

function lineEntries(text) {
  const entries = [];
  const re = /\r?\n/g;
  let last = 0;
  let match;
  while ((match = re.exec(text)) !== null) {
    entries.push({ start: last, end: match.index, text: text.slice(last, match.index) });
    last = match.index + match[0].length;
  }
  if (last < text.length || entries.length === 0) {
    entries.push({ start: last, end: text.length, text: text.slice(last) });
  }
  return entries;
}

export function stripComments(file, text) {
  const ranges = getRemovalRanges(file, text);
  if (ranges.length === 0) return text;

  const eol = text.includes('\r\n') ? '\r\n' : '\n';
  const trailingEol = /\r?\n$/.test(text);
  const lines = lineEntries(text);
  const output = [];

  for (const line of lines) {
    const hits = ranges.filter((range) => range.start < line.end && range.end > line.start);
    if (hits.length === 0) {
      const trimmed = line.text.replace(/[ \t]+$/, '');
      if (trimmed === '') {
        if (output.length > 0 && output[output.length - 1] !== '') output.push('');
      } else {
        output.push(trimmed);
      }
      continue;
    }

    const segments = [];
    let cursor = line.start;
    for (const range of hits) {
      const start = Math.max(range.start, line.start);
      const end = Math.min(range.end, line.end);
      if (start > cursor) segments.push(text.slice(cursor, start));
      const before = text[start - 1];
      const after = text[end];
      if (
        range.kind === 'block' &&
        start > line.start &&
        end < line.end &&
        /[A-Za-z0-9_$]/.test(before ?? '') &&
        /[A-Za-z0-9_$]/.test(after ?? '')
      ) {
        segments.push(' ');
      }
      cursor = Math.max(cursor, end);
    }
    if (cursor < line.end) segments.push(text.slice(cursor, line.end));
    const nextLine = segments.join('').replace(/[ \t]+$/, '');
    if (nextLine.trim() === '') continue;
    output.push(nextLine);
  }

  while (output.length > 0 && output[0] === '') output.shift();
  while (output.length > 0 && output[output.length - 1] === '') output.pop();

  const joined = output.join(eol);
  return trailingEol ? joined + eol : joined;
}
