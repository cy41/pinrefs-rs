'use strict';

const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const { createHash } = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');
const { setTimeout: sleep } = require('node:timers/promises');
const manifest = require('../../package.json');

const registry = 'https://registry.npmjs.org/';
const repository = 'cy41/pinrefs-rs';
const stable = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;
const candidate = /^(.+)-rc\.(0|[1-9]\d*)$/;
const platforms = ['darwin-arm64', 'darwin-x64', 'linux-arm64', 'linux-x64', 'win32-x64'];

function compare(a, b) {
  assert.ok(stable.test(a) && stable.test(b), 'Expected stable versions');
  const right = b.split('.').map(BigInt);
  for (const [index, item] of a.split('.').entries()) {
    const diff = BigInt(item) - right[index];
    if (diff) return diff > 0n ? 1 : -1;
  }
  return 0;
}

function plan(env, current) {
  assert.equal(env.GITHUB_REPOSITORY, repository);
  assert.ok(stable.test(current), 'The source version must be stable');
  if (env.GITHUB_EVENT_NAME === 'push') {
    assert.equal(env.GITHUB_REF, 'refs/tags/v' + current, 'Tag must match package.json');
    return { version: current, channel: 'latest' };
  }
  assert.equal(env.GITHUB_EVENT_NAME, 'workflow_dispatch');
  assert.equal(env.GITHUB_REF, 'refs/heads/main');
  if (!env.CANDIDATE) return { version: current, channel: 'dry-run' };
  const match = candidate.exec(env.CANDIDATE);
  assert.ok(match && compare(match[1], current) > 0, 'Use a newer X.Y.Z-rc.N');
  return { version: env.CANDIDATE, channel: 'next' };
}

// Only the disposable build checkout gets a release candidate version.
function prepare(version, cwd) {
  const read = file => fs.readFileSync(path.join(cwd, file), 'utf8');
  const write = (file, data) => fs.writeFileSync(path.join(cwd, file), data);
  const pkg = JSON.parse(read('package.json'));
  const old = pkg.version;
  assert.equal(pkg.name, 'pinrefs');
  assert.ok(stable.test(old));
  const match = candidate.exec(version);
  assert.ok(version === old || (match && compare(match[1], old) > 0));
  assert.deepEqual(pkg.optionalDependencies, Object.fromEntries(platforms.map(id => ['pinrefs-' + id, old])));
  const entry = v => 'name = "pinrefs"\nversion = "' + v + '"';
  for (const file of ['Cargo.toml', 'Cargo.lock']) {
    const source = read(file);
    assert.equal(source.split(entry(old)).length, 2, 'Mismatched pinrefs version in ' + file);
    if (version !== old) write(file, source.replace(entry(old), entry(version)));
  }
  if (version !== old) {
    pkg.version = version;
    for (const id of Object.keys(pkg.optionalDependencies)) pkg.optionalDependencies[id] = version;
    write('package.json', JSON.stringify(pkg, null, 2) + '\n');
  }
}

function tar(file, member) {
  return execFileSync('tar', ['-xOzf', file, 'package/' + member], { maxBuffer: 64 * 1024 * 1024 });
}

function inspect(file, name, version) {
  const pkg = JSON.parse(tar(file, 'package.json'));
  assert.equal(pkg.name, name);
  assert.equal(pkg.version, version);
  assert.equal(pkg.repository, 'github:' + repository);
  assert.equal(pkg.publishConfig, undefined);
  const integrity = 'sha512-' + createHash('sha512').update(fs.readFileSync(file)).digest('base64');
  return { file, name, version, pkg, integrity };
}

function artifacts(version) {
  const { npmReadme, registryName } = require('../../scripts/stage-npm.cjs');
  const packages = [];
  const deps = {};
  for (const id of platforms) {
    const [os, cpu] = id.split('-');
    const tool = os === 'win32' ? 'bin/pinrefs.exe' : 'bin/pinrefs';
    const key = 'pinrefs-' + id;
    const name = registryName(key);
    assert.equal(name, os === 'win32' ? 'pinrefs-windows-x64' : key);
    deps[key] = name === key ? version : 'npm:' + name + '@' + version;
    const native = inspect('artifacts/' + key + '/npm-registry/' + name + '-' + version + '.tgz', name, version);
    assert.deepEqual(native.pkg.os, [os]);
    assert.deepEqual(native.pkg.cpu, [cpu]);
    const offline = 'artifacts/' + key + '/npm/' + key + '-' + version + '.tgz';
    assert.ok(tar(native.file, tool).equals(tar(offline, tool)), 'Native binary mismatch for ' + id);
    packages.push(native);
  }
  const launcher = inspect('artifacts/pinrefs-linux-x64/npm-registry/pinrefs-' + version + '.tgz', 'pinrefs', version);
  assert.deepEqual(launcher.pkg.optionalDependencies, deps);
  assert.equal(launcher.pkg.bin.pinrefs, 'npm/pinrefs.cjs');
  for (const file of ['npm/pinrefs.cjs', 'skills/pinterest-research/SKILL.md', 'skills/pinterest-research/agents/openai.yaml']) {
    assert.ok(tar(launcher.file, file).equals(fs.readFileSync(file)), 'Launcher content mismatch for ' + file);
  }
  assert.equal(tar(launcher.file, 'README.md').toString(), npmReadme(fs.readFileSync('README.md', 'utf8')));
  return [...packages, launcher];
}

