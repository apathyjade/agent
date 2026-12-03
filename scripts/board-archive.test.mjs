// board-archive 的单元测试：挑选已完成任务、月份归属、归档改写。
// 运行：node --test scripts/board-archive.test.mjs

import test from 'node:test';
import assert from 'node:assert/strict';

import { readTaskFile } from './board-check.mjs';
import { selectArchivable, archiveMonthOf, markArchived } from './board-archive.mjs';

function mk(lines, file = 'docs/tasks/items/a.md') {
  return readTaskFile(file, ['---', ...lines, '---', '# 卡面', ''].join('\n'));
}

test('只挑 status=已完成 的任务', () => {
  const items = [
    mk(['type: task', 'status: 已完成', 'req: "[[prd/x]]"'], 'a.md'),
    mk(['type: task', 'status: 进行中', 'req: "[[prd/x]]"'], 'b.md'),
    mk(['type: task', 'status: 待验收', 'req: "[[prd/x]]"'], 'c.md'),
  ];
  assert.deepEqual(
    selectArchivable(items).map((item) => item.file),
    ['a.md'],
  );
});

test('归档月份优先取 completed', () => {
  assert.equal(archiveMonthOf(mk(['completed: 2026-11-30']), '2026-12'), '2026-11');
});

test('没有 completed 时用当月', () => {
  assert.equal(archiveMonthOf(mk(['status: 已完成']), '2026-12'), '2026-12');
});

test('归档把 status 改为已归档并补 completed', () => {
  const text = ['---', 'type: task', 'status: 已完成', 'req: "[[prd/x]]"', '---', '# 卡'].join('\n');
  const result = markArchived(text, '2026-12-04');
  assert.equal(result.changed, true);
  assert.match(result.text, /status: 已归档/);
  assert.match(result.text, /completed: 2026-12-04/);
});

test('已有 completed 时归档不覆盖日期', () => {
  const text = ['---', 'status: 已完成', 'completed: 2026-11-30', '---', ''].join('\n');
  const result = markArchived(text, '2026-12-04');
  assert.match(result.text, /completed: 2026-11-30/);
});
