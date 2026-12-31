#!/usr/bin/env node
// Copies the built watchdog binary to the Tauri sidecar path before `tauri build`.
import { copyFileSync, existsSync, mkdirSync } from 'node:fs';
import { resolve } from 'node:path';

const target = resolve('src-tauri/binaries/audinium-watchdog-x86_64-pc-windows-msvc.exe');
const candidates = [
 resolve('target/release/audinium-watchdog.exe'),
  resolve('target/debug/audinium-watchdog.exe'),
];
const source = candidates.find((path) => existsSync(path));
if (!source) {
  console.error('audinium-watchdog.exe not found: run cargo build --workspace --release first');
  process.exit(1);
}
mkdirSync(resolve('src-tauri/binaries'), { recursive: true });
copyFileSync(source, target);
console.log(`sidecar prepared from ${source}`);