function checkRegistry(item, record, channel) {
  const latest = record['dist-tags'].latest;
  const base = item.version.split('-')[0];
  assert.ok(compare(base, latest) >= (channel === 'next' ? 1 : 0), 'Would regress ' + item.name);
  const next = record['dist-tags'].next;
  if (channel === 'next' && next && next !== item.version) {
    const previous = candidate.exec(next);
    const desired = candidate.exec(item.version);
    assert.ok(previous && desired &&
      (compare(desired[1], previous[1]) > 0 ||
       (desired[1] === previous[1] && BigInt(desired[2]) > BigInt(previous[2]))),
    'Refusing to replace an unrelated or newer next tag');
  }
  const published = record.versions[item.version];
  if (published) {
    assert.equal(published.dist.integrity, item.integrity, 'Already published with different bytes: ' + item.name);
    assert.equal(record['dist-tags'][channel], item.version, 'Unexpected distribution tag on ' + item.name);
  }
  return Boolean(published);
}

async function metadata(name) {
  const response = await fetch(registry + name, { signal: AbortSignal.timeout(20000), cache: 'no-store' });
  assert.equal(response.status, 200, 'Cannot read ' + name);
  return response.json();
}

async function waitForRegistry(item, channel) {
  const deadline = Date.now() + 300000;
  do {
    try {
      const record = await metadata(item.name);
      if (checkRegistry(item, record, channel)) {
        if (channel === 'next') assert.equal(record['dist-tags'].latest, item.latest);
        console.log('Verified', item.name, item.version, channel, item.integrity);
        return;
      }
    } catch (error) {
      if (error instanceof assert.AssertionError && error.message !== 'Cannot read ' + item.name) throw error;
      console.warn(error.message);
    }
    await sleep(8000);
  } while (Date.now() < deadline);
  throw new Error('Registry verification timed out for ' + item.name);
}

async function publish(env) {
  const { version, channel } = plan(env, manifest.version);
  assert.equal(version, env.VERSION);
  assert.equal(channel, env.CHANNEL);
  const packages = artifacts(version);
  const tag = channel === 'dry-run' ? 'latest' : channel;
  const options = ['--ignore-scripts', '--access=public', '--registry=' + registry, '--tag=' + tag];
  const offline = { ...env, npm_config_cache: fs.mkdtempSync(path.join(require('node:os').tmpdir(), 'pinrefs-preview-')) };
  delete offline.ACTIONS_ID_TOKEN_REQUEST_URL;
  delete offline.ACTIONS_ID_TOKEN_REQUEST_TOKEN;
  try {
    for (const item of packages) {
      execFileSync('npm', ['publish', item.file, ...options, '--offline', '--dry-run', '--no-provenance', '--loglevel=warn'],
        { stdio: 'inherit', env: offline });
    }
  } finally {
    fs.rmSync(offline.npm_config_cache, { recursive: true, force: true });
  }
  if (channel === 'dry-run') return;
  // Check every name before the first write. A retry accepts identical bytes only.
  for (const item of packages) {
    const record = await metadata(item.name);
    item.latest = record['dist-tags'].latest;
    item.skip = checkRegistry(item, record, channel);
  }
  const launcher = packages.pop();
  for (const batch of [packages, [launcher]]) {
    for (const item of batch) {
      if (item.skip) continue;
      execFileSync('npm', ['publish', item.file, ...options], { stdio: 'inherit' });
    }
    await Promise.all(batch.map(item => waitForRegistry(item, channel)));
  }
}

if (require.main === module) {
  const env = process.env;
  switch (process.argv[2]) {
    case 'plan': {
      const { version, channel } = plan(env, manifest.version);
      fs.appendFileSync(env.GITHUB_OUTPUT, 'version=' + version + '\nchannel=' + channel + '\n');
      break;
    }
    case 'prepare': prepare(env.VERSION, process.cwd()); break;
    case 'publish': publish(env).catch(error => { console.error(error.message); process.exitCode = 1; }); break;
    default: throw new Error('Expected plan, prepare or publish');
  }
}

module.exports = { plan, prepare, checkRegistry };
