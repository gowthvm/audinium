#!/usr/bin/env node
// Unattended soak test: cycles routes and devices through the CLI, logging
// every failure with timestamp and state.
//
// Usage: node scripts/soak.mjs [--hours 72] [--interval-ms 1000] [--data-dir <dir>] [--report <file>]
// Runs with the seeded `mock` backend by default so it is safe on any machine.
import { spawnSync } from 'node:child_process';
import { appendFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

const args = process.argv.slice(2);
function flag(name, fallback) {
  const i = args.indexOf(name);
  return i >= 0 && args[i + 1] ? args[i + 1] : fallback;
}
const hours = Number(flag('--hours', '72'));
const intervalMs = Number(flag('--interval-ms', '1000'));
const dataDir = resolve(flag('--data-dir', join(tmpdir(), `audinium-soak-${process.pid}`)));
const report = resolve(flag('--report', join(dataDir, 'soak-report.json')));
const backend = flag('--backend', 'mock');
const bin = process.env.AUDINIUM_BIN || resolve('target/debug/audinium.exe');
mkdirSync(dataDir, { recursive: true });
const logFile = join(dataDir, 'soak.log');

const apps = ['music.exe', 'browser.exe', 'game.exe'];
const devices = ['dev-default', 'dev-usb', 'dev-hdmi'];
const started = Date.now();
const endAt = started + hours * 3600 * 1000;
let cycles = 0;
let failures = 0;
const failureLog = [];

function log(line) {
  appendFileSync(logFile, `${new Date().toISOString()} ${line}\n`);
}
function run(cliArgs) {
  const result = spawnSync(bin, ['--json', '--data-dir', dataDir, '--backend', backend, ...cliArgs], {
    encoding: 'utf8',
    timeout: 15_000,
  });
  if (result.status !== 0) {
    throw new Error(`exit ${result.status}: ${(result.stderr || '').trim()}`);
  }
  return JSON.parse(result.stdout || '{}');
}
function sleep(ms) {
  return new Promise((resolveSleep) => setTimeout(resolveSleep, ms));
}

log(`soak started hours=${hours} interval_ms=${intervalMs} backend=${backend}`);
while (Date.now() < endAt) {
  cycles += 1;
  const app = apps[cycles % apps.length];
  const device = devices[cycles % devices.length];
  try {
    if (cycles % 7 === 0) {
      run(['unroute', app]);
    } else {
      run(['route', app, device]);
    }
    run(['list', 'all']);
    if (cycles % 50 === 0) run(['panic']);
  } catch (error) {
    failures += 1;
    const message = `${new Date().toISOString()} cycle=${cycles} app=${app} device=${device} error=${error.message}`;
    failureLog.push(message);
    log(`FAILURE ${message}`);
  }
  await sleep(Math.max(50, intervalMs));
}
const summary = {
  hours,
  started_at: new Date(started).toISOString(),
  finished_at: new Date().toISOString(),
  cycles,
  failures,
  backend,
  failures_detail: failureLog.slice(0, 100),
};
writeFileSync(report, JSON.stringify(summary, null, 2));
log(`soak finished cycles=${cycles} failures=${failures}`);
console.log(JSON.stringify(summary));
process.exit(failures === 0 ? 0 : 1);
