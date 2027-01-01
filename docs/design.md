# Audinium design system

Audinium uses **Signal Studio**, a technical audio-control workspace language:
graphite surfaces, crisp cool light mode, a single signal-lime accent, precise
typography, and small audio-inspired details. The app and website use the same
palette and type roles, implemented independently in their respective repos.
No drop shadows are used.

## Color tokens

Defined in `src/lib/tokens.css` and mirrored in the website layout.

| Token | CSS variable | Dark | Light |
|---|---|---|---|
| Base surface | `--bg-base` | `#080C12` | `#F2F5F7` |
| Raised surface | `--bg-raised` | `#101722` | `#FFFFFF` |
| Primary text | `--ink-primary` | `#EAF0F7` | `#111923` |
| Secondary text | `--ink-secondary` | `#A8B4C2` | `#4E5C6B` |
| Divider | `--rule` | `#283442` | `#D8E0E8` |
| Signal accent | `--accent-live` | `#C8F55B` | `#456900` |
| Failure/destructive | `--danger` | `#FF657A` | `#B4233A` |

- Use the accent for active/live states, primary actions, and keyboard focus.
- Use raised surfaces and fine dividers to structure content; avoid shadows.
- Keep error red distinct from the signal accent.
- Both themes are designed for readable contrast; automated WCAG AA checks
  cover the app's primary/secondary text and error tokens.

## Typography

| Role | Font | Variable |
|---|---|---|
| Wordmark and large display moments | Jersey 15 | `--font-brand` |
| Interface, body, and headings | Space Grotesk Variable | `--font-ui`, `--font-display` |
| Code and technical data | JetBrains Mono | `--font-mono` |

Jersey 15 is intentionally limited to large display use and the wordmark; it is
not used for body text or small labels. All three fonts are bundled locally
under OFL-1.1, so the app makes no network requests for fonts. Numeric
measurements use tabular figures. The website follows these same roles.

## Themes and motion

- The app follows Windows appearance by default and supports `system`, `dark`,
  and `light` overrides. For previews, use `?theme=dark` or `?theme=light`.
- The existing damped-spring helper remains available for motion. Small
  transitions use the timing tokens; no information depends on animation.
- The Windows "Show animations" setting and `prefers-reduced-motion` are
  honored. Reduced motion removes movement and keeps state changes legible.

## App shell

- A 248px navigation rail carries the wordmark, section indices, and active
  route state; it collapses into a horizontal navigation strip on narrow views.
- Main content uses distinct raised cards for route rows, settings groups, and
  device/profile summaries.
- The bottom status bar keeps engine, route-count, theme, and command-palette
  affordances visible.

## Preview screenshots

Screenshots in `docs/screenshots/` predate Signal Studio and must be recaptured
before being used as current design references.
