// board-check 的单元测试：frontmatter 解析、任务校验、进度回写。
// 运行：node --test scripts/board-check.test.mjs

import test from 'node:test';
import assert from 'node:assert/strict';

import {
  parseFrontmatter,
  readTaskFile,
  setFrontmatterField,
  validateTasks,
  syncProgress,
} from './board-check.mjs';

// ── 夹具 ────────────────────────────────────────────────────

function mk(lines, file = 'docs/tasks/items/a.md') {
  return readTaskFile(file, ['---', ...lines, '---', '# 卡面', ''].join('\n'));
}

function io(overrides = {}) {
  return {
    reqExists: () => true,
    changeExists: () => true,
    archivedChange: () => false,
    archivedItem: () => false,
    reqStatus: () => 'approved',
    tasksOf: () => '- [x] 甲\n- [x] 乙\n',
    verifyCommit: () => true,
    ...overrides,
  };
}

function errorsOf(items, stub = io()) {
  return validateTasks(items, stub).errors.map((e) => e.message).join('\n');
}

function warningsOf(items, stub = io()) {
  return validateTasks(items, stub).warnings.map((e) => e.message).join('\n');
}

const valid = (extra = []) =>
  mk(['type: task', 'status: 待办', 'req: "[[prd/x]]"', ...extra]);

// ── parseFrontmatter ───────────────────────────────────────

test('解析标量、引号与内联数组', () => {
  const { data, issues } = parseFrontmatter(
    ['---', 'type: task', 'req: "[[prd/x]]"', 'dep: [a#1, b#2]', 'id: c#3', '---', ''].join('\n'),
  );
  assert.deepEqual(issues, []);
  assert.equal(data.type, 'task');
  assert.equal(data.req, '[[prd/x]]');
  assert.deepEqual(data.dep, ['a#1', 'b#2']);
  assert.equal(data.id, 'c#3');
});

test('缺少 frontmatter 报错', () => {
  assert.match(parseFrontmatter('# 只有正文').issues[0].message, /缺少 frontmatter/);
});

test('frontmatter 未闭合报错', () => {
  assert.match(parseFrontmatter('---\ntype: task\n').issues[0].message, /未闭合/);
});

test('不支持的写法（块数组）报错', () => {
  const { issues } = parseFrontmatter(['---', 'dep:', '  - a#1', '---', ''].join('\n'));
  assert.match(issues.map((i) => i.message).join('\n'), /无法解析/);
});

// ── validateTasks：必填与类型 ───────────────────────────────

test('合法任务无错误', () => {
  assert.deepEqual(validateTasks([valid()], io()).errors, []);
});

test('type 不是 task 报错', () => {
  assert.match(errorsOf([mk(['status: 待办', 'req: "[[prd/x]]"'])]), /type/);
});

test('status 非法报错', () => {
  assert.match(errorsOf([mk(['type: task', 'status: 搁置', 'req: "[[prd/x]]"'])]), /status/);
});

test('缺 req 报错', () => {
  assert.match(errorsOf([mk(['type: task', 'status: 待办'])]), /缺少 req/);
});

test('req 无法解析时报错', () => {
  const stub = io({ reqExists: () => false });
  assert.match(errorsOf([valid()], stub), /req 无法解析/);
});

test('progress 不是 n/m 时报错', () => {
  assert.match(errorsOf([valid(['progress: 三比七'])]), /progress/);
});

test('completed 格式错误报错', () => {
  assert.match(errorsOf([valid(['completed: 2026/12/04'])]), /completed/);
});

// ── validateTasks：change 与 id ─────────────────────────────

test('change 既不存在也未归档时报错', () => {
  const stub = io({ changeExists: () => false });
  assert.match(errorsOf([valid(['change: nope'])], stub), /change 不存在/);
});

test('change 已归档时不报错', () => {
  const stub = io({ changeExists: () => false, archivedChange: (name) => name === 'old' });
  assert.deepEqual(validateTasks([valid(['change: old'])], stub).errors, []);
});

test('id 重复报错', () => {
  const items = [valid(['id: x#1']), valid(['id: x#1'])];
  assert.match(errorsOf(items), /id 重复/);
});

test('已完成但缺 completed 时给出警告', () => {
  const items = [valid(['status: 已完成', 'verified: 0123abc'])];
  assert.deepEqual(validateTasks(items, io()).errors, []);
  assert.match(warningsOf(items), /completed/);
});

// ── validateTasks：依赖 ─────────────────────────────────────

test('dep 指向不存在的 id 报错', () => {
  assert.match(errorsOf([valid(['dep: [x#9]'])]), /dep 指向不存在/);
});

