// board-archive 的单元测试：已完成卡片搬出看板并追加到归档。
// 运行：node --test scripts/board-archive.test.mjs

import test from 'node:test';
import assert from 'node:assert/strict';

import { splitCompleted, mergeArchive } from './board-archive.mjs';

const COLUMNS = `
## 待办
- [ ] 待做 — [req](../prd/x.md)
## 进行中
## 待验收
## 已完成（本周）
- [x] 做完了 — [req](../prd/x.md) — id:x#1 — change:b5 — 7/7
`;

test('无已勾选卡片时看板不变', () => {
  const text = COLUMNS.replace('- [x] 做完了', '- [ ] 做完了');
  const result = splitCompleted(text, '2026-12-04');
  assert.deepEqual(result.archivedLines, []);
  assert.equal(result.board, text);
});

test('已勾选卡片从看板移除并进入归档行', () => {
  const result = splitCompleted(COLUMNS, '2026-12-04');
  assert.equal(result.board.includes('做完了'), false);
  assert.equal(result.archivedLines.length, 1);
  assert.match(result.archivedLines[0], /^- \[x\] 做完了 — \[req\]\(..\/prd\/x\.md\)/);
});

test('未勾选的卡片留在看板', () => {
  const result = splitCompleted(COLUMNS, '2026-12-04');
  assert.equal(result.board.includes('待做'), true);
});

test('归档行保留 id / change，进度改为冻结写法', () => {
  const [line] = splitCompleted(COLUMNS, '2026-12-04').archivedLines;
  assert.match(line, /id:x#1/);
  assert.match(line, /change:b5 \(7\/7\)/);
  assert.match(line, /归档 2026-12-04/);
});

test('归档文件不存在时写入月份标题', () => {
  const merged = mergeArchive('', ['- [x] 甲 — [req](../prd/x.md)'], '2026-12');
  assert.match(merged, /^# 任务归档 2026-12/);
  assert.match(merged, /- \[x\] 甲/);
});

test('归档文件已有内容时追加且不重复标题', () => {
  const existing = '# 任务归档 2026-12\n\n- [x] 旧卡 — [req](../prd/y.md)\n';
  const merged = mergeArchive(existing, ['- [x] 新卡 — [req](../prd/x.md)'], '2026-12');
  assert.equal((merged.match(/# 任务归档/g) ?? []).length, 1);
  assert.equal(merged.indexOf('旧卡') < merged.indexOf('新卡'), true);
});
