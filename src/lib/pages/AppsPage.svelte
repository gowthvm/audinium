<script lang="ts">
  import PageHeader from '../components/PageHeader.svelte';
  import { invoke, invokeOptional, listen, type AudioSession, type DeviceInfo, type RouteState } from '../api';
  import { t } from '../i18n/en';

  let sessions = $state<AudioSession[]>([]);
  let devices = $state<DeviceInfo[]>([]);
  let routes = $state<RouteState[]>([]);
  let choices = $state<Record<string, string>>({});
  let view = $state<'list' | 'graph'>('list');
  let dragging = $state<string | null>(null);
  let announce = $state('');
  let loadError = $state('');

  function defaultDeviceId(): string {
    return devices.find((d) => d.is_default)?.id ?? devices[0]?.id ?? '';
  }

  function currentDevice(session: AudioSession): string {
    const route = routes.find((r) => r.app.executable === session.identity.executable);
    return route?.device_id ?? session.device_id ?? defaultDeviceId();
  }

  function appLabel(identity: { executable: string }): string {
    const base = identity.executable.replace(/\.exe$/i, '');
    return base.charAt(0).toUpperCase() + base.slice(1);
  }

  function deviceName(id: string): string {
    return devices.find((d) => d.id === id)?.name ?? id;
  }

  async function refresh(): Promise<void> {
    const [s, d, r] = await Promise.all([
      invokeOptional<AudioSession[]>('list_sessions'),
      invokeOptional<DeviceInfo[]>('list_devices'),
      invokeOptional<RouteState[]>('list_routes'),
    ]);
    if (s) sessions = s;
    if (d) devices = d;
    if (r) routes = r;
  }

  async function routeApp(session: AudioSession, deviceId: string): Promise<void> {
    if (!deviceId) return;
    try {
      if (deviceId === defaultDeviceId()) {
        await invoke('remove_route', { app: session.identity });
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
      }
      announce = `${session.identity.executable} -> ${deviceName(deviceId)}`;
      await refresh();
    } catch (error) {
      loadError = String(error);
    }
  }

  async function onDrop(deviceId: string): Promise<void> {
    const exe = dragging;
    dragging = null;
    const session = sessions.find((s) => s.identity.executable === exe);
    if (session) await routeApp(session, deviceId);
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
  <button class="control" onclick={() => (view = view === 'list' ? 'graph' : 'list')}>
    {view === 'list' ? t('apps.viewGraph') : t('apps.viewList')}
  </button>
  {#if loadError}<span class="error" role="alert">{loadError}</span>{/if}
</div>
<p class="sr-live" aria-live="polite">{announce}</p>

{#if sessions.length === 0}
  <div class="empty">{t('apps.empty')}</div>
{:else if view === 'list'}
  <ul class="rows">
    {#each sessions as session (session.pid)}
      {@const selected = choices[session.identity.executable] ?? currentDevice(session)}
      <li class="row" class:flowing={session.state === 'active' && selected !== defaultDeviceId()}>
        <span class="app-name">{appLabel(session.identity)}</span>
        <span class="device-name">{deviceName(currentDevice(session))}</span>
        <div class="meter" aria-hidden="true" class:live={session.state === 'active'}>
          {#each [0, 1, 2, 3, 4] as bar (bar)}
            <span class="bar" style="animation-delay: {bar * 90}ms"></span>
          {/each}
        </div>
        <label class="sr-only" for="route-{session.pid}">{t('apps.device')}</label>
        <select
          id="route-{session.pid}"
          class="control"
          value={selected}
          onchange={(e) => {
            choices = { ...choices, [session.identity.executable]: e.currentTarget.value };
            void routeApp(session, e.currentTarget.value);
          }}
        >
          {#each devices as device (device.id)}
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
      {#each sessions as session (session.pid)}
        <button
          class="node app"
          draggable="true"
          ondragstart={() => (dragging = session.identity.executable)}
          ondragend={() => (dragging = null)}
        >
          {appLabel(session.identity)}
        </button>
      {/each}
    </div>
    <svg class="lines" aria-hidden="true" viewBox="0 0 200 400" preserveAspectRatio="none">
      {#each sessions as session, i (session.pid)}
        {@const deviceIndex = Math.max(0, devices.findIndex((d) => d.id === currentDevice(session)))}
        <path
          class="line"
          class:live={session.state === 'active' && currentDevice(session) !== defaultDeviceId()}
          d="M 0 {30 + i * 70} C 100 {30 + i * 70}, 100 {30 + deviceIndex * 70}, 200 {30 + deviceIndex * 70}"
        />
      {/each}
    </svg>
    <div class="column">
      {#each devices as device (device.id)}
        <button
          class="node device"
          class:default={device.is_default}
          ondragover={(e) => e.preventDefault()}
          ondrop={() => onDrop(device.id)}
        >
          {device.name}
        </button>
      {/each}
    </div>
  </div>
{/if}

<style>
  .toolbar { display: flex; gap: var(--space-3); align-items: center; margin-top: var(--space-4); }
  .control { border: var(--rule-width) solid var(--rule); background: var(--bg-base); color: var(--ink-primary); padding: var(--space-1) var(--space-3); font-size: var(--text-sm); border-radius: var(--radius-sm); }
  .control:focus-visible, .node:focus-visible { outline: 2px solid var(--ink-primary); outline-offset: 2px; }
  .empty, .hint { margin-top: var(--space-5); color: var(--ink-secondary); font-size: var(--text-sm); }
  .rows { list-style: none; margin: var(--space-5) 0 0; padding: 0; }
  .row { display: grid; grid-template-columns: 1fr 1fr 96px 200px; gap: var(--space-4); align-items: center; padding: var(--space-3) 0; border-top: var(--rule-width) solid var(--rule); }
  .app-name { font-family: var(--font-display); font-size: var(--text-md); }
  .device-name { color: var(--ink-secondary); font-size: var(--text-sm); }
  .meter { display: flex; align-items: flex-end; gap: 2px; height: 20px; }
  .bar { width: 4px; height: 4px; background: var(--rule); }
  .meter.live .bar { background: var(--accent-live); animation: level 720ms ease-in-out infinite alternate; }
  .row.flowing .device-name { color: var(--ink-primary); }
  .error { color: var(--danger); font-size: var(--text-sm); }
  .sr-only { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); }
  .sr-live { position: absolute; width: 1px; height: 1px; overflow: hidden; }
  .graph { position: relative; display: grid; grid-template-columns: 160px 1fr 200px; gap: var(--space-5); margin-top: var(--space-4); align-items: start; }
  .column { display: flex; flex-direction: column; gap: var(--space-4); z-index: 1; }
  .node { border: var(--rule-width) solid var(--rule); background: var(--bg-base); color: var(--ink-primary); padding: var(--space-3); text-align: left; border-radius: var(--radius-sm); cursor: grab; }
  .node.default { border-color: var(--ink-secondary); }
  .lines { position: absolute; inset: 0 200px 0 160px; width: calc(100% - 360px); height: 100%; pointer-events: none; }
  .line { fill: none; stroke: var(--rule); stroke-width: 1.5; stroke-dasharray: 400; animation: draw var(--motion-medium) both; }
  .line.live { stroke: var(--accent-live); }
  @keyframes draw { from { stroke-dashoffset: 400; } to { stroke-dashoffset: 0; } }
  @keyframes level { from { height: 4px; } to { height: 20px; } }
</style>
