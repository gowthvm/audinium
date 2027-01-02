<script lang="ts">
  import PageHeader from '../components/PageHeader.svelte';
  import { hasTauri, invoke, listen, type AppIdentity, type AudioSession, type DeviceInfo, type RouteState } from '../api';
  import { humanize } from '../format';
  import { t } from '../i18n/en';

  let sessions = $state<AudioSession[]>([]);
  let devices = $state<DeviceInfo[]>([]);
  let routes = $state<RouteState[]>([]);
  let view = $state<'list' | 'graph'>('list');
  let loading = $state(true);
  let dragging = $state<string | null>(null);
  let selectedApp = $state<string | null>(null);
  let routeNote = $state('');
  let announce = $state('');
  let loadError = $state('');

  function identityKey(identity: AppIdentity): string {
    return `${identity.executable.toLowerCase()}|${identity.publisher?.trim().toLowerCase() ?? ''}`;
  }

  function defaultDeviceId(): string {
    return devices.find((d) => d.is_default)?.id ?? devices[0]?.id ?? '';
  }

  function routeFor(session: AudioSession): RouteState | undefined {
    return routes.find((r) =>
      r.app.executable === session.identity.executable &&
      (!r.app.publisher || !session.identity.publisher ||
        r.app.publisher.toLowerCase() === session.identity.publisher.toLowerCase()),
    );
  }

  /** Select value: "" means the app uses the system default device. */
  function selectedValue(session: AudioSession): string {
    const route = routeFor(session);
    if (!route || route.device_id === defaultDeviceId()) return '';
    return route.device_id;
  }

  function currentDevice(session: AudioSession): string {
    const route = routeFor(session);
    return route?.device_id ?? session.device_id ?? defaultDeviceId();
  }

  function deviceIndex(session: AudioSession): number {
    return Math.max(0, devices.findIndex((device) => device.id === currentDevice(session)));
  }

  function selectedAppName(): string {
    const session = sessions.find((item) => identityKey(item.identity) === selectedApp);
    return session ? appLabel(session.identity) : '';
  }

  function appLabel(identity: { executable: string }): string {
    return humanize(identity.executable);
  }

  function deviceName(id: string): string {
    return devices.find((d) => d.id === id)?.name ?? id;
  }

  let otherDevices = $derived(devices.filter((d) => d.id !== defaultDeviceId()));
  let rowCount = $derived(Math.max(sessions.length, devices.length, 1));
  let graphHeight = $derived(rowCount * 68);

  async function refresh(): Promise<void> {
    try {
      const [s, d, r] = await Promise.all([
        invoke<AudioSession[]>('list_sessions'),
        invoke<DeviceInfo[]>('list_devices'),
        invoke<RouteState[]>('list_routes'),
      ]);
      sessions = s;
      devices = d;
      routes = r;
      loadError = '';
    } catch (error) {
      // Browser preview has no Tauri runtime; keep the empty states quiet there.
      if (hasTauri()) loadError = String(error);
    }
    loading = false;
  }

  async function routeApp(session: AudioSession, deviceId: string): Promise<void> {
    try {
      if (!deviceId || deviceId === defaultDeviceId()) {
        await invoke('remove_route', { app: session.identity });
        routeNote = t('apps.routedDefault', { app: appLabel(session.identity) });
      } else {
        await invoke('route_app', {
          request: {
            route: {
              app: session.identity,
              device_id: deviceId,
              volume: 1,
              muted: false,
              paused: false,
              gain_db: 0,
              latency_compensation_ms: 0,
            },
            extra_device_ids: [],
          },
        });
        routeNote = t('apps.routedTo', {
          app: appLabel(session.identity),
          device: deviceName(deviceId),
        });
      }
      announce = routeNote;
      loadError = '';
      await refresh();
    } catch (error) {
      loadError = String(error);
    }
  }

  async function onDrop(deviceId: string): Promise<void> {
    const key = dragging;
    dragging = null;
    const session = sessions.find((s) => identityKey(s.identity) === key);
    if (session) await routeApp(session, deviceId === defaultDeviceId() ? '' : deviceId);
  }

  function chooseDevice(device: DeviceInfo): void {
    if (!selectedApp) {
      routeNote = t('apps.selectAppFirst');
      return;
    }
    const session = sessions.find((s) => identityKey(s.identity) === selectedApp);
    if (session) void routeApp(session, device.is_default ? '' : device.id);
  }

  $effect(() => {
    void refresh();
    let unlisten: (() => void) | undefined;
    void listen<unknown>('route-event', () => void refresh()).then((fn) => (unlisten = fn));
    void listen<unknown>('profile-switched', () => void refresh());
    return () => unlisten?.();
  });
