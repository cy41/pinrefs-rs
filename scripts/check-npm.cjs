'use strict';

const assert = require('node:assert/strict');
const { spawn, spawnSync } = require('node:child_process');
const { mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } = require('node:fs');
const { tmpdir } = require('node:os');
const { join } = require('node:path');
const manifest = require('../package.json');
const { executableName, npm, output, packageName, tarball } = require('./stage-npm.cjs');

const windows = process.platform === 'win32';

function runCli(directory, args, input) {
  const options = { cwd: directory, encoding: 'utf8', input, timeout: 10_000 };
  const result = windows
    // 固定的测试参数由 cmd 传给 npm 生成的 Windows 命令入口。
    ? spawnSync(process.env.ComSpec ?? 'cmd.exe', [
      '/d', '/c', `node_modules\\.bin\\pinrefs.cmd ${args.map((arg) => `"${arg}"`).join(' ')}`,
    ], { ...options, windowsVerbatimArguments: true })
    : spawnSync(join(directory, 'node_modules', '.bin', 'pinrefs'), args, options);
  if (result.error) throw result.error;
  return result;
}

function exit(result, expected) {
  assert.equal(result.status, expected, `退出码异常\n${result.stdout}${result.stderr}`);
  return result;
}

function checkReadme(directory) {
  const readme = readFileSync(join(directory, 'node_modules', manifest.name, 'README.md'), 'utf8');
  const repo = manifest.repository.replace(/^github:/, '');
  const raw = `https://raw.githubusercontent.com/${repo}/main/`;
  const blob = `https://github.com/${repo}/blob/main/`;
  // 可点击的图片需要两个不同的地址。图片读原文件，点击则打开文档或保留页内锚点。
  assert.ok(readme.includes(`](${raw}docs/badges/skills.svg)](${blob}docs/skills.md)`));
  assert.ok(readme.includes(`](${raw}docs/badges/platforms.svg)](#native-downloads)`));
  assert.ok(readme.includes(`](${raw}docs/badges/license.svg)](${blob}LICENSE)`));
}

function checkCommands(directory) {
  const help = exit(runCli(directory, ['--help']), 0);
  assert.match(help.stdout, /Usage: pinrefs/);
  assert.equal(help.stderr, '');
  assert.equal(exit(runCli(directory, ['--version']), 0).stdout.trim(), `pinrefs ${manifest.version}`);

  const error = exit(runCli(directory, ['list', '不存在', '--json']), 2);
  assert.equal(error.stdout, '');
  assert.match(JSON.parse(error.stderr).error, /The gallery directory does not exist/);

  const stdin = exit(runCli(directory, ['save', '-', '--json'], '{'), 2);
  assert.equal(stdin.stdout, '');
  assert.match(JSON.parse(stdin.stderr).error, /The input is not valid JSON/);

  const preview = exit(runCli(directory, ['skill', 'install', 'codex', 'claude-code', '--dry-run', '--json']), 0);
  assert.equal(JSON.parse(preview.stdout).installations.length, 2);
  const installed = exit(runCli(directory, ['skill', 'install', 'codex', 'claude-code', '--json']), 0);
  assert.equal(JSON.parse(installed.stdout).installations.length, 2);
  for (const app of ['.agents', '.claude']) {
    const skill = ['skills', 'pinterest-research', 'SKILL.md'];
    assert.deepEqual(readFileSync(join(directory, app, ...skill)), readFileSync(join(directory, 'node_modules', 'pinrefs', ...skill)));
  }

  const gallery = '图集 带空格';
  const galleryDir = join(directory, gallery);
  mkdirSync(galleryDir);
  const id = 'e1_AfqPShy-Pin_0';
  const fixture = {
    schema: 'pinrefs/1', title: gallery,
    items: [{ id, src: 'https://i.pinimg.com/originals/de/ad/be/abc.png', width: 1, height: 2 }],
  };
  const manifestPath = join(galleryDir, 'manifest.json');
  writeFileSync(manifestPath, JSON.stringify(fixture));
  const pending = exit(runCli(directory, ['list', gallery, '--json']), 5);
  assert.equal(pending.stderr, '');
  const body = JSON.parse(pending.stdout);
  assert.equal(body.title, gallery);
  assert.deepEqual(body.pending, [1]);
  assert.equal(body.items[0].id, id);

  // list 只检查清单字段，已登记的图片不必在安装测试中真实下载。
  const sha256 = 'a'.repeat(64);
  Object.assign(fixture.items[0], { file: `images/${sha256}.png`, sha256, bytes: 123 });
  writeFileSync(manifestPath, JSON.stringify(fixture));
  const listed = exit(runCli(directory, ['list', gallery, '--json']), 0);
  assert.equal(listed.stderr, '');
  assert.equal(JSON.parse(listed.stdout).count, 1);
}

function checkMissingAndMismatched(directory, native) {
  const moved = `${native}.moved`;
  renameSync(native, moved);
  try {
    const missing = exit(runCli(directory, ['--help']), 1);
    assert.match(missing.stderr, /--include=optional/);
  } finally {
    renameSync(moved, native);
  }

  const path = join(native, 'package.json');
  const original = readFileSync(path, 'utf8');
  writeFileSync(path, JSON.stringify({ ...JSON.parse(original), version: '0.0.0' }));
  try {
    const mismatched = exit(runCli(directory, ['--help']), 1);
    assert.match(mismatched.stderr, /Version mismatch.*0\.0\.0/);
  } finally {
    writeFileSync(path, original);
  }
}

async function checkSignals(directory, native) {
  if (windows) return;
  // 把临时安装的二进制换成一个会确认收到 SIGTERM 的夹具。
  const executable = join(native, 'bin', executableName());
  rmSync(executable);
  writeFileSync(executable, `#!/usr/bin/env node
if (process.argv.includes('code')) process.once('SIGTERM', () => process.exit(42));
process.stdout.write('ready');
setTimeout(() => process.exit(43), 5000);
`, { mode: 0o755 });

  const result = (mode) => new Promise((resolve, reject) => {
    const child = spawn(join(directory, 'node_modules', '.bin', 'pinrefs'), [mode], {
      cwd: directory, stdio: ['ignore', 'pipe', 'inherit'],
    });
    child.once('error', reject);
    child.once('exit', (code, signal) => resolve({ code, signal }));
    child.stdout.once('data', () => child.kill('SIGTERM'));
  });
  assert.deepEqual(await result('code'), { code: 42, signal: null });
  assert.deepEqual(await result('signal'), { code: null, signal: 'SIGTERM' });
}

async function check() {
  const temp = mkdtempSync(join(tmpdir(), 'pinrefs-npm-check-'));
  try {
    const directory = join(temp, '安装 测试');
    mkdirSync(directory);
    const name = packageName();
    npm(['install', '--offline', '--ignore-scripts', '--include=optional', '--no-audit', '--no-fund',
      '--no-save', '--no-package-lock', '--cache', join(temp, 'cache'),
      join(output, tarball(manifest.name)), join(output, tarball(name))], { cwd: directory });

    checkReadme(directory);
    checkCommands(directory);
    const native = join(directory, 'node_modules', name);
    checkMissingAndMismatched(directory, native);
    await checkSignals(directory, native);
    console.log(`Offline npm installation passed for ${name}@${manifest.version}`);
  } finally {
    rmSync(temp, { recursive: true, force: true });
  }
}

check().catch((error) => {
  console.error(`npm installation test failed. ${error.message}`);
  process.exitCode = 1;
});
