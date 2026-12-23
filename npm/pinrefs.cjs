#!/usr/bin/env node
'use strict';

const { spawn } = require('node:child_process');
const { constants } = require('node:os');
const { dirname, join } = require('node:path');
const { optionalDependencies, version } = require('../package.json');

const windows = process.platform === 'win32';
const platformPackage = `pinrefs-${process.platform}-${process.arch}`;

function fail(message) {
  console.error(`pinrefs: ${message}`);
  process.exitCode = 1;
}

function executable() {
  if (!Object.hasOwn(optionalDependencies, platformPackage)) {
    throw new Error(`No prebuilt Pinrefs package for ${process.platform}/${process.arch}.`);
  }

  let manifestPath;
  try {
    manifestPath = require.resolve(`${platformPackage}/package.json`);
  } catch (error) {
    if (error.code !== 'MODULE_NOT_FOUND') throw error;
    throw new Error(`Missing ${platformPackage}@${version}. Run npm install -g --include=optional pinrefs@${version} to reinstall the CLI.`);
  }
  const { version: installed } = require(manifestPath);
  if (installed !== version) {
    throw new Error(`Version mismatch for ${platformPackage}. Found ${installed}, expected ${version}. Install matching packages.`);
  }

  return join(dirname(manifestPath), 'bin', windows ? 'pinrefs.exe' : 'pinrefs');
}

function run() {
  const child = spawn(executable(), process.argv.slice(2), { stdio: 'inherit' });
  const signals = windows ? ['SIGINT', 'SIGTERM'] : ['SIGINT', 'SIGTERM', 'SIGHUP', 'SIGQUIT'];
  const handlers = signals.map((signal) => {
    const forward = () => child.kill(signal);
    process.on(signal, forward);
    return [signal, forward];
  });
  const removeHandlers = () => {
    for (const [signal, forward] of handlers) process.off(signal, forward);
  };

  child.once('error', (error) => {
    removeHandlers();
    fail(`Could not start ${platformPackage}@${version}. ${error.message}`);
  });
  child.once('exit', (code, signal) => {
    removeHandlers();
    if (signal) {
      process.exitCode = 128 + (constants.signals[signal] ?? 0);
      if (!windows) process.kill(process.pid, signal);
    } else {
      process.exitCode = code;
    }
  });
}

try {
  run();
} catch (error) {
  fail(error.message);
}
