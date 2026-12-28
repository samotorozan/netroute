// Real service client: talks to the Tauri shell, which proxies to the engine's control pipe.
import { invoke } from '@tauri-apps/api/core';
import type {
  AppRule,
  NetRouteService,
  NetworkKind,
  NetworkStatus,
  ProcessInfo,
  ServiceState,
  Target,
  UsageStats,
} from './types';

export interface WireNetwork {
  id: Target;
  adapters: string[];
  description: string;
  kind: string;
  up: boolean;
  pingMs: number | null;
  jitterMs: number | null;
  lossPct: number;
  downBps: number;
  upBps: number;
  pingHistory: number[];
}

/** What the engine sends (see crates/ipc State). */
export interface WireState {
  mode: 'service' | 'host';
  enabled: boolean;
  autostart: boolean;
  problem: string | null;
  networks: WireNetwork[];
  apps: AppRule[];
  mobileUsage: UsageStats;
}

const NAMES: Record<Target, string> = { home: 'Ev İnterneti', mobile: 'Mobil Veri' };

function detail(n: WireNetwork): string {
  if (!n.up || n.adapters.length === 0) return n.id === 'home' ? 'Bağlı değil' : 'Telefon bağlı değil';
  if (n.id === 'mobile') return /apple/i.test(n.description) ? 'iPhone · USB' : 'Telefon · USB';
  const [primary, backup] = n.adapters;
  return backup ? `${primary} · yedek ${backup}` : primary;
}

function kind(n: WireNetwork): NetworkKind {
  return n.kind === 'wifi' || n.kind === 'tether' ? n.kind : n.id === 'mobile' ? 'tether' : 'ethernet';
}

function offline(id: Target): NetworkStatus {
  return {
    id,
    name: NAMES[id],
    detail: 'Çalışmıyor',
    kind: id === 'home' ? 'ethernet' : 'tether',
    up: false,
    pingMs: null,
    jitterMs: null,
    lossPct: 0,
    downBps: 0,
    upBps: 0,
    pingHistory: [],
  };
}

/** Settings read from disk while the engine is not running. */
export interface SavedSettings {
  enabled: boolean;
  autostart: boolean;
  apps: { exe: string; name: string; target: Target }[];
}

/** Maps the engine state to the UI state. `null` means the engine is not running. */
export function toServiceState(w: WireState | null, prev?: ServiceState, saved?: SavedSettings): ServiceState {
  if (!w) {
    const apps: AppRule[] = saved
      ? saved.apps.map((a) => ({ ...a, running: false, connections: 0, downBps: 0, upBps: 0, valveBypass: false }))
      : (prev?.apps ?? []).map((a) => ({ ...a, connections: 0, downBps: 0, upBps: 0 }));
    return {
      mode: 'stopped',
      autostart: saved?.autostart ?? prev?.autostart ?? false,
      problem: null,
      enabled: saved?.enabled ?? prev?.enabled ?? true,
      networks: [offline('home'), offline('mobile')],
      apps,
      mobileUsage: prev?.mobileUsage ?? { todayBytes: 0, monthBytes: 0 },
    };
  }
  return {
    mode: w.mode,
    autostart: w.autostart,
    problem: w.problem,
    enabled: w.enabled,
    networks: w.networks.map((n) => ({
      id: n.id,
      name: NAMES[n.id],
      detail: detail(n),
      kind: kind(n),
      up: n.up,
      pingMs: n.pingMs,
      jitterMs: n.jitterMs,
      lossPct: n.lossPct,
      downBps: n.downBps,
      upBps: n.upBps,
      pingHistory: n.pingHistory,
    })),
    apps: w.apps,
    mobileUsage: w.mobileUsage,
  };
}

export function isTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export function createTauriService(pollMs = 1000): NetRouteService {
  let state = toServiceState(null);
  const listeners = new Set<() => void>();
  let inflight = false;

  const refresh = async () => {
    if (inflight) return;
    inflight = true;
    try {
      const w = await invoke<WireState | null>('get_state');
      const saved = w ? undefined : await invoke<SavedSettings>('saved_settings');
      state = toServiceState(w, state, saved);
      listeners.forEach((l) => l());
    } catch (e) {
      console.error('get_state failed', e);
    } finally {
      inflight = false;
    }
  };
  void refresh();
  setInterval(refresh, pollMs);

  const act = async (cmd: string, args?: Record<string, unknown>) => {
    await invoke(cmd, args);
    await refresh();
  };

  return {
    getState: () => state,
    subscribe(l) {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    setEnabled: (enabled) => act('set_enabled', { enabled }),
    setTarget: (exe, target) => act('set_target', { exe, target }),
    addApp: (p, target) => act('set_target', { exe: p.exe, target, name: p.name }),
    removeApp: (exe) => act('remove_app', { exe }),
    async listProcesses() {
      const all = await invoke<ProcessInfo[]>('list_processes');
      const known = new Set(state.apps.map((a) => a.exe.toLowerCase()));
      return all.filter((p) => !known.has(p.exe.toLowerCase()));
    },
    startRouting: () => act('start_routing'),
    stopRouting: () => act('stop_routing'),
    setAutostart: (enabled) => act('set_autostart', { enabled }),
  };
}
