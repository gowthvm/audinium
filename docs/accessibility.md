# Accessibility

## Keyboard navigation

- Every control is a native `button`, `select`, `input`, or link reachable by Tab.
- Visible focus ring: `outline: 2px solid var(--ink-primary); outline-offset: 2px;` on focus-visible.
- Command palette: `Ctrl+K` opens it, Arrow Up/Down moves, Enter runs, Escape closes.
- Rule: `scripts/check-i18n.mjs` runs in CI and fails on hard-coded user-facing text.

## Screen reader support

- Live regions: route changes, palette actions, profile switches, and recovery events
  write to an `aria-live="polite"` region (`.sr-live`).
- The safe-mode banner uses `role="alert"`.
- Diagnostics tabs use `role="tablist"` / `role="tab"` with `aria-selected`.
- Health results and save status use `role="status"`.

**Pending human verification:** a manual NVDA or Windows Narrator pass in the
real Tauri window has not been done by the agent.

## Reduced motion

- The Windows "Show animations" setting sets `data-reduced-motion="true"`.
- `tokens.css` then cuts all animations to fades and disables transitions
  except opacity. Every animation in the UI is opacity or a fade-only fallback.
- Tested via the `?reducedMotion=1` preview parameter (screenshot review pending
  human check).

## Contrast (WCAG AA)

`src/lib/contrast.test.ts` runs in CI (`npm test`). It parses `tokens.css` and
checks both themes:

| Pair | Dark | Light |
|---|---|---|
| ink-primary on bg-base | 18.7:1 | 17.4:1 |
| ink-secondary on bg-base | 6.0:1 | 5.9:1 |
| ink-primary on bg-raised | 17.7:1 | 16.3:1 |
| ink-secondary on bg-raised | 5.7:1 | 5.5:1 |
| danger on bg-base | 6.0:1 | 5.8:1 |
| accent-live on bg-base | 17.9:1 | 18.8:1 |

All text pairs pass 4.5:1; the accent passes 3:1. The automated test reports the
measured values on failure.
