import { useId } from 'react';
import { LANGS, useI18n, type Lang } from '../i18n';
import type { EngineMode } from '../service/types';
import { PowerIcon } from './icons';
import { Sheet } from './Sheet';

interface Props {
  mode: EngineMode;
  autostart: boolean;
  busy: boolean;
  onAutostart: (enabled: boolean) => void;
  onStart: () => void;
  onStop: () => void;
  onLang: (lang: Lang) => void;
  onClose: () => void;
}

export function SettingsDialog({ mode, autostart, busy, onAutostart, onStart, onStop, onLang, onClose }: Props) {
  const { t, lang } = useI18n();
  const labelId = useId();
  const descId = useId();
  return (
    <Sheet title={t.settings} onClose={onClose}>
      <div className="setting">
        <div className="setting__text">
          <span id={labelId} className="setting__label">
            {t.autostart}
          </span>
          <p id={descId} className="muted">
            {t.autostartHint}
            {!autostart && ` ${t.autostartOnce}`}
          </p>
        </div>
        <button
          type="button"
          role="switch"
          className="switch"
          aria-checked={autostart}
          aria-labelledby={labelId}
          aria-describedby={descId}
          disabled={busy}
          onClick={() => onAutostart(!autostart)}
        >
          <span className="switch__knob" aria-hidden="true" />
        </button>
      </div>

      <div className="setting">
        <div className="setting__text">
          <span className="setting__label">{t.state}</span>
          <p className="muted">{t.mode[mode]}</p>
          <p className="muted">{t.trayHint}</p>
        </div>
        {mode === 'stopped' ? (
          <button type="button" className="pill pill--small" disabled={busy} onClick={onStart}>
            <PowerIcon /> {t.start}
          </button>
        ) : (
          <button type="button" className="pill pill--small" disabled={busy} onClick={onStop}>
            <PowerIcon /> {t.stop}
          </button>
        )}
      </div>

      <div className="setting">
        <span className="setting__label">{t.language}</span>
        <div className="seg seg--fit" role="group" aria-label={t.language}>
          {LANGS.map((l) => (
            <button key={l.id} type="button" lang={l.id} aria-pressed={lang === l.id} onClick={() => onLang(l.id)}>
              {l.label}
            </button>
          ))}
        </div>
      </div>
    </Sheet>
  );
}
