// Theme resolution and application.

export type Theme = 'dark' | 'light';
export type ThemeOverride = 'system' | Theme;

export interface SystemAppearance {
  theme: Theme;
  reduced_motion: boolean;
}

export const THEME_STORAGE_KEY = 'audinium.themeOverride';

export function parseThemeOverride(raw: string | null | undefined): ThemeOverride {
  if (raw === 'dark' || raw === 'light' || raw === 'system') return raw;
  return 'system';
}

export function resolveTheme(override: ThemeOverride, systemTheme: Theme): Theme {
  return override === 'system' ? systemTheme : override;
}

export function applyDocumentAppearance(
  theme: Theme,
  reducedMotion: boolean,
  doc: Document = document,
): void {
  doc.documentElement.dataset.theme = theme;
  doc.documentElement.dataset.reducedMotion = reducedMotion ? 'true' : 'false';
}

export function nextThemeOverride(current: ThemeOverride): ThemeOverride {
  if (current === 'system') return 'dark';
  if (current === 'dark') return 'light';
  return 'system';
}

export function themeOverrideLabel(override: ThemeOverride): string {
  if (override === 'system') return 'System';
  if (override === 'dark') return 'Dark';
  return 'Light';
}

/** Read the Windows appearance through the Tauri host, with a browser fallback. */
export async function readSystemAppearance(): Promise<SystemAppearance> {
  const hasTauri =
    typeof window !== 'undefined' &&
    typeof (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ !==
      'undefined';
  if (hasTauri) {
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const result = await invoke<SystemAppearance>('get_system_appearance');
      return {
        theme: result.theme === 'light' ? 'light' : 'dark',
        reduced_motion: Boolean(result.reduced_motion),
      };
    } catch {
      // fall through to browser detection
    }
  }
  if (typeof window === 'undefined' || !window.matchMedia) {
    return { theme: 'dark', reduced_motion: false };
  }
  const light = window.matchMedia('(prefers-color-scheme: light)').matches;
  const reduce = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  return { theme: light ? 'light' : 'dark', reduced_motion: reduce };
}