test('dep 指向未完成的任务时给出警告', () => {
  const items = [
    valid(['id: x#1']),
    mk(['type: task', 'status: 进行中', 'req: "[[prd/x]]"', 'change: c', 'dep: [x#1]']),
  ];
  assert.deepEqual(validateTasks(items, io()).errors, []);
  assert.match(warningsOf(items), /尚未完成/);
});

test('dep 指向已完成的任务时不警告', () => {
  const items = [
    valid(['id: x#1', 'status: 已完成', 'verified: 0123abc', 'completed: 2026-12-01']),
    mk(['type: task', 'status: 待办', 'req: "[[prd/x]]"', 'dep: [x#1]']),
  ];
  assert.deepEqual(validateTasks(items, io()).warnings, []);
});

test('dep 指向已归档任务时不报错也不警告', () => {
  const stub = io({ archivedItem: (id) => id === 'x#1' });
  const items = [valid(['dep: [x#1]'])];
  assert.deepEqual(validateTasks(items, stub).errors, []);
  assert.deepEqual(validateTasks(items, stub).warnings, []);
});

// ── setFrontmatterField ──��─────────────────────────────────

test('改写已有字段并保持其余行不变', () => {
  const text = ['---', 'type: task', 'progress: 0/3', '---', '# 卡'].join('\n');
  const result = setFrontmatterField(text, 'progress', '2/3');
  assert.equal(result.changed, true);
  assert.match(result.text, /progress: 2\/3/);
  assert.match(result.text, /type: task/);
});

test('字段不存在时插入到 frontmatter 末尾', () => {
  const text = ['---', 'type: task', '---', '# 卡'].join('\n');
  const result = setFrontmatterField(text, 'progress', '1/4');
  assert.equal(result.changed, true);
  assert.equal(result.text.split('\n')[2], 'progress: 1/4');
});

test('值未变化时报告未改动（幂等）', () => {
  const text = ['---', 'progress: 1/4', '---', ''].join('\n');
  assert.equal(setFrontmatterField(text, 'progress', '1/4').changed, false);
});

// ── syncProgress ───────────────────────────────────────────

test('按 tasks.md 勾选数回写 progress', () => {
  const text = ['---', 'change: b5', '---', ''].join('\n');
  const tasks = '- [x] 一\n- [x] 二\n- [x] 三\n- [ ] 四\n';
  const result = syncProgress(text, tasks);
  assert.equal(result.changed, true);
  assert.match(result.text, /progress: 3\/4/);
});

test('tasks.md 没有可数任务时不动进度', () => {
  const text = ['---', 'progress: 2/5', '---', ''].join('\n');
  const result = syncProgress(text, '# 空\n');
  assert.equal(result.changed, false);
  assert.match(result.text, /progress: 2\/5/);
});

// ── 阶段门：卡面状态规则（B1–B4）────────────────────────────

test('进行中缺 change 报错', () => {
  assert.match(errorsOf([mk(['type: task', 'status: 进行中', 'req: "[[prd/x]]"'])]), /必须填 change/);
});

test('待验收缺 verified 报错', () => {
  assert.match(
    errorsOf([mk(['type: task', 'status: 待验收', 'req: "[[prd/x]]"', 'change: c'])]),
    /必须填 verified/,
  );
});

test('verified 必须是 7–40 位十六进制', () => {
  assert.match(
    errorsOf([mk(['type: task', 'status: 已完成', 'req: "[[prd/x]]"', 'verified: abc'])]),
    /7–40 位十六进制/,
  );
});

test('PRD 未 approved 时挂卡报错', () => {
  const stub = io({ reqStatus: () => 'draft' });
  assert.match(
    errorsOf([mk(['type: task', 'status: 待办', 'req: "[[prd/x]]"'])], stub),
    /PRD 状态必须是 approved/,
  );
});

test('待验收要求关联 change 的 tasks.md 全勾', () => {
  const card = mk([
    'type: task',
    'status: 待验收',
    'req: "[[prd/x]]"',
    'change: c',
    'verified: 0123abc',
  ]);
  assert.match(errorsOf([card], io({ tasksOf: () => '- [x] 甲\n- [ ] 乙\n' })), /还有 1 项未勾/);
  assert.equal(errorsOf([card], io({ tasksOf: () => '- [x] 甲\n- [x] 乙\n' })), '');
  assert.match(errorsOf([card], io({ tasksOf: () => '没有复选框\n' })), /没有可勾项/);
});

test('verified 指向不存在的提交报错', () => {
  const card = mk(['type: task', 'status: 已完成', 'req: "[[prd/x]]"', 'verified: 0123abc']);
  assert.match(errorsOf([card], io({ verifyCommit: () => false })), /提交不存在/);
  assert.equal(errorsOf([card], io()), '');
});
