#!/usr/bin/env node
// 结束正在运行的 agent-server，让桌面端下次启动时拉起刚构建的新二进制。
//
// 背景：desktop 只在握手协议不兼容时才替换 daemon；开发期协议版本不变，改了
// 服务端代码却继续复用旧进程，会出现「代码改了但报错照旧」。同时 Windows 上
// 旧进程会锁住 target 里的 exe，导致链接失败。所以 `cargo make tauri-dev` 在
// 构建前先跑这个脚本。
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
// 清理失败不阻断开发：最坏情况是仍复用旧 daemon，与改动前行为一致。
process.exit(0);
