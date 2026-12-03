// board-check 的单元测试：解析、校验、进度回写。
// 运行：node --test scripts/board-check.test.mjs

import test from 'node:test';
import assert from 'node:assert/strict';

import { parseBoard, validateBoard, syncProgress } from './board-check.mjs';

// ── 测试夹具 ────────────────────────────────────────────────

function board(...sections) {
  return ['# 任务看板', ''].concat(sections).join('\n');
}

function section(name, ...cards) {
  return [`## ${name}`, ...cards, ''].join('\n');
}

function io(overrides = {}) {
  return {
    linkExists: () => true,
    changeExists: () => true,
    archivedChange: () => false,
    archivedItem: () => false,
    ...overrides,
  };
}

function errors(text, stub = io()) {
  return validateBoard(parseBoard(text), stub).errors;
}

function warnings(text, stub = io()) {
  return validateBoard(parseBoard(text), stub).warnings;
}

const ALL_COLUMNS = (cards = {}) =>
  board(
    section('待办', ...(cards.todo ?? [])),
    section('进行中', ...(cards.doing ?? [])),
    section('待验收', ...(cards.review ?? [])),
    section('已完成（本周）', ...(cards.done ?? [])),
  );

// ── parseBoard ──────────────────────────────────────────────

test('解析四个固定列与卡片字段', () => {
  const text = ALL_COLUMNS({
    todo: ['- [ ] 写索引脚本 — [req](../prd/x.md) — id:x#1 — dep:y#2 — 0/3'],
  });
  const parsed = parseBoard(text);

  assert.deepEqual(
    parsed.columns.map((c) => c.name),
    ['待办', '进行中', '待验收', '已完成（本周）'],
  );

  const card = parsed.columns[0].cards[0];
  assert.equal(card.title, '写索引脚本');
  assert.equal(card.req, '../prd/x.md');
  assert.equal(card.id, 'x#1');
  assert.deepEqual(card.deps, ['y#2']);
  assert.equal(card.progress, '0/3');
  assert.equal(card.checked, false);
});

test('空看板（只有标题与列）解析出零张卡', () => {
  const parsed = parseBoard(ALL_COLUMNS());
  assert.equal(parsed.columns.reduce((n, c) => n + c.cards.length, 0), 0);
  assert.deepEqual(validateBoard(parsed, io()).errors, []);
});

test('缩进的卡片被标记为子项', () => {
  const parsed = parseBoard(ALL_COLUMNS({ todo: ['  - [ ] 子任务 — [req](../prd/x.md)'] }));
  assert.equal(parsed.columns[0].cards[0].indent, true);
});

// ── validateBoard：列与勾选 ─────────────────────────────────

test('缺少某个列时报错', () => {
  const text = board(section('待办'), section('进行中'), section('待验收'));
  assert.match(errors(text)[0].message, /缺少列/);
});

test('出现未知列时报错', () => {
  const text = ALL_COLUMNS() + section('归档');
  assert.match(errors(text).map((e) => e.message).join('\n'), /未知列/);
});

test('子项缩进的卡片报错（看板只允许一级）', () => {
  const text = ALL_COLUMNS({ todo: ['  - [ ] 子任务 — [req](../prd/x.md)'] });
  assert.match(errors(text).map((e) => e.message).join('\n'), /子项/);
});

test('非「已完成」列出现 - [x] 报错', () => {
  const text = ALL_COLUMNS({ doing: ['- [x] 做完了 — [req](../prd/x.md)'] });
  assert.match(errors(text).map((e) => e.message).join('\n'), /已完成/);
});

test('「已完成」列的卡片必须勾选', () => {
  const text = ALL_COLUMNS({ done: ['- [ ] 没勾 — [req](../prd/x.md)'] });
  assert.match(errors(text).map((e) => e.message).join('\n'), /未勾选/);
});

// ── validateBoard：字段与链接 ───────────────────────────────

test('缺 req 链接报错', () => {
  const text = ALL_COLUMNS({ todo: ['- [ ] 没有需求 — id:x#1'] });
  assert.match(errors(text).map((e) => e.message).join('\n'), /req/);
});

