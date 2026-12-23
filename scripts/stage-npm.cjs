'use strict';

const { spawnSync } = require('node:child_process');
const {
  chmodSync, copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync,
  statSync, writeFileSync,
} = require('node:fs');
const { tmpdir } = require('node:os');
const { basename, delimiter, dirname, join, resolve } = require('node:path');
const manifest = require('../package.json');

const root = resolve(__dirname, '..');
const output = join(root, 'target', 'npm');

function command(executable, args, options) {
  const result = spawnSync(executable, args, { encoding: 'utf8', ...options });
  if (result.error) throw result.error;
  if (result.status !== 0) {
    throw new Error(`${basename(executable)} exited with ${result.status ?? result.signal}\n${result.stderr}${result.stdout}`);
  }
  return result.stdout;
}

function npm(args, options) {
  if (process.platform !== 'win32') return command('npm', args, options);

  // Windows 的 npm.cmd 需要 shell。直接调用 Node 入口，保留参数原样。
  const dirs = [dirname(process.execPath), ...(process.env.PATH ?? '').split(delimiter)];
  const candidates = [
    process.env.npm_execpath,
    ...dirs.filter(Boolean).map((dir) => join(dir, 'node_modules', 'npm', 'bin', 'npm-cli.js')),
  ];
  const entry = candidates.find((path) => path && basename(path) === 'npm-cli.js' && existsSync(path));
  if (!entry) throw new Error('Cannot find npm-cli.js. Install Node.js with npm.');
  return command(process.execPath, [entry, ...args], options);
}

function packageName(platform = process.platform, arch = process.arch) {
  return `${manifest.name}-${platform}-${arch}`;
}

function tarball(name) {
  return `${name}-${manifest.version}.tgz`;
}

function executableName(platform = process.platform) {
  return platform === 'win32' ? 'pinrefs.exe' : 'pinrefs';
}

function npmReadme(readme) {
  const repository = manifest.repository.replace(/^github:/, '');
  const github = `https://github.com/${repository}/blob/main/`;
  const raw = `https://raw.githubusercontent.com/${repository}/main/`;
  const remote = (target, media) => {
    if (/^(?:[a-z][a-z0-9+.-]*:|\/\/|#)/i.test(target)) return target;
    return new URL(target.replace(/^\//, ''), media ? raw : github).href;
  };

  // npm 页面没有仓库内其他文件。只转换临时包中的 README 链接。
  return readme
    .replace(/(!?\[[^\]\n]*\]\()(<)?([^\s)>]+)/g,
      (_, start, angle = '', target) => `${start}${angle}${remote(target, start.startsWith('!'))}`)
    .replace(/\b(src|href)=(['"])([^'"\n]+)\2/g,
      (_, attribute, quote, target) => `${attribute}=${quote}${remote(target, attribute === 'src')}${quote}`);
}

function stage(args) {
  if (![0, 1, 3].includes(args.length)) {
    throw new Error('Run node scripts/stage-npm.cjs [<binary> [<platform> <arch>]]');
  }
  const [file = join(root, 'target', 'release', executableName()), platform = process.platform,
    arch = process.arch] = args;
  const binary = resolve(file);
  const name = packageName(platform, arch);
  const filename = executableName(platform);
  if (!Object.hasOwn(manifest.optionalDependencies, name)) {
    throw new Error(`Missing optional dependency for ${platform}/${arch}.`);
  }
  if (Object.values(manifest.optionalDependencies).some((version) => version !== manifest.version)) {
    throw new Error('The launcher and native packages must pin the same version.');
  }
  const info = statSync(binary, { throwIfNoEntry: false });
  if (!info?.isFile() || info.size === 0) {
    throw new Error(`No prebuilt binary at ${binary}`);
  }

  const temp = mkdtempSync(join(tmpdir(), 'pinrefs-npm-stage-'));
  try {
    const platformDir = join(temp, name);
    mkdirSync(join(platformDir, 'bin'), { recursive: true });
    const destination = join(platformDir, 'bin', filename);
    copyFileSync(binary, destination);
    chmodSync(destination, 0o755);
    if (platform === process.platform && arch === process.arch) {
      const version = command(destination, ['--version']).trim();
      if (version !== `${manifest.name} ${manifest.version}`) {
        throw new Error(`Binary ${version} does not match npm version ${manifest.version}.`);
      }
    }

    copyFileSync(join(root, 'LICENSE'), join(platformDir, 'LICENSE'));
    copyFileSync(join(root, 'THIRD_PARTY_NOTICES.txt'), join(platformDir, 'THIRD_PARTY_NOTICES.txt'));
    writeFileSync(join(platformDir, 'package.json'), `${JSON.stringify({
      name,
      version: manifest.version,
      description: `Pinrefs native binary for ${platform}/${arch}`,
      license: manifest.license,
      repository: manifest.repository,
      os: [platform],
      cpu: [arch],
      files: [`bin/${filename}`, 'LICENSE', 'THIRD_PARTY_NOTICES.txt'],
    }, null, 2)}\n`);

    const mainDir = join(temp, 'main');
    for (const path of ['package.json', 'LICENSE', manifest.bin.pinrefs, 'skills']) {
      const destination = join(mainDir, path);
      mkdirSync(dirname(destination), { recursive: true });
      cpSync(join(root, path), destination, { recursive: true });
    }
    writeFileSync(join(mainDir, 'README.md'), npmReadme(readFileSync(join(root, 'README.md'), 'utf8')));

    const pack = ['pack', '--offline', '--ignore-scripts', '--json', '--pack-destination', temp,
      '--cache', join(temp, 'cache')];
    const [native] = JSON.parse(npm(pack, { cwd: platformDir }));
    const [main] = JSON.parse(npm(pack, { cwd: mainDir }));
    const mainFiles = new Set(main.files.map(({ path }) => path));
    for (const path of ['README.md', 'LICENSE', manifest.bin.pinrefs, 'skills/clients.json', 'skills/CLIENTS-LICENSE.txt', 'skills/pinterest-research/SKILL.md']) {
      if (!mainFiles.has(path)) throw new Error(`The launcher package is missing ${path}.`);
    }
    const nativeBinary = native.files.find(({ path }) => path === `bin/${filename}`);
    if (!nativeBinary || (platform !== 'win32' && (nativeBinary.mode & 0o111) === 0)) {
      throw new Error('Missing native binary or execute permission.');
    }
    if (!native.files.some(({ path }) => path === 'THIRD_PARTY_NOTICES.txt')) {
      throw new Error('The native package is missing third-party notices.');
    }

    mkdirSync(output, { recursive: true });
    for (const filename of [tarball(name), tarball(manifest.name)]) {
      const path = join(output, filename);
      copyFileSync(join(temp, filename), path);
      console.log(path);
    }
  } finally {
    rmSync(temp, { recursive: true, force: true });
  }
}

if (require.main === module) {
  try {
    stage(process.argv.slice(2));
  } catch (error) {
    console.error(`npm packaging failed. ${error.message}`);
    process.exitCode = 1;
  }
}

module.exports = { executableName, npm, output, packageName, tarball };
