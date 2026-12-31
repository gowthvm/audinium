# Audinium design system

The design language is quiet, typographic, and precise: a printed page with
light moving through it. Depth comes from tone shifts and 1px hairline rules.
There are no drop shadows anywhere.

## Color tokens

Defined in `src/lib/tokens.css` as CSS custom properties on `:root` and
overridden on `:root[data-theme='light']`.

| Token | CSS variable | Dark (AMOLED) | Light (newsprint) |
|---|---|---|---|
| `bg.base` | `--bg-base` | `#000000` | `#F4F1EA` |
| `bg.raised` | `--bg-raised` | `#0B0B0C` | `#FBFAF6` |
| `ink.primary` | `--ink-primary` | `#F4F1EA` | `#0A0A0A` |
| `ink.secondary` | `--ink-secondary` | `#8E8E93` | `#5C5A55` |
| `rule` | `--rule` | `#1F1F22` | `#D8D3C7` |
| `accent.live` | `--accent-live` | `#E8FF5A` | `#0A0A0A` |
| `danger` | `--danger` | `#FF4D4D` | `#C0102A` |

Rules:

- `accent.live` is used only for live audio flow. Nowhere else.
- `danger` is used only for destructive or failure states.
- Separation uses 1px `--rule` lines, never cards or shadows.

## Typography

| Role | Font | Variable |
|---|---|---|
| Display and headings | Newsreader (variable, high-contrast serif) | `--font-display` |
| UI, labels, numbers | Inter (variable grotesque) | `--font-ui` |

- Fonts are bundled locally through `@fontsource-variable` packages. The app
  makes no network requests for fonts.
- All numeric displays use `font-variant-numeric: tabular-nums` (set on `body`).
- Type scale tokens: `--text-xs` (12px), `--text-sm` (14px), `--text-md` (16px),
  `--text-lg` (20px), `--text-xl` (28px), `--text-2xl` (40px).
- Spacing scale: `--space-1` to `--space-7` (4px to 48px).

## Themes

- The app follows the Windows app theme by default. The theme is read through
  the `get_system_appearance` Tauri command (registry value
  `AppsUseLightTheme`). In a plain browser preview it falls back to
  `prefers-color-scheme`.
- Manual override values are `system`, `dark`, and `light`. The status bar
  cycles the override without a restart. The override is saved locally and is
  folded into the app config file by the settings milestone.
- For design previews, add `?theme=dark` or `?theme=light` to the page URL.

## Motion

Motion uses a damped spring simulation (`src/lib/motion.ts`), not fixed easing
curves for movement. CSS transitions use the duration tokens for opacity and
color changes only.

- Spring defaults: stiffness `300`, damping `35`, mass `1`. This is slightly
  overdamped, so controls do not overshoot.
- Rest thresholds: `0.001` position and velocity.
- Reduced-motion mode: the Windows "Show animations" setting
  (`SPI_GETCLIENTAREAANIMATION`) is read at startup. When it is off, the root
  element gets `data-reduced-motion="true"`, movements collapse to opacity
  fades, and `prefers-reduced-motion` is also honored in CSS.
- Page changes fade in over `--motion-medium` (260ms).

## App shell

- Left navigation column (216px), separated by a 1px `--rule` line.
- Main content area with section pages: Apps, Devices, Profiles, Diagnostics,
  Settings.
- Status bar at the bottom with the theme control and reduced-motion indicator.

## Screenshots

Both themes are saved in `docs/screenshots/` (`dark.png`, `light.png`).
