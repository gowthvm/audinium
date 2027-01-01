<script lang="ts">
  import { getContext } from 'svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import { invoke, invokeOptional, type AppConfig, type DeviceInfo } from '../api';
  import { displayHotkey } from '../format';
  import type { ThemeOverride } from '../theme';
  import { t } from '../i18n/en';

  interface UiContext {
    readonly themeOverride: ThemeOverride;
    setTheme: (next: ThemeOverride) => void;
  }

  type HotkeyField = 'panic_restore' | 'command_palette' | 'next_profile';

  const themeUi = getContext<UiContext | undefined>('audinium-ui');

  let config = $state<AppConfig | null>(null);
  let devices = $state<DeviceInfo[]>([]);
  let startWithWindows = $state(false);
  let loading = $state(true);
  let saving = $state(false);
  let snapshot = $state('');
  let filePath = $state('');
  let message = $state('');
  let error = $state('');
  let confirmReset = $state(false);
  let recording = $state<HotkeyField | null>(null);
  let hotkeyError = $state('');

  let dirty = $derived(config !== null && JSON.stringify([config, startWithWindows]) !== snapshot);
  let themeValue = $derived(themeUi?.themeOverride ?? config?.theme ?? 'system');

  function capture(): void {
    snapshot = JSON.stringify([config, startWithWindows]);
  }

  function normalize(next: AppConfig): AppConfig {
    if (next.call_mode.headset_device_id === undefined) next.call_mode.headset_device_id = null;
    return next;
  }

  function applyConfig(next: AppConfig): void {
    config = normalize(next);
    startWithWindows = config.start_with_windows;
    capture();
  }

  async function refresh(): Promise<void> {
    const [loaded, deviceList, startup] = await Promise.all([
      invokeOptional<AppConfig>('get_config'),
      invokeOptional<DeviceInfo[]>('list_devices'),
      invokeOptional<boolean>('get_start_with_windows'),
    ]);
    if (loaded) config = normalize(loaded);
    devices = deviceList ?? [];
    startWithWindows = startup ?? config?.start_with_windows ?? false;
    capture();
    loading = false;
  }

  function onThemeChange(next: string): void {
    themeUi?.setTheme(next as ThemeOverride);
  }

  async function save(): Promise<void> {
    if (!config || !dirty) return;
    saving = true;
    try {
      config.theme = themeValue;
      config.start_with_windows = startWithWindows;
      const updated = await invoke<AppConfig>('set_config', { config });
      await invoke('set_start_with_windows', { enabled: startWithWindows });
      applyConfig(updated);
      message = t('settings.saved');
      error = '';
    } catch (e) {
      message = '';
      error = String(e);
    } finally {
      saving = false;
    }
  }

  async function reset(): Promise<void> {
    confirmReset = false;
    try {
      const updated = await invoke<AppConfig>('reset_config');
      applyConfig(updated);
      themeUi?.setTheme(updated.theme);
      message = t('settings.saved');
      error = '';
    } catch (e) {
      message = '';
      error = String(e);
    }
  }

  async function exportConfig(): Promise<void> {
    const path = filePath.trim();
    if (!path) return;
    try {
      await invoke('export_config', { path });
      message = t('settings.exported');
      error = '';
    } catch (e) {
      message = '';
      error = String(e);
    }
  }

  async function importConfig(): Promise<void> {
    const path = filePath.trim();
    if (!path) return;
    try {
      const updated = await invoke<AppConfig>('import_config', { path });
      applyConfig(updated);
      themeUi?.setTheme(updated.theme);
      message = t('settings.imported');
      error = '';
    } catch (e) {
      message = '';
      error = String(e);
    }
  }

  function onHotkeyKey(field: HotkeyField, event: KeyboardEvent): void {
    event.preventDefault();
    event.stopPropagation();
    if (event.key === 'Escape') {
      recording = null;
      (event.currentTarget as HTMLElement).blur();
      return;
    }
    if (['Control', 'Alt', 'Shift', 'Meta', 'OS'].includes(event.key)) return;
    const mods: string[] = [];
    if (event.ctrlKey) mods.push('ctrl');
    if (event.altKey) mods.push('alt');
    if (event.shiftKey) mods.push('shift');
    if (mods.length === 0) {
      hotkeyError = t('settings.invalidHotkey');
      return;
    }
    if (!config) return;
    config.hotkeys[field] = {
      modifiers: mods,
      key: event.key.length === 1 ? event.key.toLowerCase() : event.key,
    };
    hotkeyError = '';
    recording = null;
    (event.currentTarget as HTMLElement).blur();
  }

  $effect(() => {
    void refresh();
  });
</script>

