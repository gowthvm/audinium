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

## Brand mark

Use the supplied `audinium_svg.svg` symbol for the app navigation, Windows
application and installer icons, website header and preview, favicon, and
social card. Its viewBox is cropped to the visible artwork so the mark remains
prominent at small sizes. Keep the Audinium text wordmark in Geist; do not
redraw or retain the legacy routed-node mark.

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
  affordances visible. Show checking, unavailable, and browser-preview states
  distinctly; do not leave a failed backend check looking like an endless load.
- Controls use neutral fills, clear focus rings, consistent modest radii, and
  comfortable targets without making the utility UI unnecessarily spacious.
  Give primary, secondary, view-selection, and destructive actions distinct
  emphasis rather than styling every action alike.

## Routing screen

- Keep the app-to-output relationship and the route selector as the primary
  hierarchy. Use concise column labels, a small active-route summary, and a
  manual refresh action.
- Show the Windows executable's actual icon beside each application name in
  the Apps and Diagnostics route lists. If Windows cannot provide an icon, use
  a clearly generic initial fallback rather than a guessed brand logo.
- Describe only states the backend reports: system default, active route,
  saved route, and unavailable device. Session existence is not an audio-level
  measurement; do not animate meter bars or imply sound is currently flowing
  unless real signal data is available.
- Distinguish loading, empty sessions, failed refresh, and missing output
  devices. Provide a retry action for recoverable load failures and retain
  already-loaded data when a refresh fails.
- Keep the route graph static. Use the accent for an active backend route, not
  decorative movement. On narrow content widths, reflow route rows and allow
  the graph to scroll horizontally rather than compressing labels into noise.

## Website

- Pair the concise product message with the interactive routing preview on
  wide screens; stack them cleanly on narrow screens.
- Keep simulated controls visibly labeled as illustrative. Avoid arbitrary
  decorative meters, fake app icons, and hover effects on non-interactive cards.

## Preview screenshots

Screenshots in `docs/screenshots/` predate the current design system and must
be recaptured before being used as current design references.
