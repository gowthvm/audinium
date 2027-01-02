# Audinium design system

Audinium uses a restrained **routing console** visual language shared by the
desktop app and website: quiet neutral surfaces, clear typographic hierarchy,
fine dividers, and one muted route-state accent. The interface should feel like
a focused Windows utility, not a game overlay or a generic neon dashboard. Both
repositories implement the system independently; the app keeps its denser,
task-oriented layout while the website keeps its editorial product layout.

## Color tokens

Defined in `src/lib/tokens.css` and mirrored in the website layout.

| Token | CSS variable | Dark | Light |
|---|---|---|---|
| Base surface | `--bg-base` | `#0B0D0E` | `#F4F5F1` |
| Raised surface | `--bg-raised` | `#111415` | `#FFFFFF` |
| Inset surface | `--bg-surface` | `#191C1D` | `#E9ECE6` |
| Primary text | `--ink-primary` | `#F0F2F2` | `#171B18` |
| Secondary text | `--ink-secondary` | `#A3A8A8` | `#58615A` |
| Divider | `--rule` | `#292D2E` | `#D5DAD3` |
| Route-state accent | `--accent-live` | `#B1C67B` | `#587137` |
| Failure/destructive | `--danger` | `#E87979` | `#B4233A` |

- Reserve the accent for selected/live routing state and keyboard focus; use
  high-contrast neutral surfaces for primary actions.
- Use raised surfaces and fine dividers to structure content; avoid glows,
  decorative grids, and shadows.
- Use restrained 5px control and 6px card radii; avoid pill-shaped controls.
- Interactive elements receive brief color/border transitions and a subtle
  1px hover lift. Non-interactive cards do not animate on hover.
- Keep error red distinct from the signal accent.
- Both themes are designed for readable contrast; automated WCAG AA checks
  cover the app's primary/secondary text and error tokens.

## Typography

| Role | Font | Variable |
|---|---|---|
| Wordmark, interface, body, and headings | Geist Variable | `--font-ui`, `--font-display` |
| Code and technical data | JetBrains Mono | `--font-mono` |

Both fonts are bundled locally under OFL-1.1, so the app makes no network
requests for fonts. Use medium-weight headings, regular body text, readable
line-height, and tabular figures for measurements. Technical values stay
monospaced; avoid novelty display faces and oversized all-caps treatments.

## Themes and motion

- The app follows Windows appearance by default and supports `system`, `dark`,
  and `light` overrides. For previews, use `?theme=dark` or `?theme=light`.
- The existing damped-spring helper remains available for motion. Small
  transitions use the timing tokens; no information depends on animation.
- The Windows "Show animations" setting and `prefers-reduced-motion` are
  honored. Reduced motion removes movement and keeps state changes legible.

## App shell

- A 248px navigation rail carries the wordmark and section names; it collapses
  into a compact navigation grid on narrow views.
- Main content uses raised cards with fine borders for route rows, settings
  groups, and device/profile summaries.
- The bottom status bar keeps engine, route-count, theme, and command-palette
  affordances visible.
- Controls use neutral fills, clear focus rings, consistent modest radii, and
  comfortable targets without making the utility UI unnecessarily spacious.

## Website

- Pair the concise product message with the interactive routing preview on
  wide screens; stack them cleanly on narrow screens.
- Keep simulated controls visibly labeled as illustrative. Avoid arbitrary
  decorative meters, fake app icons, and hover effects on non-interactive cards.

## Preview screenshots

Screenshots in `docs/screenshots/` predate the current design system and must
be recaptured before being used as current design references.
