<script lang="ts">
  import { onMount } from 'svelte';
  import Nav from './lib/components/Nav.svelte';
  import AppsPage from './lib/pages/AppsPage.svelte';
  import DevicesPage from './lib/pages/DevicesPage.svelte';
  import ProfilesPage from './lib/pages/ProfilesPage.svelte';
  import DiagnosticsPage from './lib/pages/DiagnosticsPage.svelte';
  import SettingsPage from './lib/pages/SettingsPage.svelte';
  import type { SectionId } from './lib/nav';
  import {
    applyDocumentAppearance,
    nextThemeOverride,
    readSystemAppearance,
    resolveTheme,
    themeOverrideLabel,
    type Theme,
    type ThemeOverride,
  } from './lib/theme';
  import { loadThemeOverride, saveThemeOverride } from './lib/settings';
  import { invoke, invokeOptional, listen } from './lib/api';
  import { t, type StringKey } from './lib/i18n/en';

  let section = $state<SectionId>('apps');
  let override = $state<ThemeOverride>('system');
  let systemTheme = $state<Theme>('dark');
  let reducedMotion = $state(false);
  let safeMode = $state(false);
  let clearingSafeMode = $state(false);
  let paletteOpen = $state(false);
  let paletteQuery = $state('');
  let paletteIndex = $state(0);
  let announcement = $state('');
  let panicMessage = $state('');

  const pages = {
    apps: AppsPage,
    devices: DevicesPage,
    profiles: ProfilesPage,
    diagnostics: DiagnosticsPage,
    settings: SettingsPage,
  } as const;

  let theme = $derived(resolveTheme(override, systemTheme));
  let label = $derived(themeOverrideLabel(override));
  let Page = $derived(pages[section]);

  interface Command {
    id: string;
    label: string;
    group: string;
    run: () => void;
  }

  async function clearSafeMode(): Promise<void> {
    clearingSafeMode = true;
    try {
      await invokeOptional('clear_safe_mode_state');
      safeMode = false;
      announcement = t('status.clearSafeMode');
    } finally {
      clearingSafeMode = false;
    }
  }

  async function panicRestore(): Promise<void> {
    try {
      const count = await invoke<number>('panic_restore');
      panicMessage = String(count);
      announcement = t('palette.panic');
    } catch (error) {
      panicMessage = String(error);
    }
  }

  function cycleTheme(): void {
    override = nextThemeOverride(override);
    saveThemeOverride(override);
    announcement = `${t('status.theme')}: ${themeOverrideLabel(override)}`;
  }

  function go(target: SectionId): void {
    section = target;
    paletteOpen = false;
    paletteQuery = '';
    announcement = t(`nav.${target}` as StringKey);
  }

  let commands = $derived<Command[]>([
    ...(['apps', 'devices', 'profiles', 'diagnostics', 'settings'] as SectionId[]).map((id) => ({
      id: `go-${id}`,
      label: t(`nav.${id}` as StringKey),
      group: t('palette.navigation'),
      run: () => go(id),
    })),
    { id: 'panic', label: t('palette.panic'), group: t('palette.actions'), run: () => void panicRestore() },
    { id: 'clear-safe', label: t('palette.clearSafeMode'), group: t('palette.actions'), run: () => void clearSafeMode() },
    { id: 'theme', label: t('palette.theme'), group: t('palette.actions'), run: cycleTheme },
  ]);

  let filtered = $derived(
    commands.filter((c) => c.label.toLowerCase().includes(paletteQuery.trim().toLowerCase())),
  );

  function onKeydown(event: KeyboardEvent): void {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
      event.preventDefault();
      paletteOpen = !paletteOpen;
      paletteQuery = '';
      paletteIndex = 0;
      return;
    }
    if (!paletteOpen) return;
    if (event.key === 'Escape') {
      paletteOpen = false;
    } else if (event.key === 'ArrowDown') {
      event.preventDefault();
      paletteIndex = Math.min(paletteIndex + 1, Math.max(0, filtered.length - 1));
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      paletteIndex = Math.max(0, paletteIndex - 1);
    } else if (event.key === 'Enter') {
      event.preventDefault();
      filtered[paletteIndex]?.run();
    }
  }

  $effect(() => {
    if (typeof document !== 'undefined') {
      applyDocumentAppearance(theme, reducedMotion);
    }
  });

  onMount(() => {
    override = loadThemeOverride();
    const params = new URLSearchParams(window.location.search);
    const preview = params.get('theme');
    if (preview === 'dark' || preview === 'light') override = preview;
    if (params.get('reducedMotion') === '1') reducedMotion = true;
    const view = params.get('view');
    if (view && view in pages) section = view as SectionId;

    let cancelled = false;
    void invokeOptional<{ safe_mode: boolean }>('get_startup_state').then((state) => {
      if (!cancelled && state) safeMode = state.safe_mode;
    });
    void readSystemAppearance().then((appearance) => {
      if (cancelled) return;
      systemTheme = appearance.theme;
      if (params.get('reducedMotion') === null) reducedMotion = appearance.reduced_motion;
    });

    const unlisteners: Array<() => void> = [];
    void listen<number>('panic-restore', (count) => {
      announcement = `${t('palette.panic')} (${count})`;
    }).then((fn) => unlisteners.push(fn));
    void listen<unknown>('recovery-event', () => {
      announcement = t('status.safeMode');
    }).then((fn) => unlisteners.push(fn));

    window.addEventListener('keydown', onKeydown);
    return () => {
      cancelled = true;
      window.removeEventListener('keydown', onKeydown);
      unlisteners.forEach((fn) => fn());
    };
  });
