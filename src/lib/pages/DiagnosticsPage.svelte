<script lang="ts">
  import PageHeader from '../components/PageHeader.svelte';
  import AppIcon from '../components/AppIcon.svelte';
  import { invoke, invokeOptional, type AudioSession, type BackendCapabilities, type RouteState } from '../api';
  import { humanize } from '../format';
  import { t } from '../i18n/en';

  interface LogEntry { timestamp_ms: number; level: 'info' | 'warn' | 'error'; source: string; message: string; details?: Record<string, string> }
  interface BundleEntry { name: string; description: string; content: string }
  interface Bundle { entries: BundleEntry[] }
  interface HealthStep { name: string; passed: boolean; message: string }
  interface HealthReport { passed: boolean; failed_step: string | null; steps: HealthStep[] }
  interface SystemInfo { audinium_version: string; windows_version: string; build_tested: boolean }

  type Tab = 'logs' | 'bundle' | 'health';
  const TABS: Tab[] = ['logs', 'bundle', 'health'];

  let tab = $state<Tab>('logs');
  let severity = $state('all');
  let search = $state('');
  let logs = $state<LogEntry[]>([]);
  let loadingLogs = $state(true);
  let bundle = $state<Bundle | null>(null);
  let bundlePath = $state('');
  let bundleSaved = $state('');
  let savingBundle = $state(false);
  let health = $state<HealthReport | null>(null);
  let runningHealth = $state(false);
  let system = $state<SystemInfo | null>(null);
  let backendCapabilities = $state<BackendCapabilities | null>(null);
  let routes = $state<RouteState[]>([]);
  let sessions = $state<AudioSession[]>([]);
  let error = $state('');

  function sessionForRoute(route: RouteState): AudioSession | undefined {
    return sessions.find((session) =>
      session.identity.executable.toLowerCase() === route.app.executable.toLowerCase() &&
      (!session.identity.publisher || !route.app.publisher ||
        session.identity.publisher.toLowerCase() === route.app.publisher.toLowerCase()),
    );
  }

  async function loadLogs(): Promise<void> {
    loadingLogs = true;
    try {
      logs = (await invoke<LogEntry[]>('get_logs', { filter: severity, search: search || null, limit: 300 })) ?? [];
      error = '';
    } catch (e) {
      error = String(e);
      logs = [];
    } finally {
      loadingLogs = false;
    }
  }

  async function reviewBundle(): Promise<void> {
    try {
      bundle = await invoke<Bundle>('review_diagnostics_bundle');
      error = '';
    } catch (e) {
      error = String(e);
    }
  }

  async function saveBundle(): Promise<void> {
    const path = bundlePath.trim();
    if (!path || savingBundle) return;
    savingBundle = true;
    try {
      const names = await invoke<string[]>('save_diagnostics_bundle', { path });
      bundleSaved = names.length > 0 ? `${t('diag.bundleSaved')} ${names.join(', ')}` : t('diag.bundleSaved');
      error = '';
    } catch (e) {
      bundleSaved = '';
      error = String(e);
    } finally {
      savingBundle = false;
    }
  }

  async function runHealth(): Promise<void> {
    runningHealth = true;
    try {
      health = await invoke<HealthReport>('run_diagnostics_health');
      error = '';
    } catch (e) {
      error = String(e);
    } finally {
      runningHealth = false;
    }
  }

  function selectTab(next: Tab): void {
    tab = next;
    error = '';
    if (next === 'logs') void loadLogs();
    if (next === 'bundle') void reviewBundle();
    if (next === 'health' && !health) void runHealth();
  }

  function onTabKeydown(event: KeyboardEvent): void {
    if (event.key !== 'ArrowRight' && event.key !== 'ArrowLeft') return;
    event.preventDefault();
    const index = TABS.indexOf(tab);
    const step = event.key === 'ArrowRight' ? 1 : -1;
    selectTab(TABS[(index + step + TABS.length) % TABS.length]);
    requestAnimationFrame(() => {
      const active = document.querySelector<HTMLButtonElement>('[role="tab"][aria-selected="true"]');
      active?.focus();
    });
  }

  $effect(() => {
    void invokeOptional<SystemInfo>('get_system_info').then((s) => (system = s));
    void invokeOptional<BackendCapabilities>('get_backend_capabilities')
      .then((capabilities) => (backendCapabilities = capabilities));
    void invokeOptional<RouteState[]>('list_routes').then((r) => (routes = r ?? []));
    void invokeOptional<AudioSession[]>('list_sessions').then((items) => (sessions = items ?? []));
    void loadLogs();
  });
