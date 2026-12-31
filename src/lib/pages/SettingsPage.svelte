<script lang="ts">
  import PageHeader from '../components/PageHeader.svelte';
  import { invoke, invokeOptional, type AppConfig, type DeviceInfo } from '../api';
  import { t } from '../i18n/en';

  let config = $state<AppConfig | null>(null);
  let devices = $state<DeviceInfo[]>([]);
  let startWithWindows = $state(false);
  let configPath = $state('');
  let message = $state('');
  let error = $state('');
  let confirmReset = $state(false);

  async function refresh(): Promise<void> {
    config = await invokeOptional<AppConfig>('get_config');
    devices = (await invokeOptional<DeviceInfo[]>('list_devices')) ?? [];
    startWithWindows = (await invokeOptional<boolean>('get_start_with_windows')) ?? false;
  }

  function displayHotkey(binding: { modifiers: string[]; key: string } | undefined): string {
    if (!binding) return '';
    const mods = binding.modifiers.map((m) => m.charAt(0).toUpperCase() + m.slice(1));
    return [...mods, binding.key.toUpperCase()].join('+');
  }

  function parseHotkey(text: string, fallback: { modifiers: string[]; key: string }): { modifiers: string[]; key: string } {
    const parts = text.split('+').map((p) => p.trim()).filter(Boolean);
    if (parts.length < 2) return fallback;
    return { modifiers: parts.slice(0, -1).map((m) => m.toLowerCase()), key: parts[parts.length - 1] };
  }

  async function save(): Promise<void> {
    if (!config) return;
    try {
      config.start_with_windows = startWithWindows;
      await invoke('set_config', { config });
      await invoke('set_start_with_windows', { enabled: startWithWindows });
      message = t('settings.saved');
      error = '';
    } catch (e) {
      error = String(e);
      message = '';
    }
  }

  async function act(command: string, args?: Record<string, unknown>): Promise<AppConfig | null> {
    try {
      const updated = await invoke<AppConfig>(command, args);
      config = updated;
      error = '';
      return updated;
    } catch (e) {
      error = String(e);
      return null;
    }
  }

  async function reset(): Promise<void> {
    confirmReset = false;
    const updated = await act('reset_config');
    if (updated) message = t('settings.saved');
  }

  $effect(() => {
    void refresh();
    void invokeOptional<Record<string, unknown>>('get_config').then(() => {
      configPath = '%LOCALAPPDATA%\\Audinium\\config.json';
    });
  });
</script>

