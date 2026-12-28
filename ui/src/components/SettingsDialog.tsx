import { useId } from 'react';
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
  onClose: () => void;
}

const MODE_TEXT: Record<EngineMode, string> = {
  service: 'Windows hizmeti olarak çalışıyor',
  host: 'Uygulama tarafından başlatıldı',
  stopped: 'Çalışmıyor · her şey ev internetinden',
};

export function SettingsDialog({ mode, autostart, busy, onAutostart, onStart, onStop, onClose }: Props) {
  const labelId = useId();
  const descId = useId();
  return (
    <Sheet title="Ayarlar" onClose={onClose}>
      <div className="setting">
        <div className="setting__text">
          <span id={labelId} className="setting__label">
            Windows açılışında başlat
          </span>
          <p id={descId} className="muted">
            Bilgisayar açılınca yönlendirme kendiliğinden başlar ve her seferinde yönetici izni sorulmaz.
            {!autostart && ' Açarken Windows bir kez izin ister.'}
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
          <span className="setting__label">Durum</span>
          <p className="muted">{MODE_TEXT[mode]}</p>
        </div>
        {mode === 'stopped' ? (
          <button type="button" className="pill pill--small" disabled={busy} onClick={onStart}>
            <PowerIcon /> Başlat
          </button>
        ) : (
          <button type="button" className="pill pill--small" disabled={busy} onClick={onStop}>
            <PowerIcon /> Durdur
          </button>
        )}
      </div>
    </Sheet>
  );
}
