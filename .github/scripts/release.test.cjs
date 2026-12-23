'use strict';

const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const { tmpdir } = require('node:os');
const { join } = require('node:path');
const { plan, prepare, checkRegistry } = require('./release.cjs');

const manual = { GITHUB_REPOSITORY: 'cy41/pinrefs-rs', GITHUB_EVENT_NAME: 'workflow_dispatch', GITHUB_REF: 'refs/heads/main' };
const push = { ...manual, GITHUB_EVENT_NAME: 'push', GITHUB_REF: 'refs/tags/v1.2.3' };

test('only matching tags select latest, empty manual runs never publish', () => {
  assert.deepEqual(plan(push, '1.2.3'), { version: '1.2.3', channel: 'latest' });
  assert.deepEqual(plan(manual, '1.2.3'), { version: '1.2.3', channel: 'dry-run' });
  assert.throws(() => plan(push, '1.2.4'));
  assert.throws(() => plan({ ...push, GITHUB_REPOSITORY: 'fork/pinrefs-rs' }, '1.2.3'));
  assert.throws(() => plan({ ...manual, GITHUB_REF: 'refs/heads/branch' }, '1.2.3'));
  assert.throws(() => plan({ ...manual, GITHUB_EVENT_NAME: 'pull_request' }, '1.2.3'));
});

test('only a newer, well-formed release candidate can target next', () => {
  const candidate = version => plan({ ...manual, CANDIDATE: version }, '1.2.9');
  assert.deepEqual(candidate('1.2.10-rc.0'), { version: '1.2.10-rc.0', channel: 'next' });
  for (const invalid of ['1.2.9-rc.0', '1.2.1-rc.9', '1.2.10', 'v1.2.10-rc.0',
    '1.2.10-rc.01', '2.0.0-rc.0\nchannel=latest', '2.0.0-rc.0; echo', '2.0.0-rc.0\n']) {
    assert.throws(() => candidate(invalid));
  }
});

test('only pinrefs versions change in a candidate build', t => {
  const root = fs.mkdtempSync(join(tmpdir(), 'pinrefs-release-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const manifest = require('../../package.json');
  const stable = '1.2.3';
  const version = '1.2.4-rc.0';
  const deps = Object.fromEntries(Object.keys(manifest.optionalDependencies).map(k => [k, stable]));
  const pkg = { name: 'pinrefs', version: stable, optionalDependencies: deps };
  const crate = 'name = "pinrefs"\nversion = "1.2.3"';
  const other = 'name = "other"\nversion = "1.2.3"';
  fs.writeFileSync(join(root, 'package.json'), JSON.stringify(pkg));
  fs.writeFileSync(join(root, 'Cargo.toml'), crate);
  fs.writeFileSync(join(root, 'Cargo.lock'), other + '\n' + crate);
  prepare(stable, root);
  assert.throws(() => prepare('1.2.4', root));
  prepare(version, root);
  const result = JSON.parse(fs.readFileSync(join(root, 'package.json')));
  assert.equal(result.version, version);
  assert.deepEqual(Object.values(result.optionalDependencies), Array(5).fill(version));
  assert.equal(fs.readFileSync(join(root, 'Cargo.lock'), 'utf8'), other + '\n' + crate.replace(stable, version));
  assert.equal(fs.readFileSync(join(root, 'Cargo.toml'), 'utf8'), crate.replace(stable, version));
});

test('a retry skips only the identical tarball with its expected dist-tag', () => {
  const item = { name: 'pinrefs', version: '1.2.4-rc.0', integrity: 'sha512-example' };
  const registry = { 'dist-tags': { latest: '1.2.3' }, versions: {} };
  assert.equal(checkRegistry(item, registry, 'next'), false);
  registry.versions[item.version] = { dist: { integrity: item.integrity } };
  assert.throws(() => checkRegistry(item, registry, 'next'));
  registry['dist-tags'].next = item.version;
  assert.equal(checkRegistry(item, registry, 'next'), true);
  assert.throws(() => checkRegistry({ ...item, integrity: 'different' }, registry, 'next'));
  assert.throws(() => checkRegistry({ ...item, version: '1.1.0' }, registry, 'latest'));
  registry['dist-tags'].latest = '1.2.4';
  assert.throws(() => checkRegistry(item, registry, 'next'));
});

test('next cannot be moved backward or take over an unrelated channel', () => {
  const registry = { 'dist-tags': { latest: '1.2.3', next: '1.2.4-rc.3' }, versions: {} };
  const item = { name: 'pinrefs', version: '1.2.4-rc.2' };
  assert.throws(() => checkRegistry(item, registry, 'next'));
  item.version = '1.2.4-rc.10';
  assert.equal(checkRegistry(item, registry, 'next'), false);
  registry['dist-tags'].next = '1.2.4-beta.1';
  assert.throws(() => checkRegistry(item, registry, 'next'));
});