<PageHeader title={t('settings.title')} subtitle={t('settings.subtitle')} />
{#if !config}
  <p class="hint">{t('settings.saved')}</p>
{:else}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if message}<p class="status" role="status">{message}</p>{/if}

  <section class="group">
    <h2>{t('settings.theme')}</h2>
    <select class="control" aria-label={t('settings.theme')} bind:value={config.theme}>
      <option value="system">{t('settings.system')}</option>
      <option value="dark">{t('settings.dark')}</option>
      <option value="light">{t('settings.light')}</option>
    </select>
  </section>

  <section class="group">
    <h2>{t('settings.backend')}</h2>
    <select class="control" aria-label={t('settings.backend')} bind:value={config.backend}>
      <option value="capture_render">capture_render</option>
      <option value="policy_config">policy_config</option>
    </select>
    <label>{t('settings.safeThreshold')}
      <input class="control num" type="number" min="1" max="100" bind:value={config.safe_mode_threshold} />
    </label>
    <label>{t('settings.logRetention')}
      <input class="control num" type="number" min="0" bind:value={config.log_retention_days} />
    </label>
  </section>

  <section class="group">
    <h2>{t('settings.hotkeys')}</h2>
    <label>{t('settings.panicHotkey')}
      <input class="control" value={displayHotkey(config.hotkeys.panic_restore)}
        onchange={(e) => { config!.hotkeys.panic_restore = parseHotkey(e.currentTarget.value, config!.hotkeys.panic_restore); }} />
    </label>
    <label>{t('settings.paletteHotkey')}
      <input class="control" value={displayHotkey(config.hotkeys.command_palette)}
        onchange={(e) => { config!.hotkeys.command_palette = parseHotkey(e.currentTarget.value, config!.hotkeys.command_palette); }} />
    </label>
    <label>{t('settings.nextProfileHotkey')}
      <input class="control" value={displayHotkey(config.hotkeys.next_profile)}
        onchange={(e) => { config!.hotkeys.next_profile = parseHotkey(e.currentTarget.value, config!.hotkeys.next_profile); }} />
    </label>
  </section>

  <section class="group">
    <h2>{t('settings.notifications')}</h2>
    <label class="check"><input type="checkbox" bind:checked={config.notifications.device_changes} /> {t('settings.deviceChanges')}</label>
    <label class="check"><input type="checkbox" bind:checked={config.notifications.route_failures} /> {t('settings.routeFailures')}</label>
    <label class="check"><input type="checkbox" bind:checked={config.notifications.recovery_actions} /> {t('settings.recoveryActions')}</label>
  </section>

  <section class="group">
    <h2>{t('settings.tray')}</h2>
    <label class="check"><input type="checkbox" bind:checked={config.tray.close_to_tray} /> {t('settings.closeToTray')}</label>
    <label class="check"><input type="checkbox" bind:checked={config.tray.show_activity} /> {t('settings.trayActivity')}</label>
  </section>

  <section class="group">
    <h2>{t('settings.callMode')}</h2>
    <label class="check"><input type="checkbox" bind:checked={config.call_mode.enabled} /> {t('settings.callEnabled')}</label>
    <label>{t('settings.callHeadset')}
      <select class="control" bind:value={config.call_mode.headset_device_id}>
        <option value={null}>{t('devices.none')}</option>
        {#each devices as device (device.id)}
          <option value={device.id}>{device.name}</option>
        {/each}
      </select>
    </label>
    <label>{t('settings.callLower')}
      <input class="control num" type="number" min="0" max="1" step="0.05" bind:value={config.call_mode.lower_others_to} />
    </label>
    <label class="check"><input type="checkbox" bind:checked={config.call_mode.mute_others} /> {t('settings.callMute')}</label>
  </section>

  <section class="group">
    <h2>{t('settings.startWithWindows')}</h2>
    <label class="check"><input type="checkbox" bind:checked={startWithWindows} /> {t('settings.startWithWindows')}</label>
    <p class="hint">{t('settings.updates')}</p>
  </section>

  <div class="actions">
    <button class="control primary" onclick={save}>{t('settings.save')}</button>
    <button class="control" onclick={() => act('export_config', { path: `${configPath || 'audinium-config'}.export.json` })}>{t('settings.export')}</button>
    <button class="control" onclick={() => act('import_config', { path: `${configPath || 'audinium-config'}.export.json` })}>{t('settings.import')}</button>
    <button class="control" onclick={() => (confirmReset = true)}>{t('settings.reset')}</button>
    {#if confirmReset}
      <span class="confirm" role="alertdialog" aria-label={t('settings.reset')}>
        {t('settings.confirmReset')}
        <button class="control" onclick={reset}>{t('settings.reset')}</button>
        <button class="control" onclick={() => (confirmReset = false)}>{t('palette.navigation')}</button>
      </span>
    {/if}
  </div>
{/if}

<style>
  .group { margin-top: var(--space-5); padding-top: var(--space-3); border-top: var(--rule-width) solid var(--rule); display: flex; flex-direction: column; gap: var(--space-2); font-size: var(--text-sm); }
  .group h2 { font-family: var(--font-display); font-size: var(--text-md); font-weight: 500; }
  .group label { display: flex; gap: var(--space-3); align-items: center; flex-wrap: wrap; }
  .check { gap: var(--space-2) !important; }
  .control { border: var(--rule-width) solid var(--rule); background: var(--bg-base); color: var(--ink-primary); padding: var(--space-1) var(--space-3); font-size: var(--text-sm); border-radius: var(--radius-sm); }
  .num { width: 90px; }
  .control:focus-visible { outline: 2px solid var(--ink-primary); outline-offset: 2px; }
  .actions { display: flex; gap: var(--space-3); margin-top: var(--space-5); flex-wrap: wrap; align-items: center; }
  .primary { border-color: var(--ink-primary); }
  .hint { color: var(--ink-secondary); font-size: var(--text-xs); }
  .error { color: var(--danger); font-size: var(--text-sm); }
  .status { color: var(--ink-secondary); font-size: var(--text-sm); }
  .confirm { display: flex; gap: var(--space-2); align-items: center; font-size: var(--text-xs); }
</style>
