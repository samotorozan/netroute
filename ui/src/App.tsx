import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { AddAppDialog } from './components/AddAppDialog';
import { AppTile } from './components/AppTile';
import { AlertIcon, GearIcon, PlusIcon, PowerIcon } from './components/icons';
import { NetworkCard } from './components/NetworkCard';
import { SettingsDialog } from './components/SettingsDialog';
import type { AppRule, NetRouteService, ProcessInfo, Target } from './service/types';

type Filter = 'all' | 'mobile' | 'running';

const FILTERS: { id: Filter; label: string; test: (a: AppRule) => boolean }[] = [
  { id: 'all', label: 'Tümü', test: () => true },
  { id: 'mobile', label: 'Mobilde', test: (a) => a.target === 'mobile' },
  { id: 'running', label: 'Çalışan', test: (a) => a.running },
];

const TARGET_TEXT: Record<Target, string> = { home: 'ev internetine', mobile: 'mobil veriye' };

function useToast() {
  const [text, setText] = useState<string | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const show = useCallback((t: string) => {
    setText(t);
    clearTimeout(timer.current);
    timer.current = setTimeout(() => setText(null), 4000);
  }, []);
  useEffect(() => () => clearTimeout(timer.current), []);
  return [text, show] as const;
}

function errorText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

export default function App({ service }: { service: NetRouteService }) {
  const state = useSyncExternalStore(service.subscribe, service.getState);
  const [filter, setFilter] = useState<Filter>('all');
  const [adding, setAdding] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [toast, showToast] = useToast();

  const { mode, autostart, problem, enabled, networks, apps, mobileUsage } = state;
  const running = mode !== 'stopped';
  const onMobile = apps.filter((a) => a.target === 'mobile').length;
  const shown = apps.filter(FILTERS.find((f) => f.id === filter)!.test);

  /** Runs an action, reporting failures in the toast instead of throwing. */
  const attempt = async (fn: () => Promise<void>, ok?: string) => {
    setBusy(true);
    try {
      await fn();
      if (ok) showToast(ok);
    } catch (e) {
      showToast(`Olmadı: ${errorText(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const setTarget = (app: AppRule, target: Target) => {
    if (app.target === target) return;
    void attempt(
      () => service.setTarget(app.exe, target),
      `${app.name} ${TARGET_TEXT[target]} alındı · açık bağlantılar yeniden kuruluyor`,
    );
  };

  const add = (p: ProcessInfo, target: Target) => {
    setAdding(false);
    void attempt(() => service.addApp(p, target), `${p.name} eklendi · ${TARGET_TEXT[target]} yönlendiriliyor`);
  };

  const remove = (app: AppRule) =>
    void attempt(() => service.removeApp(app.exe), `${app.name} listeden kaldırıldı · artık ev internetinden`);

  const start = () =>
    void attempt(
      () => service.startRouting(),
      autostart ? 'Başlatılıyor…' : 'Başlatılıyor… Windows yönetici izni isteyebilir',
    );

  const stop = () => void attempt(() => service.stopRouting(), 'Durduruldu · her şey ev internetinden');

  const setAutostart = (on: boolean) =>
    void attempt(
      () => service.setAutostart(on),
      on ? 'Windows açılışında başlayacak' : 'Artık Windows açılışında başlamayacak',
    );

  const closeDialog = useCallback(() => setAdding(false), []);
  const closeSettings = useCallback(() => setSettingsOpen(false), []);
  const loadProcesses = useCallback(() => service.listProcesses(), [service]);

  const status = !running
    ? 'Yönlendirme çalışmıyor · her şey ev internetinden'
    : enabled
      ? `Yönlendirme açık · ${onMobile} uygulama mobilde`
      : 'Yönlendirme kapalı · her şey ev internetinden';

  return (
    <div className="app">
      <header className="top">
        <div className="brand">
          <span className="wordmark">NetRoute</span>
          <span className="divider" aria-hidden="true" />
          <span className="status-line">{status}</span>
        </div>
        <div className="pills">
          {running ? (
            <button
              type="button"
              className={`pill${enabled ? ' pill--on' : ''}`}
              aria-pressed={enabled}
              onClick={() => void attempt(() => service.setEnabled(!enabled))}
            >
              <PowerIcon /> {enabled ? 'Yönlendirme açık' : 'Yönlendirme kapalı'}
            </button>
          ) : (
            <button type="button" className="pill pill--on" disabled={busy} onClick={start}>
              <PowerIcon /> Başlat
            </button>
          )}
          <button type="button" className="pill" onClick={() => setAdding(true)}>
            <PlusIcon /> Uygulama ekle
          </button>
          <button type="button" className="pill pill--icon" aria-label="Ayarlar" onClick={() => setSettingsOpen(true)}>
            <GearIcon />
          </button>
        </div>
      </header>

      {running && problem && (
        <p className="banner banner--warn" role="alert">
          <AlertIcon /> {problem}
        </p>
      )}

      <div className="nets">
        {networks.map((n) => (
          <NetworkCard
            key={n.id}
            net={n}
            idle={!running || (n.id === 'mobile' && !enabled)}
            appsLabel={n.id === 'home' ? 'Diğer her şey' : running && enabled ? `${onMobile} uygulama` : 'Kullanılmıyor'}
            usage={n.id === 'mobile' ? mobileUsage : undefined}
          />
        ))}
      </div>

      <div className="section-head">
        <h1 className="section-title">Uygulamalar</h1>
        <div className="pills pills--small" role="toolbar" aria-label="Filtre">
          {FILTERS.map((f) => (
            <button
              key={f.id}
              type="button"
              className={`pill${filter === f.id ? ' pill--on' : ''}`}
              aria-pressed={filter === f.id}
              onClick={() => setFilter(f.id)}
            >
              {f.label} <span className="pill__count">{apps.filter(f.test).length}</span>
            </button>
          ))}
        </div>
      </div>

      <div className={`tray${running && enabled ? '' : ' tray--off'}`}>
        {shown.map((a) => (
          <AppTile key={a.exe} app={a} onTarget={(t) => setTarget(a, t)} onRemove={() => remove(a)} />
        ))}
        {filter === 'all' && (
          <button type="button" className="tile tile--add" onClick={() => setAdding(true)}>
            <PlusIcon width={28} height={28} />
            <span>Program ekle</span>
          </button>
        )}
        {shown.length === 0 && filter !== 'all' && <p className="muted tray__empty">Burada henüz uygulama yok.</p>}
      </div>

      <div className="toast-slot" role="status" aria-live="polite">
        {toast && <div className="toast">{toast}</div>}
      </div>

      {adding && <AddAppDialog load={loadProcesses} onAdd={add} onClose={closeDialog} />}
      {settingsOpen && (
        <SettingsDialog
          mode={mode}
          autostart={autostart}
          busy={busy}
          onAutostart={setAutostart}
          onStart={start}
          onStop={stop}
          onClose={closeSettings}
        />
      )}
    </div>
  );
}
