# Animation performance

Meters and routing lines animate with CSS transforms/opacity on the compositor
and are driven at display refresh rate (no JavaScript per-frame work). The
command palette and page transitions use the same spring tokens as the rest of
the app.

## Measured frame times

The agent environment is a headless WebView/Edge surface; it cannot report a
real 120 Hz display cadence. Frame time measurement on a capable machine is
**pending human verification**.

To measure, open the Diagnostics or Apps view on a 120 Hz display and run the
following in WebView devtools for 5 seconds:

```js
const times = [];
let last = performance.now();
function frame(now) {
  times.push(now - last);
  last = now;
  if (times.length < 300) requestAnimationFrame(frame);
  else {
    const sorted = times.slice(1).sort((a, b) => a - b);
    console.log('p95 ms', sorted[Math.floor(sorted.length * 0.95)]);
    console.log('fps', 1000 / (times.slice(1).reduce((a, b) => a + b) / (times.length - 1)));
  }
}
requestAnimationFrame(frame);
```

Target: p95 frame time <= 8.4 ms (120 fps). Record the result in
`sot/status.md`.
