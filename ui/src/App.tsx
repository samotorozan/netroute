import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import { AddAppDialog } from './components/AddAppDialog';
import { AppTile } from './components/AppTile';
import { AlertIcon, GearIcon, PlusIcon, PowerIcon } from './components/icons';
import { NetworkCard } from './components/NetworkCard';
import { SettingsDialog } from './components/SettingsDialog';
import { I18nContext, errorText, loadLang, networkDetail, problemText, saveLang, textsFor, type Lang, type Texts } from './i18n';
import type { AppRule, NetRouteService, ProcessInfo, Target } from './service/types';

type Filter = 'all' | 'mobile' | 'running';

const FILTERS: { id: Filter; label: (t: Texts) => string; test: (a: AppRule) => boolean }[] = [
  { id: 'all', label: (t) => t.filterAll, test: () => true },
  { id: 'mobile', label: (t) => t.filterMobile, test: (a) => a.target === 'mobile' },
  { id: 'running', label: (t) => t.filterRunning, test: (a) => a.running },
];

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

export default function App({ service }: { service: NetRouteService }) {
  const state = useSyncExternalStore(service.subscribe, service.getState);
  const [filter, setFilter] = useState<Filter>('all');
  const [adding, setAdding] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [toast, showToast] = useToast();
  const [lang, setLang] = useState<Lang>(loadLang);
  const t = textsFor(lang);
  const i18n = useMemo(() => ({ lang, t }), [lang, t]);

  useEffect(() => {
    document.documentElement.lang = lang;
    void service.setLanguage(lang);
  }, [lang, service]);

  const changeLang = (l: Lang) => {
    saveLang(l);
    setLang(l);
  };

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
      showToast(t.failed(errorText(t, e)));
    } finally {
      setBusy(false);
    }
  };

  const setTarget = (app: AppRule, target: Target) => {
    if (app.target === target) return;
    void attempt(
      () => service.setTarget(app.exe, target),
      t.moved(app.name, target),
    );
  };

  const add = (p: ProcessInfo, target: Target) => {
    setAdding(false);
    void attempt(() => service.addApp(p, target), t.added(p.name, target));
  };

  const remove = (app: AppRule) =>
    void attempt(() => service.removeApp(app.exe), t.removed(app.name));

  const start = () => {
    showToast(autostart ? t.starting : t.startingUac);
    void attempt(() => service.startRouting(), t.started);
  };

  const stop = () => void attempt(() => service.stopRouting(), t.stopped);

  const setAutostart = (on: boolean) =>
    void attempt(
      () => service.setAutostart(on),
      on ? t.autostartOn : t.autostartOff,
    );

  const closeDialog = useCallback(() => setAdding(false), []);
  const closeSettings = useCallback(() => setSettingsOpen(false), []);
  const loadProcesses = useCallback(() => service.listProcesses(), [service]);

  const status = !running
    ? t.statusStopped
    : enabled
      ? t.statusOn(onMobile)
      : t.statusOff;

  return (
    <I18nContext value={i18n}>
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
              <PowerIcon /> {enabled ? t.routingOn : t.routingOff}
            </button>
          ) : (
            <button type="button" className="pill pill--on" disabled={busy} onClick={start}>
              <PowerIcon /> {t.start}
            </button>
          )}
          <button type="button" className="pill" onClick={() => setAdding(true)}>
            <PlusIcon /> {t.addApp}
          </button>
          <button type="button" className="pill pill--icon" aria-label={t.settings} onClick={() => setSettingsOpen(true)}>
            <GearIcon />
          </button>
        </div>
      </header>

      {running && problem && (
        <p className="banner banner--warn" role="alert">
          <AlertIcon /> {problemText(t, problem)}
        </p>
      )}

      <div className="nets">
        {networks.map((n) => (
          <NetworkCard
            key={n.id}
            net={n}
            detail={networkDetail(t, n, running)}
            idle={!running || (n.id === 'mobile' && !enabled)}
            appsLabel={n.id === 'home' ? t.everythingElse : running && enabled ? t.appCount(onMobile) : t.unused}
            usage={n.id === 'mobile' ? mobileUsage : undefined}
          />
        ))}
      </div>

      <div className="section-head">
        <h1 className="section-title">{t.apps}</h1>
        <div className="pills pills--small" role="toolbar" aria-label={t.filter}>
          {FILTERS.map((f) => (
            <button
              key={f.id}
              type="button"
              className={`pill${filter === f.id ? ' pill--on' : ''}`}
              aria-pressed={filter === f.id}
              onClick={() => setFilter(f.id)}
            >
              {f.label(t)} <span className="pill__count">{apps.filter(f.test).length}</span>
            </button>
          ))}
        </div>
      </div>

      <div className={`tray${running && enabled ? '' : ' tray--off'}`}>
        {shown.map((a) => (
          <AppTile key={a.exe} app={a} onTarget={(target) => setTarget(a, target)} onRemove={() => remove(a)} />
        ))}
        {filter === 'all' && (
          <button type="button" className="tile tile--add" onClick={() => setAdding(true)}>
            <PlusIcon width={28} height={28} />
            <span>{t.addProgram}</span>
          </button>
        )}
        {shown.length === 0 && filter !== 'all' && <p className="muted tray__empty">{t.noApps}</p>}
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
          onLang={changeLang}
          onClose={closeSettings}
        />
      )}
    </div>
    </I18nContext>
  );
}
