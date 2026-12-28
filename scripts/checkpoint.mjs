#!/usr/bin/env node

import { execSync } from 'child_process';

function run(cmd) {
  return execSync(cmd, { encoding: 'utf8', stdio: 'pipe' });
}

function log(msg, color = '') {
  const colors = { green: '\x1B[32m', cyan: '\x1B[36m', yellow: '\x1B[33m', red: '\x1B[31m', gray: '\x1B[90m' };
  console.log(`${colors[color] || ''}${msg}\x1B[0m`);
}

const args = process.argv.slice(2);
let type = 'checkpoint';
let allowEmpty = false;
let description = '';

for (let i = 0; i < args.length; i++) {
  if (args[i] === '--type' && i + 1 < args.length) {
    type = args[++i];
  } else if (args[i] === '--allow-empty') {
    allowEmpty = true;
  } else {
    description = args[i];
  }
}

const validTypes = ['checkpoint', 'wip', 'feat', 'fix', 'refactor', 'chore', 'docs'];
if (!validTypes.includes(type)) {
  console.error(`ERROR: Invalid type "${type}". Valid: ${validTypes.join(', ')}`);
  process.exit(1);
}

if (!description) {
  console.error('Usage: node scripts/checkpoint.mjs [--type <type>] [--allow-empty] <description>');
  process.exit(1);
}

const status = run('git status --porcelain');
const hasChanges = status.trim().length > 0;
const subject = `${type}: ${description}`;

if (!hasChanges && !allowEmpty) {
  log('✔ Worktree clean, nothing to checkpoint.', 'green');
  process.exit(0);
}

try {
  const safeSubject = subject.replace(/"/g, '\\"');
  if (hasChanges) {
    run('git add -A');
    log('✔ Staged all changes.', 'cyan');
    run(`git commit --no-verify -m "${safeSubject}"`);
  } else {
    run(`git commit --no-verify --allow-empty -m "${safeSubject}"`);
  }
  const shortHash = run('git rev-parse --short HEAD').trim();
  log(`✔ Checkpoint committed: ${shortHash}`, 'green');
  log(`  ${shortHash} ${subject}`, 'gray');
} catch (e) {
  log(`✖ Commit failed: ${e.stderr || e.message}`, 'red');
  process.exit(1);
}
