// change-archive 的单元测试：归档前校验（产物齐备 + tasks.md 全勾）。
// 运行：node --test scripts/change-archive.test.mjs

import test from 'node:test';
import assert from 'node:assert/strict';

import { archiveTarget, checkArchivable } from './change-archive.mjs';

const files = (extra = {}) => ({ tasks: '- [x] 甲\n', design: null, specs: [], ...extra });
const design = ['# 设计', ...Array.from({ length: 12 }, (_, i) => `- 行 ${i}`)].join('\n');

test('archiveTarget 指向 archive 子目录', () => {
  assert.equal(archiveTarget('foo'), 'openspec/changes/archive/foo');
});

test('未勾完的 tasks.md 拒绝归档', () => {
  assert.match(checkArchivable('small', files({ tasks: '- [x] 甲\n- [ ] 乙\n' })).join('\n'), /未勾/);
});

test('没有可勾项的 tasks.md 拒绝归档', () => {
  assert.match(checkArchivable('small', files({ tasks: '纯文字\n' })).join('\n'), /可勾项/);
});

test('产物不齐拒绝归档', () => {
  const errors = checkArchivable('large', files()).join('\n');
  assert.match(errors, /specs/);
  assert.match(errors, /design\.md/);
});

test('产物齐且全勾才通过', () => {
  assert.deepEqual(checkArchivable('large', files({ specs: ['x'], design })), []);
  assert.deepEqual(checkArchivable('small', files()), []);
});
