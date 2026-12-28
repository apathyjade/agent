#!/usr/bin/env node
import { spawnSync } from 'node:child_process';

const NAME = 'agent-server.exe';

if (process.platform !== 'win32') {
  process.exit(0);
}

const running = spawnSync('tasklist', ['/FI', `IMAGENAME eq ${NAME}`, '/NH'], {
  encoding: 'utf8',
});
if (!running.stdout || !running.stdout.toLowerCase().includes(NAME)) {
  console.log(`[reset-daemon] ${NAME} 未运行，跳过`);
  process.exit(0);
}

const killed = spawnSync('taskkill', ['/IM', NAME, '/T', '/F'], { encoding: 'utf8' });
if (killed.status === 0) {
  console.log(`[reset-daemon] 已结束旧的 ${NAME}`);
} else {
  console.warn(`[reset-daemon] 结束失败：${(killed.stderr || killed.stdout || '').trim()}`);
}
process.exit(0);