</script>

<PageHeader title={t('diag.title')} subtitle={t('diag.subtitle')} />
{#if system && !system.build_tested}
  <div class="warning" role="status">{t('diag.untested')} ({system.windows_version})</div>
{/if}
<div class="tabs" role="tablist" aria-label={t('diag.title')} tabindex="-1" onkeydown={onTabKeydown}>
  <button id="tab-logs" class="tab" role="tab" aria-selected={tab === 'logs'} aria-controls="panel-logs" tabindex={tab === 'logs' ? 0 : -1} onclick={() => selectTab('logs')}>{t('diag.logs')}</button>
  <button id="tab-bundle" class="tab" role="tab" aria-selected={tab === 'bundle'} aria-controls="panel-bundle" tabindex={tab === 'bundle' ? 0 : -1} onclick={() => selectTab('bundle')}>{t('diag.bundle')}</button>
  <button id="tab-health" class="tab" role="tab" aria-selected={tab === 'health'} aria-controls="panel-health" tabindex={tab === 'health' ? 0 : -1} onclick={() => selectTab('health')}>{t('diag.health')}</button>
</div>
{#if error}<p class="error" role="alert">{error}</p>{/if}

{#if tab === 'logs'}
  <div id="panel-logs" role="tabpanel" aria-labelledby="tab-logs">
    <div class="toolbar">
      <label for="sev">{t('diag.severity')}</label>
      <select id="sev" class="control" bind:value={severity} onchange={loadLogs}>
        <option value="all">{t('diag.all')}</option>
        <option value="info">{t('diag.info')}</option>
        <option value="warn">{t('diag.warn')}</option>
        <option value="error">{t('diag.error')}</option>
      </select>
      <label for="search">{t('diag.search')}</label>
      <input id="search" class="control" bind:value={search} onkeydown={(e) => { if (e.key === 'Enter') void loadLogs(); }} />
      <button class="control" onclick={loadLogs}>{t('diag.refresh')}</button>
    </div>
    {#if loadingLogs}
      <p class="hint">{t('diag.loadingLogs')}</p>
    {:else if logs.length === 0}
      <p class="hint">{t('diag.noLogs')}</p>
    {:else}
      <ul class="logs">
        {#each logs as entry, i (`${entry.timestamp_ms}-${entry.source}-${entry.message}-${i}`)}
          <li class={`log ${entry.level === 'error' ? 'error-line' : ''} ${entry.level === 'warn' ? 'warn-line' : ''}`}>
            <span class="time">{new Date(entry.timestamp_ms).toLocaleTimeString()}</span>
            <span class="level">{entry.level}</span>
            <span class="source">{entry.source}</span>
            <span>
              {entry.message}
              {#if entry.details && Object.keys(entry.details).length > 0}
                <small class="details">{Object.entries(entry.details).map(([key, value]) => `${key}=${value}`).join(' · ')}</small>
              {/if}
            </span>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
{:else if tab === 'bundle'}
  <div id="panel-bundle" role="tabpanel" aria-labelledby="tab-bundle">
    {#if !bundle}
      <p class="hint">{t('diag.bundleEmpty')}</p>
    {:else}
      <ul class="rows">
        {#each bundle.entries as entry (entry.name)}
          <li class="row">
            <code>{entry.name}</code>
            <span class="meta">{entry.description}</span>
          </li>
        {/each}
      </ul>
      <div class="toolbar">
        <label for="save-path">{t('diag.savePath')}</label>
        <input id="save-path" class="control path" bind:value={bundlePath} placeholder={t('diag.pathPlaceholder')} />
        <button class="control primary" onclick={saveBundle} disabled={!bundlePath.trim() || savingBundle}>{t('diag.saveBundle')}</button>
      </div>
      {#if bundleSaved}<p class="status" role="status">{bundleSaved}</p>{/if}
    {/if}
  </div>
{:else}
  <div id="panel-health" role="tabpanel" aria-labelledby="tab-health">
    <div class="toolbar">
      <button class="control primary" onclick={runHealth} disabled={runningHealth}>{runningHealth ? t('diag.running') : t('diag.runHealth')}</button>
    </div>
    {#if health}
      <p class={`status ${!health.passed ? 'error' : ''}`} role="status">
        {health.passed ? t('diag.healthPassed') : `${t('diag.healthFailed')}: ${health.failed_step ? humanize(health.failed_step) : ''}`}
      </p>
      <ul class="rows">
        {#each health.steps as step (step.name)}
          <li class="row">
            <span class="name">{humanize(step.name)}</span>
            <span class={`meta ${!step.passed ? 'error' : ''}`}>{step.passed ? t('diag.stepPassed') : t('diag.stepFailed')}</span>
            <span class="meta">{step.message}</span>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
{/if}

<section class="latency">
  <h2>{t('diag.latency')}</h2>
  {#if backendCapabilities?.latency_is_estimate}
    <p class="hint">{t('diag.latencyEstimateNote')}</p>
  {/if}
  {#if routes.length === 0}
    <p class="hint">{t('diag.noRoutes')}</p>
  {:else}
    <ul class="rows">
      <li class="row head">
        <span class="meta">{t('diag.latencyApp')}</span>
        <span class="meta">{t('diag.routeStatus')}</span>
        <span class="meta">{backendCapabilities?.latency_is_estimate ? t('diag.bufferedEstimate') : t('diag.latencyValue')}</span>
        <span class="meta">{t('diag.dropouts')}</span>
      </li>
      {#each routes as route (`${route.app.executable}|${route.app.publisher ?? ''}`)}
        <li class="row route">
          <span class="name route-name">
            <AppIcon identity={route.app} pid={sessionForRoute(route)?.pid} size="small" />
            <span>{humanize(route.app.executable)}</span>
          </span>
          <span class="meta">{route.active ? t('diag.active') : t('diag.inactive')}</span>
          <span class="meta">{route.latency_ms != null ? `${route.latency_ms.toFixed(1)} ms` : '—'}</span>
          <span class="meta">{t('diag.notReported')}</span>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .tabs, .toolbar { display: flex; gap: var(--space-3); align-items: center; margin-top: var(--space-4); flex-wrap: wrap; font-size: var(--text-sm); }
  .tab { min-height: 34px; padding: var(--space-1) var(--space-3); border: var(--rule-width) solid var(--rule); border-bottom: 2px solid transparent; background: var(--bg-base); color: var(--ink-secondary); font-size: var(--text-sm); border-radius: var(--radius-sm); transition: color var(--motion-fast) ease, background-color var(--motion-fast) ease; }
  .tab:hover { color: var(--ink-primary); background: var(--bg-raised); }
  .tab[aria-selected='true'] { color: var(--ink-primary); border-color: var(--accent-live); background: var(--accent-soft); }
  .warning { margin-top: var(--space-4); padding: var(--space-2) var(--space-3); border: var(--rule-width) solid var(--rule); border-left: 3px solid var(--accent-live); border-radius: var(--radius-sm); background: var(--bg-raised); color: var(--ink-primary); font-size: var(--text-sm); }
  .error { color: var(--danger); }
  .hint, .meta { color: var(--ink-secondary); font-size: var(--text-sm); }
  .status { margin-top: var(--space-3); font-size: var(--text-sm); }
  .path { min-width: 280px; flex: 1; max-width: 460px; }
  .logs, .rows { list-style: none; margin: var(--space-4) 0 0; padding: 0; }
  .log { display: grid; grid-template-columns: 90px 50px 100px 1fr; gap: var(--space-2); padding: var(--space-2) var(--space-3); border-top: var(--rule-width) solid var(--rule); font-size: var(--text-xs); }
  .log:first-child { border-top-left-radius: var(--radius-sm); border-top-right-radius: var(--radius-sm); }
  .log.error-line { color: var(--danger); }
  .log.warn-line { color: var(--ink-primary); }
  .time, .source { color: var(--ink-secondary); }
  .details { display: block; overflow-wrap: anywhere; color: var(--ink-secondary); }
  .row { display: grid; grid-template-columns: 1fr 1fr 1fr; gap: var(--space-3); padding: var(--space-2) var(--space-3); border-top: var(--rule-width) solid var(--rule); font-size: var(--text-sm); }
  .latency .row.route, .latency .row.head { grid-template-columns: 1fr 1fr 1fr 1fr; }
  .row.head { border-top: none; padding-bottom: 0; }
  .name { font-family: var(--font-display); }
  .route-name { display: flex; min-width: 0; align-items: center; gap: var(--space-2); }
  .route-name > span:last-child { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .latency { margin-top: var(--space-6); }
  .latency h2 { font-size: var(--text-lg); font-weight: 600; }
  @media (max-width: 760px) {
    .log { grid-template-columns: 78px 44px minmax(0, 1fr); }
    .log > span:last-child { grid-column: 1 / -1; }
    .latency .row.route, .latency .row.head { grid-template-columns: repeat(2, minmax(0, 1fr)); }
    .path { min-width: 0; max-width: 100%; flex-basis: 100%; }
  }
</style>
