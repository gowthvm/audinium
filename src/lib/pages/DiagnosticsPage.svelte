<script lang="ts">
  import PageHeader from '../components/PageHeader.svelte';
  import { invoke, invokeOptional, type RouteState } from '../api';
  import { t } from '../i18n/en';

  interface LogEntry { timestamp_ms: number; level: 'info' | 'warn' | 'error'; source: string; message: string }
  interface BundleEntry { name: string; description: string; content: string }
  interface Bundle { entries: BundleEntry[] }
  interface HealthStep { name: string; passed: boolean; message: string }
  interface HealthReport { passed: boolean; failed_step: string | null; steps: HealthStep[] }
  interface SystemInfo { audinium_version: string; windows_version: string; build_tested: boolean }

  let tab = $state<'logs' | 'bundle' | 'health'>('logs');
  let severity = $state('all');
  let search = $state('');
  let logs = $state<LogEntry[]>([]);
  let bundle = $state<Bundle | null>(null);
  let bundlePath = $state('');
  let bundleSaved = $state('');
  let health = $state<HealthReport | null>(null);
  let system = $state<SystemInfo | null>(null);
  let routes = $state<RouteState[]>([]);
  let error = $state('');

  async function loadLogs(): Promise<void> {
    try {
      logs = (await invoke<LogEntry[]>('get_logs', { filter: severity, search: search || null, limit: 300 })) ?? [];
      error = '';
    } catch (e) {
      error = String(e);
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
    if (!bundlePath) return;
    try {
      const names = await invoke<string[]>('save_diagnostics_bundle', { path: bundlePath });
      bundleSaved = names.join(', ');
    } catch (e) {
      error = String(e);
    }
  }

  async function runHealth(): Promise<void> {
    try {
      health = await invoke<HealthReport>('run_diagnostics_health', { forcedFailure: null });
    } catch (e) {
      error = String(e);
    }
  }

  $effect(() => {
    void invokeOptional<SystemInfo>('get_system_info').then((s) => (system = s));
    void invokeOptional<RouteState[]>('list_routes').then((r) => (routes = r ?? []));
    void loadLogs();
  });
</script>

<PageHeader title={t('diag.title')} subtitle={t('diag.subtitle')} />
{#if system && !system.build_tested}
  <div class="warning" role="status">{t('diag.untested')} ({system.windows_version})</div>
{/if}
<div class="tabs" role="tablist">
  <button class="control" role="tab" aria-selected={tab === 'logs'} onclick={() => { tab = 'logs'; void loadLogs(); }}>{t('diag.logs')}</button>
  <button class="control" role="tab" aria-selected={tab === 'bundle'} onclick={() => { tab = 'bundle'; void reviewBundle(); }}>{t('diag.bundle')}</button>
  <button class="control" role="tab" aria-selected={tab === 'health'} onclick={() => { tab = 'health'; void runHealth(); }}>{t('diag.health')}</button>
</div>
{#if error}<p class="error" role="alert">{error}</p>{/if}

{#if tab === 'logs'}
  <div class="toolbar">
    <label for="sev">{t('diag.severity')}</label>
    <select id="sev" class="control" bind:value={severity} onchange={loadLogs}>
      <option value="all">{t('diag.all')}</option>
      <option value="info">{t('diag.info')}</option>
      <option value="warn">{t('diag.warn')}</option>
      <option value="error">{t('diag.error')}</option>
    </select>
    <label for="search">{t('diag.search')}</label>
    <input id="search" class="control" bind:value={search} />
    <button class="control" onclick={loadLogs}>{t('diag.refresh')}</button>
  </div>
  <ul class="logs">
    {#each logs as entry (`${entry.timestamp_ms}-${entry.source}-${entry.message}`)}
      <li class="log" class:error-line={entry.level === 'error'} class:warn-line={entry.level === 'warn'}>
        <span class="time">{new Date(entry.timestamp_ms).toLocaleTimeString()}</span>
        <span class="level">{entry.level}</span>
        <span class="source">{entry.source}</span>
        <span>{entry.message}</span>
      </li>
    {/each}
  </ul>
{:else if tab === 'bundle'}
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
      <input id="save-path" class="control" bind:value={bundlePath} />
      <button class="control" onclick={saveBundle}>{t('diag.saveBundle')}</button>
    </div>
    {#if bundleSaved}<p class="status" role="status">{bundleSaved}</p>{/if}
  {/if}
{:else}
  {#if health}
    <p class="status" role="status" class:error={!health.passed}>
      {health.passed ? t('diag.healthPassed') : `${t('diag.healthFailed')}: ${health.failed_step}`}
    </p>
    <ul class="rows">
      {#each health.steps as step (step.name)}
        <li class="row">
          <span class="name">{step.name}</span>
          <span class="meta">{step.passed ? 'PASS' : 'FAIL'}</span>
          <span class="meta">{step.message}</span>
        </li>
      {/each}
    </ul>
  {/if}
{/if}

<section class="latency">
  <h2>{t('diag.latency')}</h2>
  {#if routes.length === 0}
    <p class="hint">{t('diag.noRoutes')}</p>
  {:else}
    <ul class="rows">
      {#each routes as route (route.app.executable)}
        <li class="row">
          <span class="name">{route.app.executable}</span>
          <span class="meta">{route.latency_ms != null ? `${route.latency_ms.toFixed(1)} ms` : '—'}</span>
          <span class="meta">0</span>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .tabs, .toolbar { display: flex; gap: var(--space-3); align-items: center; margin-top: var(--space-4); flex-wrap: wrap; font-size: var(--text-sm); }
  .control { border: var(--rule-width) solid var(--rule); background: var(--bg-base); color: var(--ink-primary); padding: var(--space-1) var(--space-3); font-size: var(--text-sm); border-radius: var(--radius-sm); }
  .control[aria-selected='true'] { border-color: var(--ink-primary); }
  .control:focus-visible { outline: 2px solid var(--ink-primary); outline-offset: 2px; }
  .warning { margin-top: var(--space-4); padding: var(--space-2) var(--space-3); border: var(--rule-width) solid var(--danger); font-size: var(--text-sm); }
  .error { color: var(--danger); }
  .hint, .meta { color: var(--ink-secondary); font-size: var(--text-sm); }
  .status { margin-top: var(--space-3); font-size: var(--text-sm); }
  .logs, .rows { list-style: none; margin: var(--space-4) 0 0; padding: 0; }
  .log { display: grid; grid-template-columns: 90px 50px 100px 1fr; gap: var(--space-2); padding: var(--space-1) 0; border-top: var(--rule-width) solid var(--rule); font-size: var(--text-xs); }
  .log.error-line { color: var(--danger); }
  .log.warn-line { color: var(--ink-primary); }
  .time, .source { color: var(--ink-secondary); }
  .row { display: grid; grid-template-columns: 1fr 1fr 1fr; gap: var(--space-3); padding: var(--space-2) 0; border-top: var(--rule-width) solid var(--rule); font-size: var(--text-sm); }
  .name { font-family: var(--font-display); }
  .latency { margin-top: var(--space-6); }
  .latency h2 { font-family: var(--font-display); font-size: var(--text-lg); font-weight: 500; }
</style>
