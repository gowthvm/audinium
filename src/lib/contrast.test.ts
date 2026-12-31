// @ts-expect-error node builtin has no browser type declarations in this tsconfig
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

// Automated WCAG AA contrast check over the design tokens in tokens.css.

function parseTokens(block: string): Record<string, string> {
  const tokens: Record<string, string> = {};
  for (const match of block.matchAll(/--([a-z-]+):\s*(#[0-9a-fA-F]{6})/g)) {
    tokens[match[1]] = match[2];
  }
  return tokens;
}

function luminance(hex: string): number {
  const channels = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
  const linear = channels.map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  return 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2];
}

function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

const css = readFileSync(new URL('./tokens.css', import.meta.url), 'utf8');
const darkBlock = css.slice(css.indexOf(':root {'), css.indexOf(':root[data-theme='));
const lightStart = css.indexOf(':root[data-theme=');
const lightBlock = css.slice(lightStart, css.indexOf('\n}', lightStart) + 2);
const dark = parseTokens(darkBlock);
const light = parseTokens(lightBlock);

const pairs: Array<[string, string, string]> = [
  ['ink-primary', 'bg-base', 'body text'],
  ['ink-secondary', 'bg-base', 'secondary text'],
  ['ink-primary', 'bg-raised', 'raised text'],
  ['ink-secondary', 'bg-raised', 'raised secondary text'],
  ['danger', 'bg-base', 'error text'],
];

describe('WCAG AA contrast in both themes', () => {
  for (const [themeName, tokens] of [
    ['dark', dark],
    ['light', light],
  ] as const) {
    for (const [fg, bg, use] of pairs) {
      it(`${themeName}: ${use} (${fg} on ${bg}) >= 4.5:1`, () => {
        const ratio = contrast(tokens[fg], tokens[bg]);
        expect(
          ratio,
          `${fg} ${tokens[fg]} on ${bg} ${tokens[bg]} = ${ratio.toFixed(2)}`,
        ).toBeGreaterThanOrEqual(4.5);
      });
    }
    it(`${themeName}: accent on bg >= 3:1 for large text`, () => {
      expect(contrast(tokens['accent-live'], tokens['bg-base'])).toBeGreaterThanOrEqual(3);
    });
  }
});