</script>

<PageHeader title={t('apps.title')} subtitle={t('apps.subtitle')} />
<div class="toolbar">
  <button
    class="control"
    aria-pressed={view === 'graph'}
    onclick={() => {
      view = view === 'list' ? 'graph' : 'list';
      selectedApp = null;
      routeNote = '';
    }}
  >
    {view === 'list' ? t('apps.viewGraph') : t('apps.viewList')}
  </button>
  {#if loadError}<span class="error" role="alert">{loadError}</span>{/if}
</div>
<p class="note" role="status">{routeNote}</p>
<p class="sr-live" aria-live="polite">{announce}</p>

{#if loading}
  <p class="hint">{t('apps.loading')}</p>
{:else if loadError && sessions.length === 0}
  <div class="empty">{t('apps.loadFailed')}</div>
{:else if sessions.length === 0}
  <div class="empty">{t('apps.empty')}</div>
{:else if view === 'list'}
  <ul class="rows">
    {#each sessions as session, i (`${session.pid}-${i}`)}
      <li class={`row ${session.state === 'active' && selectedValue(session) !== '' ? 'flowing' : ''}`}>
        <span class="app-name">{appLabel(session.identity)}</span>
        <span class="device-name">
          {deviceName(currentDevice(session))}
          {#if selectedValue(session) === '' && currentDevice(session) === defaultDeviceId()}<span class="badge">{t('apps.defaultBadge')}</span>{/if}
        </span>
        <div class={`meter ${session.state === 'active' && selectedValue(session) !== '' ? 'live' : ''}`} aria-hidden="true">
          {#each [0, 1, 2, 3, 4] as bar (bar)}
            <span class="bar" style="animation-delay: {bar * 90}ms"></span>
          {/each}
        </div>
        <label class="sr-only" for="route-{session.pid}-{i}">{t('apps.device')}</label>
        <select
          id="route-{session.pid}-{i}"
          class="control"
          value={selectedValue(session)}
          onchange={(e) => void routeApp(session, e.currentTarget.value)}
        >
          <option value="">{t('apps.useDefault')}</option>
          {#each otherDevices as device (device.id)}
            <option value={device.id}>{device.name}</option>
          {/each}
        </select>
      </li>
    {/each}
  </ul>
{:else}
  <p class="hint">{t('apps.dragHint')}</p>
  <div class="graph">
    <div class="column">
      {#each sessions as session, i (`${session.pid}-${i}`)}
        <button
          class={`node app ${selectedApp === identityKey(session.identity) ? 'selected' : ''}`}
          draggable="true"
          aria-pressed={selectedApp === identityKey(session.identity)}
          onclick={() => {
            const key = identityKey(session.identity);
            selectedApp = selectedApp === key ? null : key;
            routeNote = '';
          }}
          ondragstart={() => {
            dragging = identityKey(session.identity);
            selectedApp = identityKey(session.identity);
          }}
          ondragend={() => (dragging = null)}
        >
          <span class="node-label">{appLabel(session.identity)}</span>
          {#if selectedValue(session) === ''}<span class="badge">{t('apps.defaultBadge')}</span>{/if}
        </button>
      {/each}
    </div>
    <svg
      class="lines"
      aria-hidden="true"
      viewBox="0 0 200 {graphHeight}"
      preserveAspectRatio="none"
      style="height: {graphHeight}px"
    >
      {#each sessions as session, i (`${session.pid}-${i}`)}
        <path
          class={`line ${session.state === 'active' && selectedValue(session) !== '' ? 'live' : ''}`}
          d="M 0 {28 + i * 68} C 100 {28 + i * 68}, 100 {28 + deviceIndex(session) * 68}, 200 {28 + deviceIndex(session) * 68}"
        />
      {/each}
    </svg>
    <div class="column devices">
      {#each devices as device (device.id)}
        <button
          class={`node device ${device.is_default ? 'default' : ''}`}
          aria-label={selectedApp
            ? t('apps.routedToDevice', { app: selectedAppName(), device: device.name })
            : device.name}
          onclick={() => chooseDevice(device)}
          ondragover={(e) => e.preventDefault()}
          ondrop={(e) => {
            e.preventDefault();
            void onDrop(device.id);
          }}
        >
          <span class="node-label">{device.name}</span>
          {#if device.is_default}<span class="badge">{t('apps.defaultBadge')}</span>{/if}
        </button>
      {/each}
    </div>
  </div>
{/if}

<style>
  .toolbar { display: flex; gap: var(--space-3); align-items: center; margin-top: var(--space-4); }
  .note { min-height: 20px; margin-top: var(--space-2); color: var(--ink-secondary); font-size: var(--text-sm); }
  .empty, .hint { margin-top: var(--space-5); color: var(--ink-secondary); font-size: var(--text-sm); }
  .rows { display: grid; gap: var(--space-2); list-style: none; margin: var(--space-4) 0 0; padding: 0; }
  .row { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) 72px minmax(150px, 190px); gap: var(--space-4); align-items: center; padding: var(--space-3) var(--space-4); border: var(--rule-width) solid var(--rule); border-radius: var(--radius-md); background: var(--bg-raised); transition: border-color var(--motion-fast) ease, background-color var(--motion-fast) ease; }
  .app-name { font-family: var(--font-display); font-size: var(--text-md); }
  .device-name { display: flex; align-items: center; gap: var(--space-2); color: var(--ink-secondary); font-size: var(--text-sm); min-width: 0; }
  .badge { border: var(--rule-width) solid var(--rule); border-radius: var(--radius-sm); padding: 2px var(--space-2); color: var(--ink-secondary); font-size: var(--text-xs); white-space: nowrap; }
  .meter { display: flex; align-items: flex-end; gap: 2px; height: 20px; }
  .bar { width: 4px; height: 4px; background: var(--rule); }
  .meter.live .bar { background: var(--accent-live); animation: level 720ms ease-in-out infinite alternate; }
  .row.flowing { border-color: var(--accent-live); background: var(--accent-soft); }
  .row.flowing .device-name { color: var(--ink-primary); }
  .error { color: var(--danger); font-size: var(--text-sm); }
  .sr-only { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); }
  .sr-live { position: absolute; width: 1px; height: 1px; overflow: hidden; }
  .graph { position: relative; display: grid; grid-template-columns: 160px 1fr 200px; column-gap: var(--space-5); margin-top: var(--space-4); align-items: start; }
  .column { display: flex; flex-direction: column; gap: 12px; z-index: 1; }
  .column.devices { grid-column: 2 / 4; }
  .node { display: flex; align-items: center; justify-content: space-between; gap: var(--space-2); height: 56px; border: var(--rule-width) solid var(--rule); background: var(--bg-raised); color: var(--ink-primary); padding: var(--space-3); text-align: left; border-radius: var(--radius-md); }
  .node.app { cursor: grab; }
  .node:hover { border-color: var(--ink-secondary); background: var(--bg-raised); }
  .node.app:active { cursor: grabbing; }
  .node.selected { border-color: var(--accent-live); background: var(--accent-soft); }
  .node.default { border-color: var(--accent-live); }
  .node-label { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--text-sm); }
  .lines { position: absolute; top: 0; left: 160px; right: 0; width: calc(100% - 160px); pointer-events: none; }
  .line { fill: none; stroke: var(--rule); stroke-width: 1.5; stroke-dasharray: 400; animation: draw var(--motion-medium) both; }
  .line.live { stroke: var(--accent-live); }
  @keyframes draw { from { stroke-dashoffset: 400; } to { stroke-dashoffset: 0; } }
  @keyframes level { from { height: 4px; } to { height: 20px; } }
  @media (max-width: 900px) {
    .row { grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); }
    .meter { grid-column: 1; }
    .device-name { grid-column: 2; grid-row: 2; }
    .graph { grid-template-columns: minmax(110px, 1fr) 1fr minmax(120px, 1fr); column-gap: var(--space-2); }
  }
</style>
