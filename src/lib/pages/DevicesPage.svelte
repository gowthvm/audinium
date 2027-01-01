<script lang="ts">
  import PageHeader from '../components/PageHeader.svelte';
  import { hasTauri, invoke, type DeviceInfo } from '../api';
  import { t } from '../i18n/en';

  let devices = $state<DeviceInfo[]>([]);
  let fallback = $state('');
  let loading = $state(true);
  let message = $state('');
  let error = $state('');

  async function refresh(): Promise<void> {
    try {
      devices = await invoke<DeviceInfo[]>('list_devices');
      error = '';
    } catch (e) {
      // Browser preview has no Tauri runtime; keep the empty state quiet there.
      if (hasTauri()) error = String(e);
    }
    loading = false;
  }

  function stateLabel(state: string): string {
    const key = `devices.${state}` as const;
    if (key === 'devices.active') return t('devices.active');
    if (key === 'devices.disabled') return t('devices.disabled');
    if (key === 'devices.unplugged') return t('devices.unplugged');
    return state;
  }

  async function saveFallback(): Promise<void> {
    try {
      await invoke('set_fallback_device', { request: { device_id: fallback || null } });
      message = t('devices.fallbackSaved');
      error = '';
    } catch (e) {
      message = '';
      error = String(e);
    }
  }

  $effect(() => {
    void refresh();
  });
</script>

<PageHeader title={t('devices.title')} subtitle={t('devices.subtitle')} />
<div class="fallback">
  <label for="fallback">{t('devices.fallback')}</label>
  <select id="fallback" class="control" bind:value={fallback} disabled={loading}>
    <option value="">{t('devices.none')}</option>
    {#each devices as device (device.id)}
      <option value={device.id}>{device.name}</option>
    {/each}
  </select>
  <button class="control primary" onclick={saveFallback} disabled={loading || devices.length === 0}>{t('devices.saveFallback')}</button>
  {#if message}<span role="status" class="status">{message}</span>{/if}
  {#if error}<span role="alert" class="error">{error}</span>{/if}
</div>
{#if loading}
  <p class="empty">{t('devices.loading')}</p>
{:else if error && devices.length === 0}
  <div class="empty">{t('devices.loadFailed')}</div>
{:else if devices.length === 0}
  <div class="empty">{t('devices.empty')}</div>
{:else}
  <ul class="rows">
    {#each devices as device (device.id)}
      <li class="row">
        <span class="name">{device.name}</span>
        <span class="meta">{stateLabel(device.state)}</span>
        <span>{#if device.is_default}<span class="badge">{t('devices.default')}</span>{/if}</span>
        <details class="id-details">
          <summary>{t('devices.deviceId')}</summary>
          <code class="id">{device.id}</code>
        </details>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .fallback { display: flex; gap: var(--space-3); align-items: center; margin-top: var(--space-5); flex-wrap: wrap; font-size: var(--text-sm); }
  .status { color: var(--ink-secondary); }
  .error { color: var(--danger); }
  .rows { display: grid; gap: var(--space-2); list-style: none; margin: var(--space-5) 0 0; padding: 0; }
  .row { display: grid; grid-template-columns: minmax(0, 1fr) 110px 80px; gap: var(--space-3); padding: var(--space-3) var(--space-4); border: var(--rule-width) solid var(--rule); border-radius: var(--radius-md); background: var(--bg-raised); align-items: baseline; }
  .name { font-family: var(--font-display); font-size: var(--text-md); }
  .meta { color: var(--ink-secondary); font-size: var(--text-xs); }
  .badge { color: var(--ink-primary); font-size: var(--text-xs); }
  .id { display: block; margin-top: var(--space-2); color: var(--ink-secondary); font-size: var(--text-xs); overflow-wrap: anywhere; font-family: ui-monospace, monospace; }
  .id-details { grid-column: 1 / -1; }
  .id-details summary { cursor: pointer; color: var(--ink-secondary); font-size: var(--text-xs); min-height: 24px; }
  .id-details summary:hover { color: var(--ink-primary); }
  .empty { margin-top: var(--space-5); color: var(--ink-secondary); font-size: var(--text-sm); }
  @media (max-width: 700px) {
    .fallback { align-items: stretch; }
    .fallback select { flex: 1; }
    .row { grid-template-columns: minmax(0, 1fr) auto; }
    .row > span:nth-child(3) { grid-column: 2; }
  }
</style>
