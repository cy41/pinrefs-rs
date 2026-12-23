'use strict';

// 用独立 npm 缓存与回环地址验证按包名安装。只提供本机平台的真实压缩包。
const assert = require('node:assert/strict');
const { execFile, execFileSync } = require('node:child_process');
const { createHash } = require('node:crypto');
const { mkdtempSync, readFileSync, rmSync } = require('node:fs');
const { createServer } = require('node:http');
const { tmpdir } = require('node:os');
const { join } = require('node:path');
const { promisify } = require('node:util');
const { executableName, npmCommand, packageName, registryName, registryOutput, tarball } = require('./stage-npm.cjs');
const { name, version, optionalDependencies } = require('../package.json');

async function check() {
  const windows = process.platform === 'win32';
  execFileSync(process.execPath, [join(__dirname, 'stage-npm.cjs'), '--registry']);
  const prefix = mkdtempSync(join(tmpdir(), 'pinrefs-sandbox-'));
  const binaries = new Map();
  const metadata = new Map();
  const fetched = new Set();
  const server = createServer((req, res) => {
    const path = req.url.split('?')[0].slice(1);
    if (req.method === 'GET' && binaries.has(path)) {
      fetched.add(path);
      res.setHeader('content-type', 'application/octet-stream');
      res.end(binaries.get(path));
    } else if (req.method === 'GET' && metadata.has(path)) {
      res.setHeader('content-type', 'application/json');
      res.end(JSON.stringify(metadata.get(path)));
    } else {
      res.writeHead(404).end();
    }
  });
  try {
    await new Promise((resolve, reject) => server.once('error', reject).listen(0, '127.0.0.1', resolve));
    const registry = 'http://127.0.0.1:' + server.address().port + '/';
    for (const key of [name, ...Object.keys(optionalDependencies)]) {
      const id = registryName(key);
      const [, os, cpu] = key.split('-');
      const path = tarball(id);
      let pkg = { name: id, version, os: [os], cpu: [cpu] };
      const dist = { tarball: registry + path };
      if (key === name || key === packageName()) {
        const file = join(registryOutput, path);
        const bytes = readFileSync(file);
        binaries.set(path, bytes);
        dist.integrity = 'sha512-' + createHash('sha512').update(bytes).digest('base64');
        pkg = JSON.parse(execFileSync('tar', ['-xOf', file, 'package/package.json'], { encoding: 'utf8' }));
        assert.equal(pkg.name, id);
        if (key === name) {
          assert.equal(pkg.optionalDependencies['pinrefs-win32-x64'], `npm:pinrefs-windows-x64@${version}`);
        } else {
          assert.deepEqual(pkg.os, [os]);
          assert.deepEqual(pkg.cpu, [cpu]);
        }
      }
      metadata.set(id, { name: id, 'dist-tags': { latest: version }, versions: { [version]: { ...pkg, dist } } });
    }
    const env = {
      PATH: process.env.PATH, HOME: prefix, USERPROFILE: prefix, NO_PROXY: '127.0.0.1',
      npm_config_cache: join(prefix, 'cache'),
      ...(windows ? {
        SystemRoot: process.env.SystemRoot, TEMP: prefix, TMP: prefix, APPDATA: prefix,
        LOCALAPPDATA: prefix, ComSpec: process.env.ComSpec, PATHEXT: process.env.PATHEXT,
      } : {}),
      npm_config_userconfig: join(prefix, 'npmrc'), npm_config_update_notifier: 'false',
    };
    const run = (bin, args) => promisify(execFile)(bin, args, { cwd: prefix, env, timeout: 30000 });
    await run(...npmCommand(['install', '-g', name, '--prefix', prefix, '--registry', registry,
      '--no-audit', '--no-fund', '--ignore-scripts', '--fetch-retries=0']));
    assert.deepEqual(fetched, new Set([tarball(name), tarball(registryName(packageName()))]));
    const installed = join(windows ? prefix : join(prefix, 'lib'), 'node_modules', name);
    const native = join(installed, 'node_modules', packageName(), 'bin', executableName());
    assert.ok(readFileSync(native).equals(readFileSync(join(__dirname, '..', 'target', 'release', executableName()))));
    const { stdout } = windows
      ? await run(process.env.ComSpec, ['/d', '/c', 'pinrefs.cmd --version'])
      : await run(join(prefix, 'bin', name), ['--version']);
    assert.equal(stdout.trim(), name + ' ' + version);
    console.log('Registry install passed. Downloaded', [...fetched].join(' + '));
  } finally {
    server.close();
    rmSync(prefix, { recursive: true, force: true });
  }
}

check().catch((error) => {
  console.error(error.message);
  process.exitCode = 1;
});
