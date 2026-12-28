import type {
  AppRule,
  EngineMode,
  NetRouteService,
  NetworkStatus,
  ProcessInfo,
  ServiceState,
  Target,
} from './types';

const HISTORY = 60;

interface Options {
  /** Update live numbers every second (default true). Tests call tick() by hand. */
  autoTick?: boolean;
  random?: () => number;
  /** Initial engine mode (default `host`). */
  mode?: EngineMode;
}

// Rough traffic profile per app while running: [down, up] in bits per second.
const PROFILE: Record<string, [number, number]> = {
  'cs2.exe': [180_000, 90_000],
  'Discord.exe': [70_000, 60_000],
  'VALORANT-Win64-Shipping.exe': [160_000, 80_000],
  'League of Legends.exe': [90_000, 40_000],
  'steam.exe': [24_000_000, 300_000],
  'chrome.exe': [2_400_000, 200_000],
};

function initialState(): ServiceState {
  const network = (
    id: Target,
    adapters: string[],
    description: string,
    kind: NetworkStatus['kind'],
    ping: number,
  ): NetworkStatus => ({
    id,
    adapters,
    description,
    kind,
    up: true,
    pingMs: ping,
    jitterMs: 2,
    lossPct: 0,
    downBps: 0,
    upBps: 0,
    pingHistory: Array.from({ length: HISTORY }, () => ping),
  });
  const rule = (exe: string, name: string, target: Target, running: boolean, extra: Partial<AppRule> = {}): AppRule => ({
    exe,
    name,
    target,
    running,
    connections: 0,
    downBps: 0,
    upBps: 0,
    ...extra,
  });
  return {
    mode: 'host',
    autostart: false,
    problem: null,
    enabled: true,
    networks: [
      network('home', ['Ethernet', 'Wi-Fi'], 'Ethernet adapter', 'ethernet', 38),
      network('mobile', ['Ethernet 4'], 'Apple Mobile Device Ethernet', 'tether', 21),
    ],
    apps: [
      rule('cs2.exe', 'Counter-Strike 2', 'mobile', true, { valveBypass: true }),
      rule('Discord.exe', 'Discord', 'mobile', true),
      rule('VALORANT-Win64-Shipping.exe', 'VALORANT', 'home', false),
      rule('League of Legends.exe', 'League of Legends', 'home', false),
      rule('steam.exe', 'Steam', 'home', true),
      rule('chrome.exe', 'Google Chrome', 'home', true),
    ],
    mobileUsage: { todayBytes: 184_000_000, monthBytes: 3_900_000_000 },
  };
}

const PROCESSES: ProcessInfo[] = [
  { exe: 'eurotrucks2.exe', name: 'Euro Truck Simulator 2' },
  { exe: 'Spotify.exe', name: 'Spotify' },
  { exe: 'EpicGamesLauncher.exe', name: 'Epic Games Launcher' },
  { exe: 'FortniteClient-Win64-Shipping.exe', name: 'Fortnite' },
  { exe: 'msedge.exe', name: 'Microsoft Edge' },
  { exe: 'Telegram.exe', name: 'Telegram' },
  { exe: 'RiotClientServices.exe', name: 'Riot Client' },
];

export function createMockService(opts: Options = {}): NetRouteService & { tick(): void } {
  const random = opts.random ?? Math.random;
  let state = { ...initialState(), mode: opts.mode ?? 'host' };
  const listeners = new Set<() => void>();

  const commit = (next: ServiceState) => {
    state = next;
    listeners.forEach((l) => l());
  };

  const jitter = (base: number, spread: number) => base + (random() - 0.5) * 2 * spread;

  function tick() {
    const apps = state.apps.map((a) => {
      const p = PROFILE[a.exe];
      if (!a.running || !p) return { ...a, connections: 0, downBps: 0, upBps: 0 };
      return {
        ...a,
        connections: Math.max(1, Math.round(jitter(a.exe === 'steam.exe' ? 16 : 6, 2))),
        downBps: Math.max(0, jitter(p[0], p[0] * 0.3)),
        upBps: Math.max(0, jitter(p[1], p[1] * 0.3)),
      };
    });
    const via = (a: AppRule): Target => (state.enabled && state.mode !== 'stopped' ? a.target : 'home');
    const sum = (t: Target, key: 'downBps' | 'upBps') =>
      apps.filter((a) => via(a) === t).reduce((s, a) => s + a[key], 0);

    // Home internet is shared with the household: higher and spikier ping.
    const pingFor = (n: NetworkStatus) =>
      n.id === 'home' ? Math.max(8, jitter(38, 9) + (random() > 0.93 ? 70 * random() : 0)) : Math.max(8, jitter(21, 2.5));

    const networks = state.networks.map((n) => {
      const ping = Math.round(pingFor(n));
      const history = [...n.pingHistory, ping].slice(-HISTORY);
      const recent = history.slice(-10);
      const jit = recent.slice(1).reduce((s, v, i) => s + Math.abs(v - recent[i]), 0) / (recent.length - 1);
      return {
        ...n,
        pingMs: ping,
        jitterMs: Math.round(jit * 10) / 10,
        downBps: sum(n.id, 'downBps'),
        upBps: sum(n.id, 'upBps'),
        pingHistory: history,
      };
    });

    const mobile = networks.find((n) => n.id === 'mobile')!;
    const bytes = Math.round((mobile.downBps + mobile.upBps) / 8);
    commit({
      ...state,
      apps,
      networks,
      mobileUsage: {
        todayBytes: state.mobileUsage.todayBytes + bytes,
        monthBytes: state.mobileUsage.monthBytes + bytes,
      },
    });
  }

  // Fill the ping history so the sparklines start with a realistic shape.
  for (let i = 0; i < HISTORY; i++) tick();

  if (opts.autoTick ?? true) {
    tick();
    setInterval(tick, 1000);
  }

  const known = () => new Set(state.apps.map((a) => a.exe));

  return {
    tick,
    getState: () => state,
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    async setEnabled(enabled) {
      commit({ ...state, enabled });
    },
    async setTarget(exe, target) {
      commit({ ...state, apps: state.apps.map((a) => (a.exe === exe ? { ...a, target } : a)) });
    },
    async addApp(p, target) {
      if (known().has(p.exe)) return;
      const app: AppRule = { ...p, target, running: true, connections: 0, downBps: 0, upBps: 0 };
      commit({ ...state, apps: [...state.apps, app] });
    },
    async removeApp(exe) {
      commit({ ...state, apps: state.apps.filter((a) => a.exe !== exe) });
    },
    async listProcesses() {
      const k = known();
      return PROCESSES.filter((p) => !k.has(p.exe));
    },
    async startRouting() {
      if (state.mode === 'stopped') commit({ ...state, mode: state.autostart ? 'service' : 'host' });
    },
    async stopRouting() {
      commit({ ...state, mode: 'stopped' });
    },
    async setAutostart(autostart) {
      // Like the real engine: turning it on hands over from the app-started host to the service.
      const mode: EngineMode = autostart && state.mode === 'host' ? 'service' : state.mode;
      commit({ ...state, autostart, mode });
    },
    async setLanguage() {},
  };
}
