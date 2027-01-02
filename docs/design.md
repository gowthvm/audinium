# Audinium design system

Audinium uses a restrained **routing console** visual language: quiet graphite
surfaces, clear typographic hierarchy, fine dividers, and one muted route-state
accent. The interface should feel like a focused Windows utility, not a game
overlay or a generic neon dashboard. The app and website share these rules but
implement them independently in their respective repositories.

## Color tokens

Defined in `src/lib/tokens.css` and mirrored in the website layout.

| Token | CSS variable | Dark | Light |
|---|---|---|---|
| Base surface | `--bg-base` | `#0C1117` | `#F3F5F6` |
| Raised surface | `--bg-raised` | `#141C25` | `#FFFFFF` |
| Primary text | `--ink-primary` | `#E8EDF2` | `#17212B` |
| Secondary text | `--ink-secondary` | `#A5B0BB` | `#52616D` |
| Divider | `--rule` | `#2B3742` | `#D8DEE4` |
| Route-state accent | `--accent-live` | `#A5BE72` | `#526E31` |
| Failure/destructive | `--danger` | `#E87979` | `#B4233A` |

- Reserve the accent for selected/live routing state and keyboard focus; use
  high-contrast neutral surfaces for primary actions.
- Use raised surfaces and fine dividers to structure content; avoid glows,
  decorative grids, and shadows.
- Keep error red distinct from the signal accent.
- Both themes are designed for readable contrast; automated WCAG AA checks
  cover the app's primary/secondary text and error tokens.

## Typography

| Role | Font | Variable |
|---|---|---|
| Wordmark, interface, body, and headings | Geist Variable | `--font-ui`, `--font-display` |
| Code and technical data | JetBrains Mono | `--font-mono` |

Both fonts are bundled locally under OFL-1.1, so the app makes no network
requests for fonts. Geist uses medium-weight headings and regular body text,
matching the typography on Flint's website. Numeric measurements use tabular
figures. The website follows these same roles.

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
- Main content uses distinct raised cards for route rows, settings groups, and
  device/profile summaries.
- The bottom status bar keeps engine, route-count, theme, and command-palette
  affordances visible.

## Website

- Pair the concise product message with the interactive routing preview on
  wide screens; stack them cleanly on narrow screens.
- Keep simulated controls visibly labeled as illustrative. Avoid arbitrary
  decorative meters, fake app icons, and hover effects on non-interactive cards.

## Preview screenshots

Screenshots in `docs/screenshots/` predate the current design system and must
be recaptured before being used as current design references.
