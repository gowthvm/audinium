#!/usr/bin/env node
// Build the portable zip and SHA-256 checksums for the release artifacts.
// Expects `cargo build --release --workspace` and `npx tauri build` to have run.
import { createHash } from 'node:crypto';
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { execFileSync } from 'node:child_process';

const outDir = resolve('dist-release');
mkdirSync(outDir, { recursive: true });
const artifacts = [];

function sha256(path) {
  const hash = createHash('sha256');
  hash.update(readFileSync(path));
  return hash.digest('hex');
}

// Portable build: app exe + watchdog exe in one zip.
const appExe = resolve('target/release/audinium.exe');
const watchdogExe = resolve('target/release/audinium-watchdog.exe');
if (existsSync(appExe) && existsSync(watchdogExe)) {
  const portableDir = resolve('dist-release/portable');
  mkdirSync(portableDir, { recursive: true });
  copyFileSync(appExe, join(portableDir, 'audinium.exe'));
  copyFileSync(watchdogExe, join(portableDir, 'audinium-watchdog.exe'));
  const zipPath = join(outDir, 'audinium-portable-x64.zip');
  try {
    execFileSync('powershell.exe', ['-NoProfile', '-Command', `Compress-Archive -Path "${portableDir}\\*" -DestinationPath "${zipPath}" -Force`]);
  } catch {
    // Fallback: tar is available on Windows 10+.
    execFileSync('tar', ['-a', '-c', '-f', zipPath, '-C', portableDir, '.']);
  }
  artifacts.push(zipPath);
} else {
  console.error('portable inputs missing: build the workspace in release mode first');
}

// Installer from Tauri bundler (NSIS), when built.
const nsisDir = resolve('target/release/bundle/nsis');
if (existsSync(nsisDir)) {
  for (const name of readdirSync(nsisDir)) {
    if (name.toLowerCase().endsWith('.exe')) {
      const target = join(outDir, name);
      copyFileSync(join(nsisDir, name), target);
      artifacts.push(target);
    }
  }
}

const checksumLines = [];
for (const artifact of artifacts) {
  checksumLines.push(`${sha256(artifact)}  ${artifact.split(/[\\/]/).pop()}`);
  console.log('artifact', artifact, statSync(artifact).size, 'bytes');
}
writeFileSync(join(outDir, 'SHA256SUMS.txt'), checksumLines.join('\n') + '\n');
console.log(`wrote ${join(outDir, 'SHA256SUMS.txt')}`);
if (artifacts.length === 0) process.exit(1);
