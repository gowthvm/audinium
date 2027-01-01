// Small display helpers shared by the pages.

/** Turn a raw identifier or step name into a readable label. */
export function humanize(raw: string): string {
  const base = raw
    .replace(/\.exe$/i, '')
    .replace(/[_-]+/g, ' ')
    .trim();
  if (!base) return raw;
  return base.charAt(0).toUpperCase() + base.slice(1);
}

/** Parse a stored hotkey binding into display text, e.g. "Ctrl+Alt+R". */
export function displayHotkey(binding: { modifiers: string[]; key: string } | undefined): string {
  if (!binding) return '';
  const mods = binding.modifiers.map((m) => m.charAt(0).toUpperCase() + m.slice(1));
  return [...mods, binding.key.toUpperCase()].join('+');
}
