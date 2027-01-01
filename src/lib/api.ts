// Thin Tauri bridge used by the UI. Every call degrades safely in a browser
// preview (no Tauri runtime) so the pages stay usable in screenshots/tests.
export type Json = Record<string, unknown>;

export function hasTauri(): boolean {
  return (
    typeof window !== 'undefined' &&
    typeof (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ !==
      'undefined'
  );
}

export async function invoke<T>(command: string, args?: Json): Promise<T> {
  if (!hasTauri()) {
    throw new Error('Tauri runtime not available');
  }
  const { invoke: tauriInvoke } = await import('@tauri-apps/api/core');
  return tauriInvoke<T>(command, args);
}

export async function invokeOptional<T>(command: string, args?: Json): Promise<T | null> {
  try {
    return await invoke<T>(command, args);
  } catch {
    return null;
  }
}

export async function listen<T>(event: string, handler: (payload: T) => void): Promise<() => void> {
  if (!hasTauri()) return () => undefined;
  try {
    const { listen: tauriListen } = await import('@tauri-apps/api/event');
    return await tauriListen<T>(event, (e) => handler(e.payload));
  } catch {
    return () => undefined;
  }
}

export interface DeviceInfo {
  id: string;
  name: string;
  is_default: boolean;
  kind: string;
  state: string;
}

export interface AppIdentity {
  executable: string;
  publisher?: string;
}

export interface AudioSession {
  pid: number;
  identity: AppIdentity;
  device_id?: string;
  state: 'active' | 'inactive' | 'expired';
}

export interface RouteState {
  app: AppIdentity;
  device_id: string;
  active: boolean;
  latency_ms?: number;
}

export interface BackendCapabilities {
  name: string;
  supports_fan_out: boolean;
  supports_per_app_controls: boolean;
  reports_latency: boolean;
  latency_is_estimate: boolean;
}

export interface AppConfig {
  schema_version: number;
  theme: 'system' | 'dark' | 'light';
  backend: 'capture_render' | 'policy_config';
  safe_mode_threshold: number;
  log_retention_days: number;
  start_with_windows: boolean;
  updates_enabled: boolean;
  hotkeys: Record<string, { modifiers: string[]; key: string }>;
  notifications: { device_changes: boolean; route_failures: boolean; recovery_actions: boolean };
  tray: { close_to_tray: boolean; show_activity: boolean };
  routes: unknown[];
  profiles: Record<string, { description: string; routes: unknown[] }>;
  active_profile: string | null;
  call_mode: {
    enabled: boolean;
    headset_device_id: string | null;
    lower_others_to: number;
    mute_others: boolean;
    rules: Array<{ executable: string; kind: string; priority: boolean }>;
  };
  auto_switches: unknown[];
  schedules: unknown[];
}
