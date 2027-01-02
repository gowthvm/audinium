<script lang="ts">
  import PageHeader from '../components/PageHeader.svelte';
  import AppIcon from '../components/AppIcon.svelte';
  import { hasTauri, invoke, listen, type AppIdentity, type AudioSession, type DeviceInfo, type RouteState } from '../api';
  import { humanize } from '../format';
  import { t } from '../i18n/en';

  let sessions = $state<AudioSession[]>([]);
  let devices = $state<DeviceInfo[]>([]);
  let routes = $state<RouteState[]>([]);
  let view = $state<'list' | 'graph'>('list');
  let loading = $state(true);
  let refreshing = $state(false);
  let refreshRequest = 0;
  let dragging = $state<string | null>(null);
  let dragTarget = $state<string | null>(null);
  let selectedApp = $state<string | null>(null);
  let routeNote = $state('');
  let routeError = $state('');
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
    return devices.findIndex((device) => device.id === currentDevice(session));
  }

  function selectedAppName(): string {
    const session = sessions.find((item) => identityKey(item.identity) === selectedApp);
    return session ? appLabel(session.identity) : '';
  }

  function appLabel(identity: { executable: string }): string {
    return humanize(identity.executable);
  }

  function deviceName(id: string): string {
    return devices.find((d) => d.id === id)?.name ?? (id ? t('apps.deviceUnavailable') : t('apps.systemDefault'));
  }

  function routeStatus(session: AudioSession): 'default' | 'active' | 'saved' | 'unavailable' {
    if (devices.length === 0) return 'unavailable';
    const route = routeFor(session);
    if (!selectedValue(session)) return 'default';
    if (!devices.some((device) => device.id === route?.device_id)) return 'unavailable';
    return route?.active ? 'active' : 'saved';
  }

  function routeStatusLabel(session: AudioSession): string {
    const status = routeStatus(session);
    if (status === 'default') return t('apps.systemDefault');
    if (status === 'active') return t('apps.routeActive');
    if (status === 'saved') return t('apps.routeSaved');
    return t('apps.deviceUnavailable');
  }

  let otherDevices = $derived(devices.filter((d) => d.id !== defaultDeviceId()));
  let activeRouteCount = $derived(routes.filter((route) => route.active).length);
  let rowCount = $derived(Math.max(sessions.length, devices.length, 1));
  let graphHeight = $derived(rowCount * 68);

  async function refresh(): Promise<void> {
    const request = ++refreshRequest;
    refreshing = true;
    try {
      const [s, d, r] = await Promise.all([
        invoke<AudioSession[]>('list_sessions'),
        invoke<DeviceInfo[]>('list_devices'),
        invoke<RouteState[]>('list_routes'),
      ]);
      if (request !== refreshRequest) return;
      sessions = s;
      devices = d;
      routes = r;
      loadError = '';
    } catch (error) {
      // Browser preview has no Tauri runtime; keep the empty states quiet there.
      if (request === refreshRequest && hasTauri()) loadError = String(error);
    } finally {
      if (request === refreshRequest) {
        loading = false;
        refreshing = false;
      }
    }
  }

  async function routeApp(session: AudioSession, deviceId: string): Promise<void> {
    routeError = '';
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
      routeError = String(error);
    }
  }

  function startDrag(event: DragEvent, session: AudioSession): void {
    const key = identityKey(session.identity);
    dragging = key;
    selectedApp = key;
    routeNote = '';
    if (event.dataTransfer) {
      event.dataTransfer.effectAllowed = 'move';
      event.dataTransfer.setData('text/plain', key);
    }
  }

  function onDragOver(event: DragEvent, deviceId: string): void {
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = 'move';
    dragTarget = deviceId;
  }

  function onDragLeave(event: DragEvent, deviceId: string): void {
    const target = event.currentTarget;
    const next = event.relatedTarget;
    if (target instanceof HTMLElement && (!(next instanceof Node) || !target.contains(next))) {
      if (dragTarget === deviceId) dragTarget = null;
    }
  }

  async function onDrop(event: DragEvent, deviceId: string): Promise<void> {
    event.preventDefault();
    const key = event.dataTransfer?.getData('text/plain') || dragging;
    dragging = null;
    dragTarget = null;
    const session = sessions.find((s) => identityKey(s.identity) === key);
    if (session) await routeApp(session, deviceId === defaultDeviceId() ? '' : deviceId);
  }

  function finishDrag(): void {
    dragging = null;
    dragTarget = null;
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
<div class="apps-page">
  <div class="toolbar">
    <div class="summary" role="status">
      <span>{sessions.length === 1 ? t('apps.oneApp') : t('apps.manyApps', { count: sessions.length })}</span>
      <span class="summary-divider" aria-hidden="true"></span>
      <span>{activeRouteCount === 1 ? t('apps.oneRoute') : t('apps.manyRoutes', { count: activeRouteCount })}</span>
    </div>
    <div class="toolbar-actions">
      <div class="view-switch" role="group" aria-label={t('apps.view')}>
        <button
          class="control ghost view-option {view === 'list' ? 'selected' : ''}"
          aria-pressed={view === 'list'}
          onclick={() => {
            view = 'list';
            selectedApp = null;
            routeNote = '';
          }}
        >{t('apps.viewList')}</button>
        <button
          class="control ghost view-option {view === 'graph' ? 'selected' : ''}"
          aria-pressed={view === 'graph'}
          onclick={() => {
            view = 'graph';
            selectedApp = null;
            routeNote = '';
          }}
        >{t('apps.viewGraph')}</button>
      </div>
      <button class="control ghost" onclick={() => void refresh()} disabled={refreshing}>
        {refreshing ? t('apps.refreshing') : t('apps.refresh')}
      </button>
    </div>
  </div>

  {#if loadError}
    <div class="error-banner" role="alert">
      <span>{t('apps.refreshFailed')}</span>
      <code>{loadError}</code>
      <button class="control" onclick={() => void refresh()} disabled={refreshing}>{t('apps.retry')}</button>
    </div>
  {/if}
  {#if routeError}
    <div class="error-banner" role="alert">
      <span>{t('apps.routeFailed')}</span>
      <code>{routeError}</code>
    </div>
  {/if}
  {#if routeNote}<p class="note" role="status">{routeNote}</p>{/if}
  <p class="sr-live" aria-live="polite">{announce}</p>

  {#if loading}
    <p class="state-message" role="status">{t('apps.loading')}</p>
  {:else if loadError && sessions.length === 0}
    <div class="empty-state">
      <h2>{t('apps.loadFailed')}</h2>
      <p>{t('apps.loadFailedHelp')}</p>
      <button class="control" onclick={() => void refresh()} disabled={refreshing}>{t('apps.retry')}</button>
    </div>
  {:else if sessions.length === 0}
    <div class="empty-state">
      <h2>{t('apps.emptyTitle')}</h2>
      <p>{t('apps.empty')}</p>
    </div>
  {:else if view === 'list'}
    <div class="rows-header" aria-hidden="true">
      <span>{t('apps.application')}</span>
      <span>{t('apps.currentOutput')}</span>
      <span>{t('apps.changeOutput')}</span>
    </div>
    <ul class="rows">
      {#each sessions as session, i (`${session.pid}-${i}`)}
        <li class="row {routeFor(session)?.active && routeStatus(session) === 'active' ? 'has-active-route' : ''}">
          <div class="app-name">
            <AppIcon identity={session.identity} pid={session.pid} />
            <span class="app-label">{appLabel(session.identity)}</span>
          </div>
          <div class="device-cell">
            <span class="device-name" title={deviceName(currentDevice(session))}>{deviceName(currentDevice(session))}</span>
            <span class="route-state {routeStatus(session)}">
              {routeStatusLabel(session)}
            </span>
          </div>
          <div class="route-control">
            <label class="route-label" for="route-{session.pid}-{i}">{t('apps.changeOutput')}</label>
            <select
              id="route-{session.pid}-{i}"
              class="control route-select"
              value={selectedValue(session)}
              onchange={(e) => void routeApp(session, e.currentTarget.value)}
            >
              {#if selectedValue(session) && !devices.some((device) => device.id === selectedValue(session))}
                <option value={selectedValue(session)} disabled>{t('apps.deviceUnavailable')}</option>
              {/if}
              <option value="">{t('apps.useDefault')}</option>
              {#each otherDevices as device (device.id)}
                <option value={device.id}>{device.name}</option>
              {/each}
            </select>
          </div>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="hint">{t('apps.dragHint')}</p>
    {#if devices.length === 0}
      <div class="empty-state compact">
        <h2>{t('apps.noDevicesTitle')}</h2>
        <p>{t('apps.noDevicesHelp')}</p>
      </div>
    {:else}
      <div class="graph-viewport">
        <div class="graph-layout">
          <div class="graph-labels" aria-hidden="true">
            <span>{t('apps.applications')}</span>
            <span>{t('apps.outputDevices')}</span>
          </div>
          <div class="graph">
            <div class="column">
              {#each sessions as session, i (`${session.pid}-${i}`)}
                <button
                  class="node app {selectedApp === identityKey(session.identity) ? 'selected' : ''} {dragging === identityKey(session.identity) ? 'dragging' : ''}"
                  draggable="true"
                  aria-pressed={selectedApp === identityKey(session.identity)}
                  onclick={() => {
                    const key = identityKey(session.identity);
                    selectedApp = selectedApp === key ? null : key;
                    routeNote = '';
                  }}
                  ondragstart={(event) => startDrag(event, session)}
                  ondragend={finishDrag}
                >
                  <AppIcon identity={session.identity} pid={session.pid} size="small" />
                  <span class="node-label">{appLabel(session.identity)}</span>
                  <span class="badge">{routeStatusLabel(session)}</span>
                </button>
              {/each}
            </div>
            <svg
              class="lines"
              aria-hidden="true"
              viewBox="0 0 100 {graphHeight}"
              preserveAspectRatio="none"
              style="height: {graphHeight}px"
            >
              {#each sessions as session, i (`${session.pid}-${i}`)}
                {#if deviceIndex(session) >= 0}
                  <path
                    class="line {routeStatus(session) === 'active' ? 'active' : ''}"
                    d="M 0 {28 + i * 68} C 50 {28 + i * 68}, 50 {28 + deviceIndex(session) * 68}, 100 {28 + deviceIndex(session) * 68}"
                  />
                {/if}
              {/each}
            </svg>
            <div class="column devices">
              {#each devices as device (device.id)}
                <button
                  class="node device {device.is_default ? 'default' : ''} {dragTarget === device.id ? 'drop-target' : ''}"
                  aria-label={selectedApp
                    ? t('apps.routedToDevice', { app: selectedAppName(), device: device.name })
                    : device.name}
                  onclick={() => chooseDevice(device)}
                  ondragover={(event) => onDragOver(event, device.id)}
                  ondragleave={(event) => onDragLeave(event, device.id)}
                  ondrop={(e) => {
                    void onDrop(e, device.id);
                  }}
                >
                  <span class="node-label">{device.name}</span>
                  {#if device.is_default}<span class="badge">{t('apps.defaultBadge')}</span>{/if}
                </button>
              {/each}
            </div>
          </div>
        </div>
      </div>
    {/if}
{/if}
</div>

<style>
  .apps-page { container: apps / inline-size; }
  .toolbar, .toolbar-actions, .summary, .view-switch { display: flex; align-items: center; }
  .toolbar { justify-content: space-between; gap: var(--space-4); margin-top: var(--space-5); }
  .toolbar-actions { gap: var(--space-2); }
  .summary { gap: var(--space-3); color: var(--ink-secondary); font-size: var(--text-xs); font-variant-numeric: tabular-nums; }
  .summary-divider { width: 1px; height: 14px; background: var(--rule); }
  .view-switch { gap: 2px; padding: 2px; border: var(--rule-width) solid var(--rule); border-radius: var(--radius-sm); }
  .view-option { min-height: 30px; padding: var(--space-1) var(--space-2); border-color: transparent; color: var(--ink-secondary); }
  .view-option.selected { background: var(--bg-surface); color: var(--ink-primary); }
  .view-option:hover:not(:disabled) { background: var(--bg-surface); color: var(--ink-primary); }
  .note { margin-top: var(--space-3); color: var(--ink-secondary); font-size: var(--text-sm); }
  .state-message, .hint { margin-top: var(--space-5); color: var(--ink-secondary); font-size: var(--text-sm); }
  .error-banner { display: flex; align-items: center; flex-wrap: wrap; gap: var(--space-3); margin-top: var(--space-4); padding: var(--space-3) var(--space-4); border-left: 3px solid var(--danger); background: var(--bg-raised); color: var(--danger); font-size: var(--text-sm); }
  .error-banner code { min-width: 0; overflow-wrap: anywhere; color: var(--ink-secondary); }
  .error-banner .control { margin-left: auto; }
  .empty-state { display: grid; justify-items: start; gap: var(--space-3); margin-top: var(--space-5); padding: var(--space-5); border: var(--rule-width) solid var(--rule); border-radius: var(--radius-md); background: var(--bg-raised); }
  .empty-state h2 { font-size: var(--text-lg); }
  .empty-state p { max-width: 52ch; color: var(--ink-secondary); font-size: var(--text-sm); }
  .empty-state.compact { margin-top: var(--space-4); }
  .rows-header, .row { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.15fr) minmax(180px, 0.9fr); gap: var(--space-4); align-items: center; }
  .rows-header { margin-top: var(--space-5); padding: 0 var(--space-4) var(--space-2); color: var(--ink-secondary); font-size: var(--text-xs); }
  .rows { display: grid; gap: var(--space-2); list-style: none; margin: 0; padding: 0; }
  .row { min-width: 0; padding: var(--space-3) var(--space-4); border: var(--rule-width) solid var(--rule); border-radius: var(--radius-md); background: var(--bg-raised); transition: border-color var(--motion-fast) ease, background-color var(--motion-fast) ease; }
  .row.has-active-route { border-left: 2px solid var(--accent-live); }
  .app-name { display: flex; min-width: 0; align-items: center; gap: var(--space-3); color: var(--ink-primary); font-family: var(--font-display); font-size: var(--text-md); font-weight: 500; }
  .app-label { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .device-cell { display: flex; min-width: 0; flex-direction: column; align-items: flex-start; gap: var(--space-1); }
  .device-name { max-width: 100%; overflow: hidden; color: var(--ink-primary); font-size: var(--text-sm); text-overflow: ellipsis; white-space: nowrap; }
  .route-state { color: var(--ink-secondary); font-size: var(--text-xs); }
  .route-state.active { color: var(--accent-live); }
  .route-state.unavailable { color: var(--danger); }
  .route-control { display: grid; min-width: 0; }
  .route-label { display: none; color: var(--ink-secondary); font-size: var(--text-xs); }
  .route-select { width: 100%; }
  .sr-live { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); }
  .graph-viewport { margin-top: var(--space-3); overflow-x: auto; overscroll-behavior-x: contain; }
  .graph-layout { min-width: 440px; }
  .graph-labels, .graph { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); column-gap: 48px; }
  .graph-labels { padding: 0 var(--space-3) var(--space-2); color: var(--ink-secondary); font-size: var(--text-xs); }
  .graph { position: relative; align-items: start; }
  .column { z-index: 1; display: flex; flex-direction: column; gap: 12px; min-width: 0; }
  .node { display: flex; width: 100%; height: 56px; align-items: center; justify-content: space-between; gap: var(--space-2); border: var(--rule-width) solid var(--rule); border-radius: var(--radius-md); background: var(--bg-raised); color: var(--ink-primary); padding: var(--space-3); text-align: left; }
  .node.app { cursor: grab; }
  .node:hover { border-color: var(--ink-secondary); background: var(--bg-raised); }
  .node.app:active { cursor: grabbing; }
  .node.app.dragging { opacity: 0.55; }
  .node.selected { border-color: var(--accent-live); background: var(--accent-soft); }
  .node.default { border-color: var(--accent-live); }
  .node.device.drop-target { border-color: var(--accent-live); background: var(--accent-soft); box-shadow: inset 0 0 0 1px var(--accent-live); }
  .node-label { min-width: 0; overflow: hidden; font-size: var(--text-sm); text-overflow: ellipsis; white-space: nowrap; }
  .badge { flex: 0 0 auto; border: var(--rule-width) solid var(--rule); border-radius: var(--radius-sm); padding: 2px var(--space-2); color: var(--ink-secondary); font-size: var(--text-xs); white-space: nowrap; }
  .lines { position: absolute; top: 0; left: calc(50% - 24px); width: 48px; pointer-events: none; }
  .line { fill: none; stroke: var(--rule); stroke-width: 1.5; }
  .line.active { stroke: var(--accent-live); }

  @container apps (max-width: 700px) {
    .toolbar { align-items: flex-start; }
    .summary { flex-direction: column; align-items: flex-start; gap: var(--space-1); }
    .summary-divider { display: none; }
    .rows-header { display: none; }
    .row { grid-template-columns: minmax(0, 1fr) minmax(160px, 0.9fr); gap: var(--space-2) var(--space-3); }
    .device-cell { grid-column: 1; grid-row: 2; }
    .route-control { grid-column: 2; grid-row: 1 / span 2; gap: var(--space-1); }
    .route-label { display: block; }
  }

  @container apps (max-width: 460px) {
    .toolbar { flex-direction: column; }
    .toolbar-actions { width: 100%; justify-content: space-between; }
    .row { grid-template-columns: minmax(0, 1fr); }
    .device-cell, .route-control { grid-column: 1; grid-row: auto; }
    .route-control { gap: var(--space-1); }
  }
</style>
