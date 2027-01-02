<script lang="ts">
  import { onMount, setContext } from 'svelte';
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
  import { hasTauri, invoke, invokeOptional, listen, type AppConfig, type RouteState } from './lib/api';
  import { humanize } from './lib/format';
  import { t, type StringKey } from './lib/i18n/en';

  interface UiContext {
    readonly themeOverride: ThemeOverride;
    setTheme: (next: ThemeOverride) => void;
  }

  let section = $state<SectionId>('apps');
  let override = $state<ThemeOverride>('system');
  let systemTheme = $state<Theme>('dark');
  let reducedMotion = $state(false);
  let safeMode = $state(false);
  let clearingSafeMode = $state(false);
  let paletteOpen = $state(false);
  let paletteQuery = $state('');
  let paletteIndex = $state(0);
  let paletteInput = $state<HTMLInputElement | undefined>();
  let paletteTrigger: HTMLElement | null = null;
  let announcement = $state('');
  let panicMessage = $state('');
  let backendName = $state('');
  let backendStatus = $state<'checking' | 'available' | 'unavailable' | 'preview'>('checking');
  let routedCount = $state(0);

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

  function backendLabel(name: string): string {
    if (name === 'capture_render') return t('settings.backendCapture');
    if (name === 'policy_config') return t('settings.backendPolicy');
    return humanize(name);
  }

  async function refreshEngine(): Promise<void> {
    const [name, routes] = await Promise.all([
      invokeOptional<string>('get_backend_name'),
      invokeOptional<RouteState[]>('list_routes'),
    ]);
    if (name) {
      backendName = name;
      backendStatus = 'available';
    } else {
      backendName = '';
      backendStatus = hasTauri() ? 'unavailable' : 'preview';
    }
    if (routes) routedCount = routes.filter((route) => route.active).length;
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
      await refreshEngine();
    } catch (error) {
      panicMessage = String(error);
    }
  }

  async function persistConfigTheme(next: ThemeOverride): Promise<void> {
    const config = await invokeOptional<AppConfig>('get_config');
    if (config && config.theme !== next) {
      config.theme = next;
      await invokeOptional('set_config', { config });
    }
  }

  function setTheme(next: ThemeOverride): void {
    override = next;
    saveThemeOverride(next);
    announcement = `${t('status.theme')}: ${themeOverrideLabel(next)}`;
    void persistConfigTheme(next);
  }

  function cycleTheme(): void {
    setTheme(nextThemeOverride(override));
  }

  setContext<UiContext>('audinium-ui', {
    get themeOverride() {
      return override;
    },
    setTheme,
  });

  function go(target: SectionId): void {
    section = target;
    closePalette();
    announcement = t(`nav.${target}` as StringKey);
  }

  function openPalette(): void {
    paletteTrigger = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    paletteQuery = '';
    paletteIndex = 0;
    paletteOpen = true;
  }

  function closePalette(): void {
    if (!paletteOpen) return;
    paletteOpen = false;
    const trigger = paletteTrigger;
    paletteTrigger = null;
    trigger?.focus();
  }

  interface Command {
    id: string;
    label: string;
    group: string;
    run: () => void;
  }

  let commands = $derived<Command[]>([
    ...(['apps', 'devices', 'profiles', 'diagnostics', 'settings'] as SectionId[]).map((id) => ({
      id: `go-${id}`,
      label: t(`nav.${id}` as StringKey),
      group: t('palette.navigation'),
      run: () => go(id),
    })),
    { id: 'panic', label: t('palette.panic'), group: t('palette.actions'), run: () => { closePalette(); void panicRestore(); } },
    { id: 'clear-safe', label: t('palette.clearSafeMode'), group: t('palette.actions'), run: () => { closePalette(); void clearSafeMode(); } },
    { id: 'theme', label: t('palette.theme'), group: t('palette.actions'), run: cycleTheme },
  ]);

  let filtered = $derived(
    commands.filter((c) => c.label.toLowerCase().includes(paletteQuery.trim().toLowerCase())),
  );
  let activeOptionId = $derived(
    filtered[paletteIndex] ? `palette-option-${filtered[paletteIndex].id}` : undefined,
  );

  function onKeydown(event: KeyboardEvent): void {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
      event.preventDefault();
      if (paletteOpen) closePalette();
      else openPalette();
      return;
    }
    if (!paletteOpen) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      closePalette();
    } else if (event.key === 'ArrowDown') {
      event.preventDefault();
      paletteIndex = Math.min(paletteIndex + 1, Math.max(0, filtered.length - 1));
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      paletteIndex = Math.max(paletteIndex - 1, 0);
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

  $effect(() => {
    if (paletteOpen) paletteInput?.focus();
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
    // The config file is the source of truth for the theme. A fresh browser
    // preview has no config, so the local stored override stays.
    void invokeOptional<AppConfig>('get_config').then((config) => {
      if (cancelled || !config) return;
      const stored = loadThemeOverride();
      if (stored === 'system' && (config.theme === 'dark' || config.theme === 'light' || config.theme === 'system')) {
        override = config.theme;
      }
    });
    void readSystemAppearance().then((appearance) => {
      if (cancelled) return;
      systemTheme = appearance.theme;
      if (params.get('reducedMotion') === null) reducedMotion = appearance.reduced_motion;
    });

    const unlisteners: Array<() => void> = [];
    void listen<number>('panic-restore', (count) => {
      announcement = `${t('palette.panic')} (${count})`;
      void refreshEngine();
    }).then((fn) => unlisteners.push(fn));
    void listen<unknown>('recovery-event', () => {
      announcement = t('status.safeMode');
      void refreshEngine();
    }).then((fn) => unlisteners.push(fn));
    void listen<unknown>('route-event', () => void refreshEngine()).then((fn) => unlisteners.push(fn));
    void listen<unknown>('profile-switched', () => void refreshEngine()).then((fn) => unlisteners.push(fn));

    void refreshEngine();
    const engineTimer = window.setInterval(() => void refreshEngine(), 2000);

    window.addEventListener('keydown', onKeydown);
    return () => {
      cancelled = true;
      window.clearInterval(engineTimer);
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
        <button class="control banner-button" onclick={clearSafeMode} disabled={clearingSafeMode}>{t('status.clearSafeMode')}</button>
      </div>
    {/if}
    {#key section}
      <div class="page"><Page /></div>
    {/key}
  </main>
  <footer class="statusbar">
    <span class="status-left">
      <button class="control ghost theme-toggle" onclick={cycleTheme} aria-label="{t('status.theme')}: {label}">
        {t('status.theme')}: <span class="theme-value">{label}</span>
      </button>
      <span class="status-engine" role="status">
        <span class={{ 'status-signal': true, connected: backendStatus === 'available', unavailable: backendStatus === 'unavailable' }} aria-hidden="true"></span>
        {#if backendStatus === 'available'}
          {t('status.engine')}: {backendLabel(backendName)}{#if routedCount > 0} · {t('status.routedCount', { count: routedCount })}{/if}
        {:else if backendStatus === 'unavailable'}
          {t('status.engineUnavailable')}
        {:else if backendStatus === 'preview'}
          {t('status.browserPreview')}
        {:else}
          {t('status.engineLoading')}
        {/if}
      </span>
    </span>
    <span class="status-note">
      <button class="control ghost palette-link" onclick={openPalette}>{t('status.palette')}</button>
      {#if reducedMotion} · {t('status.reducedMotion')}{/if}
      {#if panicMessage} · {panicMessage}{/if}
    </span>
  </footer>
</div>

<p class="sr-live" aria-live="polite">{announcement}</p>

{#if paletteOpen}
  <div class="palette-backdrop" role="presentation" onclick={(e) => { if (e.target === e.currentTarget) closePalette(); }}>
    <div class="palette" role="dialog" aria-modal="true" tabindex="-1" aria-label={t('palette.title')}>
      <h2>{t('palette.title')}</h2>
      <input
        bind:this={paletteInput}
        class="control palette-input"
        role="combobox"
        aria-expanded="true"
        aria-controls="palette-list"
        aria-activedescendant={activeOptionId}
        aria-label={t('palette.placeholder')}
        placeholder={t('palette.placeholder')}
        bind:value={paletteQuery}
        oninput={() => (paletteIndex = 0)}
      />
      {#if filtered.length === 0}
        <p class="palette-empty">{t('palette.empty')}</p>
      {:else}
        <ul id="palette-list" class="palette-list" role="listbox">
          {#each filtered as command, index (command.id)}
            <li role="presentation">
              <button
                id="palette-option-{command.id}"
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
  .shell { display: grid; grid-template-columns: 248px minmax(0, 1fr); grid-template-rows: minmax(0, 1fr) 42px; height: 100%; background: var(--bg-base); color: var(--ink-primary); }
  .content { grid-column: 2; grid-row: 1; min-width: 0; overflow: auto; padding: clamp(24px, 3.5vw, 52px); background: var(--bg-base); }
  .page { animation: page-in var(--motion-medium) both; }
  .banner { display: flex; align-items: center; justify-content: space-between; gap: var(--space-4); margin-bottom: var(--space-5); padding: var(--space-3) var(--space-4); border: var(--rule-width) solid var(--danger); border-left-width: 3px; border-radius: var(--radius-sm); background: var(--bg-raised); font-size: var(--text-sm); }
  .banner-button { white-space: nowrap; }
  .statusbar { grid-column: 1 / -1; grid-row: 2; display: flex; align-items: center; justify-content: space-between; gap: var(--space-4); padding: 0 var(--space-4); border-top: var(--rule-width) solid var(--rule); background: var(--bg-raised); font-size: var(--text-xs); color: var(--ink-secondary); }
  .status-left { display: flex; align-items: center; gap: var(--space-2); min-width: 0; }
  .theme-toggle, .palette-link { min-height: 26px; padding: 0 var(--space-2); font-size: var(--text-xs); color: var(--ink-secondary); white-space: nowrap; }
  .theme-toggle:hover, .palette-link:hover { color: var(--ink-primary); }
  .theme-value { color: var(--ink-primary); }
  .status-engine { display: inline-flex; align-items: center; gap: var(--space-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .status-signal { width: 7px; height: 7px; flex: 0 0 auto; border: 1px solid var(--ink-secondary); border-radius: 50%; }
  .status-signal.connected { border-color: var(--accent-live); background: var(--accent-live); }
  .status-signal.unavailable { border-color: var(--danger); background: var(--danger); }
  .status-engine, .status-note { font-family: var(--font-mono); font-size: 0.68rem; }
  .status-note { color: var(--ink-secondary); white-space: nowrap; }
  .sr-live { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); }
  .palette-backdrop { position: fixed; inset: 0; background: rgba(3, 7, 12, 0.76); backdrop-filter: blur(7px); display: flex; justify-content: center; align-items: flex-start; padding-top: 12vh; z-index: 10; }
  .palette { width: min(560px, 92vw); border: var(--rule-width) solid var(--rule); border-radius: var(--radius-md); background: var(--bg-raised); padding: var(--space-4); }
  .palette h2 { font-size: var(--text-md); font-weight: 600; margin-bottom: var(--space-3); }
  .palette-input { width: 100%; }
  .palette-list { list-style: none; margin: var(--space-3) 0 0; padding: 0; max-height: 50vh; overflow: auto; }
  .palette-item { width: 100%; display: flex; justify-content: space-between; gap: var(--space-3); padding: var(--space-2); background: none; border: none; border-left: 2px solid transparent; color: var(--ink-primary); font-size: var(--text-sm); text-align: left; }
  .palette-item:hover { background: var(--bg-raised); }
  .palette-item.selected { background: var(--accent-soft); border-left-color: var(--accent-live); }
  .palette-group, .palette-empty { color: var(--ink-secondary); font-size: var(--text-xs); }
  @keyframes page-in { from { opacity: 0; } to { opacity: 1; } }
  @media (max-width: 720px) {
    .shell { grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr) auto; }
    .content { grid-column: 1; grid-row: 2; padding: var(--space-4); }
    .statusbar { grid-column: 1; grid-row: 3; min-height: 42px; flex-wrap: wrap; align-items: flex-start; padding: var(--space-2) var(--space-3); }
    .status-left { flex-wrap: wrap; }
    .status-engine { white-space: normal; }
    .status-note { display: flex; align-items: center; flex-wrap: wrap; white-space: normal; }
  }
</style>
