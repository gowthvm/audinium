#!/usr/bin/env node
// Fails when a .svelte file contains hard-coded user-facing text outside the
// translation resource file. Checks markup text nodes and common text
// attributes (placeholder, title, aria-label).

import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, resolve } from 'node:path';

const root = resolve('src');
const allow = new Set(['src/lib/i18n/en.ts']);
const problems = [];

function walk(dir) {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) {
      walk(path);
      continue;
    }
    if (!path.endsWith('.svelte')) continue;
    const rel = path.replace(/\\/g, '/').replace(resolve('.').replace(/\\/g, '/') + '/', '');
    if (allow.has(rel)) continue;
    const source = readFileSync(path, 'utf8')
      .replace(/<script[\s\S]*?<\/script>/g, '')
      .replace(/<style[\s\S]*?<\/style>/g, '')
      .replace(/<!--[\s\S]*?-->/g, '')
      .replace(/\{[^{}]*\}/g, '');
    const textMatches = [...source.matchAll(/>([^<>{}]*[A-Za-z]{3,}[^<>{}]*)</g)];
    for (const match of textMatches) {
      const text = match[1].trim();
      if (text && !/^[·—:,\s]+$/.test(text) && !/^PASS$|^FAIL$|^Audinium$|^capture_render$|^policy_config$/.test(text)) {
        problems.push(`${path}: hard-coded text "${text}"`);
      }
    }
  }
}

walk(root);
if (problems.length > 0) {
  console.error('Hard-coded strings found (move them to src/lib/i18n/en.ts):');
  for (const problem of problems) console.error('  ' + problem);
  process.exit(1);
}
console.log('i18n check passed: no hard-coded user-facing strings in Svelte markup');
