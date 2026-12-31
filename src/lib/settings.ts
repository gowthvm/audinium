// Local settings storage for UI preferences. The theme override is persisted
// here now and is folded into the app config file by the settings milestone.
import { parseThemeOverride, THEME_STORAGE_KEY, type ThemeOverride } from './theme';

export function loadThemeOverride(): ThemeOverride {
  try {
    return parseThemeOverride(localStorage.getItem(THEME_STORAGE_KEY));
  } catch {
    return 'system';
  }
}

export function saveThemeOverride(override: ThemeOverride): void {
  try {
    localStorage.setItem(THEME_STORAGE_KEY, override);
  } catch {
    // storage unavailable: keep in-memory only
  }
}
