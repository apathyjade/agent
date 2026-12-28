import { spawnSync } from 'node:child_process';
import { existsSync, readdirSync, statSync } from 'node:fs';
import { join, resolve } from 'node:path';

const CRATE_MANIFEST = join('crates', 'desktop', 'Cargo.toml');
const TEST_MANIFEST = join('crates', 'desktop', 'tests.manifest');

function run(command, args) {
  const result = spawnSync(command, args, { stdio: 'inherit' });
  if (result.error) throw result.error;
  return result.status ?? 1;
}

function findDepsDir() {
  const result = spawnSync('cargo', ['metadata', '--no-deps', '--format-version', '1', '--manifest-path', CRATE_MANIFEST], {
    encoding: 'utf8',
  });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(result.stderr || 'cargo metadata failed');
  const target = JSON.parse(result.stdout).target_directory;
  return join(target, 'debug', 'deps');
}

function findTestExe(depsDir) {
  if (!existsSync(depsDir)) return null;
  const exes = readdirSync(depsDir)
    .filter((name) => /^agent_lib-.*\.exe$/.test(name))
    .map((name) => resolve(join(depsDir, name)))
    .filter((file) => statSync(file).isFile())
    .map((file) => ({ file, mtime: statSync(file).mtimeMs }))
    .sort((a, b) => b.mtime - a.mtime);
  return exes.length > 0 ? exes[0].file : null;
}

function findMt() {
  const base = 'C:\\Program Files (x86)\\Windows Kits\\10\\bin';
  if (!existsSync(base)) return null;
  const candidates = readdirSync(base)
    .map((version) => join(base, version, 'x64', 'mt.exe'))
    .filter((file) => existsSync(file))
    .sort((a, b) => b.localeCompare(a));
  return candidates.length > 0 ? candidates[0] : null;
}

let status = run('cargo', ['test', '--manifest-path', CRATE_MANIFEST, '--lib', '--no-run']);
if (status !== 0) process.exit(status);

const exe = findTestExe(findDepsDir());
if (!exe) {
  console.error('agent_lib test executable not found');
  process.exit(1);
}

const mt = findMt();
if (!mt) {
  console.error('mt.exe not found (install the Windows SDK)');
  process.exit(1);
}

status = run(mt, ['-nologo', '-manifest', TEST_MANIFEST, `-outputresource:${exe};#1`]);
if (status !== 0) process.exit(status);

process.exit(run(exe, process.argv.slice(2)));
