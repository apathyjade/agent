import test from 'node:test';
import assert from 'node:assert/strict';

import { collectComments, getRemovalRanges, stripComments } from './comment-lib.mjs';

const kinds = (file, text) => collectComments(file, text).map((range) => range.kind);

test('rust: detects line, doc, module doc and nested block comments', () => {
  const text = [
    '//! module docs',
    '/// item docs',
    'fn main() {',
    '    // line comment',
    '    let x = 1; /* outer /* nested */ end */',
    '}',
    '',
  ].join('\n');
  assert.deepEqual(kinds('sample.rs', text), [
    'module-doc',
    'doc',
    'line',
    'block',
  ]);
});

test('rust: ignores comment markers inside strings, raw strings, chars and lifetimes', () => {
  const text = [
    "const A: &str = \"// not comment /* nope */\";",
    "const B: &str = r#\"// raw /* not */ \"#;",
    "const C: &str = r##\"line\"##;",
    "fn f<'a>(x: &'a str) -> char { '/' }",
    "const D: &str = \"http://example.com/a#b\";",
  ].join('\n');
  assert.deepEqual(kinds('sample.rs', text), []);
  assert.equal(stripComments('sample.rs', text), text);
});

test('typescript: detects comments but preserves strings, templates and regexes', () => {
  const text = [
    '#!/usr/bin/env node',
    '/** jsdoc */',
    'const url = "https://example.com/a//b";',
    'const tpl = `// not /* comment */ ${"/* still */"}`;',
    'const re = /https?:\\/\\/[^/]+\\/\\/x/;',
    '// real line comment',
    'const n = 1 / 2; /* real block */',
    '',
  ].join('\n');
  const ranges = collectComments('sample.ts', text);
  assert.equal(ranges.length, 3);
  assert.ok(!ranges.some((r) => text.slice(r.start, r.start + 2) === '#!'));
});

test('tsx: detects JSX comment and removal range drops the whole container', () => {
  const text = 'export const A = () => (\n  <div>\n    {/* header */}\n    <span>ok</span>\n  </div>\n);\n';
  assert.deepEqual(kinds('sample.tsx', text), ['block']);
  const ranges = getRemovalRanges('sample.tsx', text);
  assert.equal(ranges.length, 1);
  assert.equal(text.slice(ranges[0].start, ranges[0].end), '{/* header */}');
  const stripped = stripComments('sample.tsx', text);
  assert.ok(!stripped.includes('header'));
  assert.ok(!stripped.includes('{}'));
  assert.ok(stripped.includes('<span>ok</span>'));
});

test('typescript: keeps jsx text apostrophes and shebang intact', () => {
  const text = '#!/usr/bin/env node\nconst A = () => <p>Don\'t panic</p>;\nconst B = 1 / 2;\n';
  assert.deepEqual(kinds('sample.tsx', text), []);
  assert.equal(stripComments('sample.tsx', text), text);
});

test('css: removes block comments but not comment markers in strings', () => {
  const text = '.a { content: "/* x */"; }\n/* real */\n.b { color: red; }\n';
  assert.deepEqual(kinds('sample.css', text), ['block']);
  const stripped = stripComments('sample.css', text);
  assert.ok(stripped.includes('"/* x */"'));
  assert.ok(!stripped.includes('real'));
});

test('toml: removes hash comments but not inside strings or multiline strings', () => {
  const text = [
    '# top comment',
    'url = "https://example.com/#frag"',
    'literal = \'\'\'# not comment\'\'\'',
    'basic = """# not comment"""',
    'flag = true # trailing',
  ].join('\n');
  assert.equal(collectComments('sample.toml', text).length, 2);
  const stripped = stripComments('sample.toml', text);
  assert.ok(!stripped.includes('top comment'));
  assert.ok(!stripped.includes('trailing'));
  assert.ok(stripped.includes('https://example.com/#frag'));
  assert.ok(stripped.includes("'''# not comment'''"));
  assert.ok(stripped.includes('"""# not comment"""'));
});

test('yaml: removes hash comments only at line start or after whitespace', () => {
  const text = [
    '# optional comment',
    'name: value # trailing comment',
    'url: https://example.com/x#anchor',
    'quoted: "# not comment"',
  ].join('\n');
  const ranges = collectComments('sample.yml', text);
  assert.equal(ranges.length, 2);
  assert.ok(stripComments('sample.yml', text).includes('https://example.com/x#anchor'));
});

test('jsonc: removes line and block comments but preserves strings', () => {
  const text = [
    '{',
    '  // line',
    '  "url": "https://example.com//a",',
    '  /* block */ "n": 1',
    '}',
  ].join('\n');
  assert.equal(collectComments('.vscode/tasks.json', text).length, 2);
  const stripped = stripComments('.vscode/tasks.json', text);
  assert.ok(!stripped.includes('line'));
  assert.ok(!stripped.includes('block'));
  assert.ok(stripped.includes('https://example.com//a'));
});

test('gitignore: removes full-line comments only', () => {
  const text = '# Rust\ntarget/\n\n# Node\n**/node_modules\n';
  assert.equal(collectComments('.gitignore', text).length, 2);
  const stripped = stripComments('.gitignore', text);
  assert.equal(stripped.trim(), 'target/\n\n**/node_modules');
});
