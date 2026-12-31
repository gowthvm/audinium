<script lang="ts">
  import PageHeader from '../components/PageHeader.svelte';
  import { invoke, invokeOptional, type DeviceInfo } from '../api';
  import { t } from '../i18n/en';

  let devices = $state<DeviceInfo[]>([]);
  let fallback = $state('');
  let message = $state('');

  async function refresh(): Promise<void> {
    devices = (await invokeOptional<DeviceInfo[]>('list_devices')) ?? [];
  }

  async function saveFallback(): Promise<void> {
    try {
      await invoke('set_fallback_device', { request: { device_id: fallback || null } });
      message = t('devices.saveFallback');
    } catch (error) {
      message = String(error);
    }
  }

  $effect(() => {
    void refresh();
  });
</script>

<PageHeader title={t('devices.title')} subtitle={t('devices.subtitle')} />
<div class="fallback">
  <label for="fallback">{t('devices.fallback')}</label>
  <select id="fallback" class="control" bind:value={fallback}>
    <option value="">{t('devices.none')}</option>
    {#each devices as device (device.id)}
      <option value={device.id}>{device.name}</option>
    {/each}
  </select>
  <button class="control" onclick={saveFallback}>{t('devices.saveFallback')}</button>
  <span role="status" class="status">{message}</span>
</div>
{#if devices.length === 0}
  <div class="empty">{t('devices.empty')}</div>
{:else}
  <ul class="rows">
    {#each devices as device (device.id)}
      <li class="row">
        <span class="name">{device.name}</span>
        <span class="meta">{device.state}</span>
        {#if device.is_default}<span class="badge">{t('devices.default')}</span>{/if}
        <code class="id">{device.id}</code>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .fallback { display: flex; gap: var(--space-3); align-items: center; margin-top: var(--space-5); flex-wrap: wrap; font-size: var(--text-sm); }
  .control { border: var(--rule-width) solid var(--rule); background: var(--bg-base); color: var(--ink-primary); padding: var(--space-1) var(--space-3); font-size: var(--text-sm); border-radius: var(--radius-sm); }
  .control:focus-visible { outline: 2px solid var(--ink-primary); outline-offset: 2px; }
  .status { color: var(--ink-secondary); }
  .rows { list-style: none; margin: var(--space-5) 0 0; padding: 0; }
  .row { display: grid; grid-template-columns: 1fr 90px 80px; gap: var(--space-3); padding: var(--space-3) 0; border-top: var(--rule-width) solid var(--rule); align-items: baseline; }
  .name { font-family: var(--font-display); font-size: var(--text-md); }
  .meta, .id { color: var(--ink-secondary); font-size: var(--text-xs); }
  .id { grid-column: 1 / -1; overflow-wrap: anywhere; font-family: ui-monospace, monospace; }
  .badge { color: var(--ink-primary); font-size: var(--text-xs); }
  .empty { margin-top: var(--space-5); color: var(--ink-secondary); font-size: var(--text-sm); }
</style>
