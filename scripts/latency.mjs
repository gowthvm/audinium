#!/usr/bin/env node
// Latency measurement helper. For each active route it reads the backend
// latency estimate and writes docs/latency/<date>.md with the method and the
// hardware noted. Real loopback verification is pending human testing.
//
// Usage: node scripts/latency.mjs [--hardware "Device name"] [--backend name]
import { execFileSync } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';

const args = process.argv.slice(2);
function flag(name, fallback) {
  const i = args.indexOf(name);
  return i >= 0 && args[i + 1] ? args[i + 1] : fallback;
}
const hardware = flag('--hardware', 'Not recorded (run on target hardware)');
const backend = flag('--backend', 'capture_render');
const bin = process.env.AUDINIUM_BIN || resolve('target/release/audinium.exe');
let routes = [];
let source = 'CLI list routes';
try {
  const out = execFileSync(bin, ['--json', '--backend', backend, 'list', 'routes'], { encoding: 'utf8' });
  routes = JSON.parse(out).routes || [];
} catch (error) {
  source = `CLI unavailable (${error.message}); no routes read`;
}
const date = new Date().toISOString().slice(0, 10);
const lines = [
  `# Latency measurement — ${date}`,
  '',
  `- Method: backend route latency estimate (WASAPI shared-mode buffer estimate, ${source}); a loopback capture-to-render measurement on real hardware is pending human verification.`,
  `- Backend: ${backend}`,
  `- Hardware: ${hardware}`,
  '',
  '| App | Device | Latency (ms) |',
  '|---|---|---|',
  ...routes.map((r) => `| ${r.app?.executable ?? '?'} | ${r.device_id ?? '?'} | ${r.latency_ms ?? 'not reported'} |`),
  '',
];
if (routes.length === 0) lines.push('No active routes at measurement time.');
mkdirSync(resolve('docs/latency'), { recursive: true });
const path = resolve('docs/latency', `${date}.md`);
writeFileSync(path, lines.join('\n'));
console.log(`wrote ${path}`);