</script>

<div class="shell">
  <Nav bind:section />
  <main class="content">
    {#if safeMode}
      <div class="banner" role="alert">
        <span>{t('status.safeMode')}</span>
        <button class="banner-button" onclick={clearSafeMode} disabled={clearingSafeMode}>{t('status.clearSafeMode')}</button>
      </div>
    {/if}
    {#key section}
      <div class="page"><Page /></div>
    {/key}
  </main>
  <footer class="statusbar">
    <button class="theme-toggle" onclick={cycleTheme} aria-label="{t('status.theme')}: {label}">
      {t('status.theme')}: <span class="theme-value">{label}</span>
    </button>
    <span class="status-note">
      <button class="palette-link" onclick={() => (paletteOpen = true)}>{t('status.palette')}</button>
      {#if reducedMotion} · {t('status.reducedMotion')}{/if}
      {#if panicMessage} · {panicMessage}{/if}
    </span>
  </footer>
</div>

<p class="sr-live" aria-live="polite">{announcement}</p>

{#if paletteOpen}
  <div class="palette-backdrop" role="presentation" onclick={() => (paletteOpen = false)}>
    <div class="palette" role="dialog" aria-modal="true" aria-label={t('palette.title')} onclick={(e) => e.stopPropagation()}>
      <h2>{t('palette.title')}</h2>
      <input
        class="palette-input"
        aria-label={t('palette.placeholder')}
        placeholder={t('palette.placeholder')}
        bind:value={paletteQuery}
        oninput={() => (paletteIndex = 0)}
      />
      {#if filtered.length === 0}
        <p class="palette-empty">{t('palette.empty')}</p>
      {:else}
        <ul class="palette-list" role="listbox">
          {#each filtered as command, index (command.id)}
            <li>
              <button
                class="palette-item {index === paletteIndex ? 'selected' : ''}"
                role="option"
                aria-selected={index === paletteIndex}
                onclick={command.run}
              >
                <span>{command.label}</span>
                <span class="palette-group">{command.group}</span>
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  </div>
{/if}

<style>
  .shell { display: grid; grid-template-columns: 216px 1fr; grid-template-rows: 1fr 36px; height: 100%; background: var(--bg-base); color: var(--ink-primary); }
  .content { grid-column: 2; grid-row: 1; overflow: auto; padding: var(--space-6) var(--space-7); }
  .page { animation: page-in var(--motion-medium) both; }
  .banner { display: flex; align-items: center; justify-content: space-between; gap: var(--space-4); margin-bottom: var(--space-5); padding: var(--space-3) var(--space-4); border: var(--rule-width) solid var(--danger); font-size: var(--text-sm); }
  .banner-button, .palette-link { border: none; background: none; color: var(--ink-primary); font-size: var(--text-xs); }
  .banner-button { padding: var(--space-1) var(--space-3); border: var(--rule-width) solid var(--rule); white-space: nowrap; }
  .statusbar { grid-column: 1 / -1; grid-row: 2; display: flex; align-items: center; justify-content: space-between; padding: 0 var(--space-4); border-top: var(--rule-width) solid var(--rule); font-size: var(--text-xs); color: var(--ink-secondary); }
  .theme-toggle { padding: var(--space-1) 0; color: var(--ink-secondary); border: none; background: none; }
  .theme-toggle:hover, .palette-link:hover { color: var(--ink-primary); }
  .theme-value { color: var(--ink-primary); }
  .status-note { color: var(--ink-secondary); }
  .sr-live { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); }
  button:focus-visible, input:focus-visible, select:focus-visible { outline: 2px solid var(--ink-primary); outline-offset: 2px; }
  .palette-backdrop { position: fixed; inset: 0; background: var(--bg-base); opacity: 0.92; display: flex; justify-content: center; align-items: flex-start; padding-top: 12vh; z-index: 10; }
  .palette { width: min(560px, 92vw); border: var(--rule-width) solid var(--ink-secondary); background: var(--bg-base); padding: var(--space-4); }
  .palette h2 { font-family: var(--font-display); font-size: var(--text-md); font-weight: 500; margin-bottom: var(--space-3); }
  .palette-input { width: 100%; border: var(--rule-width) solid var(--rule); background: var(--bg-base); color: var(--ink-primary); padding: var(--space-2); font-size: var(--text-sm); }
  .palette-list { list-style: none; margin: var(--space-3) 0 0; padding: 0; max-height: 50vh; overflow: auto; }
  .palette-item { width: 100%; display: flex; justify-content: space-between; gap: var(--space-3); padding: var(--space-2); background: none; border: none; color: var(--ink-primary); font-size: var(--text-sm); text-align: left; }
  .palette-item.selected { background: var(--bg-raised); border-left: var(--rule-width) solid var(--ink-primary); }
  .palette-group, .palette-empty { color: var(--ink-secondary); font-size: var(--text-xs); }
  @keyframes page-in { from { opacity: 0; } to { opacity: 1; } }
</style>
