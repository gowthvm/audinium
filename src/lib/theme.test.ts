import { describe, expect, it } from 'vitest';
import {
  nextThemeOverride,
  parseThemeOverride,
  resolveTheme,
  themeOverrideLabel,
} from './theme';

describe('theme resolution', () => {
  it('follows the system theme when override is system', () => {
    expect(resolveTheme('system', 'dark')).toBe('dark');
    expect(resolveTheme('system', 'light')).toBe('light');
  });

  it('applies a manual override regardless of the system theme', () => {
    expect(resolveTheme('dark', 'light')).toBe('dark');
    expect(resolveTheme('light', 'dark')).toBe('light');
  });

  it('cycles through system, dark, light', () => {
    expect(nextThemeOverride('system')).toBe('dark');
    expect(nextThemeOverride('dark')).toBe('light');
    expect(nextThemeOverride('light')).toBe('system');
  });

  it('parses stored overrides safely', () => {
    expect(parseThemeOverride('light')).toBe('light');
    expect(parseThemeOverride('bogus')).toBe('system');
    expect(parseThemeOverride(null)).toBe('system');
  });

  it('labels overrides', () => {
    expect(themeOverrideLabel('system')).toBe('System');
    expect(themeOverrideLabel('dark')).toBe('Dark');
    expect(themeOverrideLabel('light')).toBe('Light');
  });
});
