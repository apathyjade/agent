// flow-check 的单元测试：change 分级、产物齐备、豁免清单。
// 运行：node --test scripts/flow-check.test.mjs

import test from 'node:test';
import assert from 'node:assert/strict';

import {
  GRADES,
  checkChangeArtifacts,
  gradeOf,
  referencedChanges,
  selectActive,
  splitByReference,
  staleLegacy,
} from './flow-check.mjs';

const ok = { tasks: '- [ ] 甲\n', design: null, specs: [] };
const design = ['# 设计', ...Array.from({ length: 12 }, (_, i) => `- 行 ${i}`)].join('\n');

test('gradeOf 识别合法分级', () => {
  assert.deepEqual(gradeOf('---\ngrade: small\n---\n'), { grade: 'small', error: null });
});

test('gradeOf 报缺 grade 与非法值', () => {
  assert.match(gradeOf('---\ntype: x\n---\n').error, /缺 grade/);
  assert.match(gradeOf('---\ngrade: tiny\n---\n').error, new RegExp(GRADES.join('|')));
});

test('gradeOf 报缺 frontmatter 与缺 proposal', () => {
  assert.match(gradeOf('# 无 frontmatter\n').error, /缺少 frontmatter/);
  assert.match(gradeOf(null).error, /缺少 proposal\.md/);
});

test('small 只要 tasks.md', () => {
  assert.deepEqual(checkChangeArtifacts('small', ok), []);
  assert.match(checkChangeArtifacts('small', { ...ok, tasks: '' }).join('\n'), /tasks\.md/);
});

test('standard 要 specs', () => {
  assert.match(checkChangeArtifacts('standard', ok).join('\n'), /specs/);
  assert.deepEqual(checkChangeArtifacts('standard', { ...ok, specs: ['## 需求\n'] }), []);
});

test('large 要 design.md 且不短于 10 行', () => {
  assert.match(checkChangeArtifacts('large', { ...ok, specs: ['x'] }).join('\n'), /design\.md/);
  assert.match(checkChangeArtifacts('large', { ...ok, specs: ['x'], design: '# 空壳\n' }).join('\n'), /过短/);
  assert.deepEqual(checkChangeArtifacts('large', { ...ok, specs: ['x'], design }), []);
});

test('豁免名不进在途集合，失效豁免单独报告', () => {
  assert.deepEqual(selectActive(['a', 'b'], ['b']), ['a']);
  assert.deepEqual(staleLegacy(['b', 'gone'], ['a', 'b']), ['gone']);
});

test('从卡面取出被引用的 change 名', () => {
  const names = referencedChanges([
    ['---', 'type: task', 'change: a', '---', ''].join('\n'),
    ['---', 'type: task', '---', ''].join('\n'),
    '# 无 frontmatter',
  ]);
  assert.deepEqual([...names], ['a']);
});

test('只有挂卡的 change 才严格校验', () => {
  const { strict, loose } = splitByReference(['a', 'b'], new Set(['b']));
  assert.deepEqual(strict, ['b']);
  assert.deepEqual(loose, ['a']);
});
