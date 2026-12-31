#!/usr/bin/env node
// Check that every Rust dependency has an MIT-compatible license string.
import { execFileSync } from 'node:child_process';

const ALLOWED = [
  'MIT',
  'Apache-2.0',
  'Apache-2.0 WITH LLVM-exception',
  'BSD-2-Clause',
  'BSD-3-Clause',
  'ISC',
  'Zlib',
  'MPL-2.0',
  'Unlicense',
  'CC0-1.0',
  'BSL-1.0',
  'Unicode-3.0',
  'Unicode-DFS-2016',
];

let metadata;
try {
  metadata = JSON.parse(
    execFileSync('cargo', ['metadata', '--format-version', '1', '--all-features'], {
      encoding: 'utf8',
      maxBuffer: 64 * 1024 * 1024,
    }),
  );
} catch (err) {
  console.error('Failed to run cargo metadata:', err.message);
  process.exit(1);
}

const workspaceIds = new Set(metadata.workspace_members);
const failures = [];
const checked = [];

for (const pkg of metadata.packages) {
  if (workspaceIds.has(pkg.id)) continue;
  const license = pkg.license || '';
  const ok =
    license.length > 0 &&
    license
      .split(/\s+OR\s+|\s+AND\s+|\//)
      .map((part) => part.replace(/[()]/g, '').trim())
      .some((part) => ALLOWED.includes(part));
  checked.push(`${pkg.name} ${pkg.version}: ${license || '(none)'}`);
  if (!ok) {
    failures.push(`${pkg.name} ${pkg.version}: license "${license}"`);
  }
}

if (failures.length > 0) {
  console.error('Disallowed or missing licenses:');
  for (const line of failures) console.error(' - ' + line);
  process.exit(1);
}
console.log(`Checked ${checked.length} dependencies. All licenses are allowed.`);