test('req 链接带锚点时只校验文件部分', () => {
  const text = ALL_COLUMNS({ todo: ['- [ ] 带锚点 — [req](../prd/x.md#验收)'] });
  let seen = null;
  const stub = io({ linkExists: (p) => ((seen = p), true) });
  assert.deepEqual(validateBoard(parseBoard(text), stub).errors, []);
  assert.equal(seen, '../prd/x.md');
});

test('req 链接目标不存在时报错', () => {
  const text = ALL_COLUMNS({ todo: ['- [ ] 断链 — [req](../prd/missing.md)'] });
  const stub = io({ linkExists: () => false });
  assert.match(errors(text, stub).map((e) => e.message).join('\n'), /不存在/);
});

test('重复的 id 报错', () => {
  const text = ALL_COLUMNS({
    todo: ['- [ ] 甲 — [req](../prd/x.md) — id:x#1'],
    doing: ['- [ ] 乙 — [req](../prd/x.md) — id:x#1'],
  });
  assert.match(errors(text).map((e) => e.message).join('\n'), /重复/);
});

// ── validateBoard：依赖 ─────────────────────────────────────

test('dep 指向不存在的 id 报错', () => {
  const text = ALL_COLUMNS({ todo: ['- [ ] 甲 — [req](../prd/x.md) — dep:x#9'] });
  assert.match(errors(text).map((e) => e.message).join('\n'), /dep/);
});

test('dep 指向未完成的卡时给出警告', () => {
  const text = ALL_COLUMNS({
    todo: ['- [ ] 甲 — [req](../prd/x.md) — id:x#1'],
    doing: ['- [ ] 乙 — [req](../prd/x.md) — dep:x#1'],
  });
  assert.deepEqual(errors(text), []);
  assert.match(warnings(text)[0].message, /尚未完成/);
});

test('dep 指向已归档的卡时不报错也不警告', () => {
  const text = ALL_COLUMNS({ doing: ['- [ ] 乙 — [req](../prd/x.md) — dep:x#1'] });
  const stub = io({ archivedItem: (id) => id === 'x#1' });
  assert.deepEqual(validateBoard(parseBoard(text), stub).errors, []);
  assert.deepEqual(validateBoard(parseBoard(text), stub).warnings, []);
});

// ── validateBoard：change ──────────────────────────────────

test('change 既未创建也未归档时报错', () => {
  const text = ALL_COLUMNS({ doing: ['- [ ] 甲 — [req](../prd/x.md) — change:nope — 0/0'] });
  const stub = io({ changeExists: () => false, archivedChange: () => false });
  assert.match(errors(text, stub).map((e) => e.message).join('\n'), /change/);
});

test('change 已归档时允许保留冻结进度', () => {
  const text = ALL_COLUMNS({ doing: ['- [ ] 甲 — [req](../prd/x.md) — change:old — 7/7'] });
  const stub = io({ changeExists: () => false, archivedChange: () => true });
  assert.deepEqual(validateBoard(parseBoard(text), stub).errors, []);
});

// ── syncProgress ───────────────────────────────────────────

test('按 tasks.md 勾选数回写进度', () => {
  const text = ALL_COLUMNS({ doing: ['- [ ] 甲 — [req](../prd/x.md) — change:b5 — 0/0'] });
  const tasks = '- [x] 一\n- [x] 二\n- [x] 三\n- [ ] 四\n- [ ] 五\n- [ ] 六\n- [ ] 七\n';
  const result = syncProgress(text, () => tasks);

  assert.equal(result.changed, true);
  assert.match(result.text, /change:b5 — 3\/7/);
});

test('进度已正确时不改动文本（幂等）', () => {
  const text = ALL_COLUMNS({ doing: ['- [ ] 甲 — [req](../prd/x.md) — change:b5 — 1/2'] });
  const result = syncProgress(text, () => '- [x] 一\n- [ ] 二\n');
  assert.equal(result.changed, false);
  assert.equal(result.text, text);
});

test('tasks.md 不存在时保留原进度，不清零', () => {
  const text = ALL_COLUMNS({ doing: ['- [ ] 甲 — [req](../prd/x.md) — change:b5 — 4/9'] });
  const result = syncProgress(text, () => null);
  assert.equal(result.changed, false);
  assert.match(result.text, /4\/9/);
});