<PageHeader title={t('settings.title')} subtitle={t('settings.subtitle')} />
{#if error}<p class="error" role="alert">{error}</p>{/if}
{#if message}<p class="status" role="status">{message}</p>{/if}
{#if loading && !config}
  <p class="hint">{t('settings.loading')}</p>
{:else if !config}
  <p class="hint">{t('settings.loading')}</p>
{:else}
  <section class="group">
    <h2>{t('settings.theme')}</h2>
    <select class="control" aria-label={t('settings.theme')} value={themeValue} onchange={(e) => onThemeChange(e.currentTarget.value)}>
      <option value="system">{t('settings.system')}</option>
      <option value="dark">{t('settings.dark')}</option>
      <option value="light">{t('settings.light')}</option>
    </select>
  </section>

  <section class="group">
    <h2>{t('settings.backend')}</h2>
    <select class="control" aria-label={t('settings.backend')} bind:value={config.backend}>
      <option value="capture_render">{t('settings.backendCapture')}</option>
      <option value="policy_config">{t('settings.backendPolicy')}</option>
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
    <p class="hint">{t('settings.hotkeyHint')}</p>
    <label>{t('settings.panicHotkey')}
      <input class="control hotkey" readonly value={displayHotkey(config.hotkeys.panic_restore)}
        aria-label={t('settings.recordHotkey', { name: t('settings.panicHotkey') })}
        placeholder={t('settings.pressHotkey')}
        onfocus={() => (recording = 'panic_restore')}
        onblur={() => { if (recording === 'panic_restore') recording = null; }}
        onkeydown={(e) => onHotkeyKey('panic_restore', e)} />
    </label>
    <label>{t('settings.paletteHotkey')}
      <input class="control hotkey" readonly value={displayHotkey(config.hotkeys.command_palette)}
        aria-label={t('settings.recordHotkey', { name: t('settings.paletteHotkey') })}
        placeholder={t('settings.pressHotkey')}
        onfocus={() => (recording = 'command_palette')}
        onblur={() => { if (recording === 'command_palette') recording = null; }}
        onkeydown={(e) => onHotkeyKey('command_palette', e)} />
    </label>
    <label>{t('settings.nextProfileHotkey')}
      <input class="control hotkey" readonly value={displayHotkey(config.hotkeys.next_profile)}
        aria-label={t('settings.recordHotkey', { name: t('settings.nextProfileHotkey') })}
        placeholder={t('settings.pressHotkey')}
        onfocus={() => (recording = 'next_profile')}
        onblur={() => { if (recording === 'next_profile') recording = null; }}
        onkeydown={(e) => onHotkeyKey('next_profile', e)} />
    </label>
    {#if hotkeyError}<p class="error" role="alert">{hotkeyError}</p>{/if}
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
      <select class="control" value={config.call_mode.headset_device_id ?? ''}
        onchange={(e) => { config!.call_mode.headset_device_id = e.currentTarget.value || null; }}>
        <option value="">{t('devices.none')}</option>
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

  <section class="group">
    <h2>{t('settings.data')}</h2>
    <label for="config-path">{t('settings.path')}</label>
    <div class="path-row">
      <input id="config-path" class="control path" bind:value={filePath} placeholder={t('settings.pathPlaceholder')} />
      <button class="control" onclick={exportConfig} disabled={!filePath.trim()}>{t('settings.export')}</button>
      <button class="control" onclick={importConfig} disabled={!filePath.trim()}>{t('settings.import')}</button>
    </div>
  </section>

  <div class="actions">
    <button class="control primary" onclick={save} disabled={!dirty || saving}>{t('settings.save')}</button>
    {#if dirty}<span class="dirty" role="status">{t('settings.unsaved')}</span>{/if}
    <span class="spacer"></span>
    <button class="control danger" onclick={() => (confirmReset = true)} disabled={confirmReset}>{t('settings.reset')}</button>
    {#if confirmReset}
      <span class="confirm" role="alertdialog" aria-label={t('settings.reset')}>
        {t('settings.confirmReset')}
        <button class="control danger" onclick={reset}>{t('settings.reset')}</button>
        <button class="control" onclick={() => (confirmReset = false)}>{t('settings.cancel')}</button>
      </span>
    {/if}
  </div>
{/if}

<style>
  .group { margin-top: var(--space-4); padding: var(--space-4); border: var(--rule-width) solid var(--rule); border-radius: var(--radius-md); background: var(--bg-raised); display: flex; flex-direction: column; gap: var(--space-3); font-size: var(--text-sm); }
  .group h2 { font-size: var(--text-md); font-weight: 600; }
  .group label { display: flex; gap: var(--space-3); align-items: center; flex-wrap: wrap; }
  .check { gap: var(--space-2) !important; }
  .group > select { align-self: flex-start; min-width: 280px; max-width: 100%; }
  .num { width: 96px; }
  .hotkey { width: 210px; font-family: var(--font-mono); cursor: pointer; }
  .group label:has(.hotkey) { display: grid; grid-template-columns: 190px 210px; align-items: center; }
  .hotkey:focus { border-color: var(--ink-primary); }
  .hotkey:placeholder-shown { color: var(--ink-secondary); }
  .path-row { display: flex; gap: var(--space-3); flex-wrap: wrap; align-items: center; }
  .path { min-width: 280px; flex: 1; max-width: 460px; }
  .actions { display: flex; gap: var(--space-3); margin-top: var(--space-6); flex-wrap: wrap; align-items: center; }
  .spacer { flex: 1; }
  .dirty { color: var(--ink-secondary); font-size: var(--text-xs); }
  .hint { color: var(--ink-secondary); font-size: var(--text-xs); }
  .error { color: var(--danger); font-size: var(--text-sm); }
  .status { color: var(--ink-secondary); margin-top: var(--space-3); font-size: var(--text-sm); }
  .confirm { display: flex; gap: var(--space-2); align-items: center; flex-wrap: wrap; padding: var(--space-2) var(--space-3); border: var(--rule-width) solid var(--danger); font-size: var(--text-xs); flex-basis: 100%; }
  @media (max-width: 620px) {
    .group > select { min-width: 0; width: 100%; }
    .group label:has(.hotkey) { grid-template-columns: 1fr; gap: var(--space-1); }
    .hotkey { width: 100%; }
    .path-row { width: 100%; }
    .path { min-width: 0; max-width: 100%; width: 100%; }
  }
</style>
