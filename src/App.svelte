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

  let section = $state<SectionId>('apps');
  let override = $state<ThemeOverride>('system');
  let systemTheme = $state<Theme>('dark');
  let reducedMotion = $state(false);
  let safeMode = $state(false);
  let clearingSafeMode = $state(false);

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

  $effect(() => {
    if (typeof document !== 'undefined') {
      applyDocumentAppearance(theme, reducedMotion);
    }
  });

  async function clearSafeMode(): Promise<void> {
    clearingSafeMode = true;
    try {
      const hasTauri =
        typeof (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ !==
        'undefined';
      if (hasTauri) {
        const { invoke } = await import('@tauri-apps/api/core');
        await invoke('clear_safe_mode_state');
      }
      safeMode = false;
    } finally {
      clearingSafeMode = false;
    }
  }

  function cycleTheme(): void {
    override = nextThemeOverride(override);
    saveThemeOverride(override);
  }

  onMount(() => {
    override = loadThemeOverride();

    // Optional preview override used for design screenshots.
    const params = new URLSearchParams(window.location.search);
    const preview = params.get('theme');
    if (preview === 'dark' || preview === 'light') {
      override = preview;
    }
    const previewMotion = params.get('reducedMotion');
    if (previewMotion === '1') {
      reducedMotion = true;
    }

    let cancelled = false;
    const hasTauri =
      typeof (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ !==
      'undefined';
    if (hasTauri) {
      import('@tauri-apps/api/core')
        .then(({ invoke }) => invoke<{ safe_mode: boolean }>('get_startup_state'))
        .then((state) => {
          if (!cancelled) safeMode = state.safe_mode;
        })
        .catch(() => undefined);
    }
    readSystemAppearance().then((appearance) => {
      if (cancelled) return;
      systemTheme = appearance.theme;
      if (previewMotion === null) reducedMotion = appearance.reduced_motion;
    });

    const mqLight = window.matchMedia('(prefers-color-scheme: light)');
    const mqReduce = window.matchMedia('(prefers-reduced-motion: reduce)');
    const onLightChange = (e: MediaQueryListEvent) => {
      systemTheme = e.matches ? 'light' : 'dark';
    };
    const onReduceChange = (e: MediaQueryListEvent) => {
      reducedMotion = e.matches;
    };
    mqLight.addEventListener('change', onLightChange);
    mqReduce.addEventListener('change', onReduceChange);

    return () => {
      cancelled = true;
      mqLight.removeEventListener('change', onLightChange);
      mqReduce.removeEventListener('change', onReduceChange);
    };
  });
</script>

<div class="shell">
  <Nav bind:section />
  <main class="content">
    {#if safeMode}
      <div class="banner" role="alert">
        <span>Safe mode is active. Routing is disabled after repeated abnormal exits.</span>
        <button class="banner-button" onclick={clearSafeMode} disabled={clearingSafeMode}>
          Clear safe mode
        </button>
      </div>
    {/if}
    {#key section}
      <div class="page">
        <Page />
      </div>
    {/key}
  </main>
  <footer class="statusbar">
    <button class="theme-toggle" onclick={cycleTheme} aria-label="Theme: {label}">
      Theme: <span class="theme-value">{label}</span>
    </button>
    <span class="status-note">
      {#if reducedMotion}Reduced motion{/if}
    </span>
  </footer>
</div>

<style>
  .shell {
    display: grid;
    grid-template-columns: 216px 1fr;
    grid-template-rows: 1fr 36px;
    height: 100%;
    background: var(--bg-base);
    color: var(--ink-primary);
  }

  .content {
    grid-column: 2;
    grid-row: 1;
    overflow: auto;
    padding: var(--space-6) var(--space-7);
  }

  .page {
    animation: page-in var(--motion-medium) both;
  }

  .banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
    margin-bottom: var(--space-5);
    padding: var(--space-3) var(--space-4);
    border: var(--rule-width) solid var(--danger);
    font-size: var(--text-sm);
    color: var(--ink-primary);
  }

  .banner-button {
    padding: var(--space-1) var(--space-3);
    border: var(--rule-width) solid var(--rule);
    color: var(--ink-primary);
    font-size: var(--text-xs);
    white-space: nowrap;
  }

  .banner-button:hover {
    border-color: var(--ink-primary);
  }

  .statusbar {
    grid-column: 1 / -1;
    grid-row: 2;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 var(--space-4);
    border-top: var(--rule-width) solid var(--rule);
    font-size: var(--text-xs);
    color: var(--ink-secondary);
  }

  .theme-toggle {
    padding: var(--space-1) 0;
    color: var(--ink-secondary);
  }

  .theme-toggle:hover {
    color: var(--ink-primary);
  }

  .theme-value {
    color: var(--ink-primary);
  }

  .status-note {
    color: var(--ink-secondary);
  }

  @keyframes page-in {
    from {
      opacity: 0;
    }
    to {
      opacity: 1;
    }
  }
</style>
