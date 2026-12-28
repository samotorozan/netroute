// Contract between the UI and the NetRoute engine, implemented by the mock and the Tauri client.

export type Target = 'home' | 'mobile';

export type NetworkKind = 'ethernet' | 'wifi' | 'tether';

export interface NetworkStatus {
  id: Target;
  /** Windows adapter names in use, primary first. */
  adapters: string[];
  /** Driver description of the primary adapter. */
  description: string;
  kind: NetworkKind;
  up: boolean;
  pingMs: number | null;
  jitterMs: number | null;
  lossPct: number;
  downBps: number;
  upBps: number;
  /** Most recent ping samples, oldest first. */
  pingHistory: number[];
}

export interface AppRule {
  exe: string;
  name: string;
  target: Target;
  running: boolean;
  connections: number;
  downBps: number;
  upBps: number;
  /** Valve games: relay traffic skips the TUN and uses a native route over the phone. */
  valveBypass?: boolean;
}

export interface UsageStats {
  todayBytes: number;
  monthBytes: number;
}

/** Something the engine wants the user to know. Texts are in i18n.ts. */
export interface Problem {
  code: 'no_home' | 'singbox_failed' | 'internal';
  /** Technical detail, in English. */
  detail?: string;
}

/** How the engine runs: as the Windows service, as an elevated process the app started, or not at all. */
export type EngineMode = 'service' | 'host' | 'stopped';

export interface ServiceState {
  mode: EngineMode;
  /** "Start with Windows": the engine is installed as a service. */
  autostart: boolean;
  problem: Problem | null;
  enabled: boolean;
  networks: NetworkStatus[];
  apps: AppRule[];
  mobileUsage: UsageStats;
}

export interface ProcessInfo {
  exe: string;
  name: string;
}

export interface NetRouteService {
  getState(): ServiceState;
  subscribe(listener: () => void): () => void;
  setEnabled(enabled: boolean): Promise<void>;
  setTarget(exe: string, target: Target): Promise<void>;
  addApp(process: ProcessInfo, target: Target): Promise<void>;
  removeApp(exe: string): Promise<void>;
  /** Running processes that are not in the rule list yet. */
  listProcesses(): Promise<ProcessInfo[]>;
  /** Starts the engine (may show a UAC prompt unless autostart is on). */
  startRouting(): Promise<void>;
  /** Stops the engine: everything goes back to normal Windows routing. */
  stopRouting(): Promise<void>;
  setAutostart(enabled: boolean): Promise<void>;
  /** Language of the tray menu, which the window does not draw. */
  setLanguage(lang: 'tr' | 'en'): Promise<void>;
}
