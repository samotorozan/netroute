import { formatRate } from '../format';
import { useI18n } from '../i18n';
import type { AppRule, Target } from '../service/types';
import { BoltIcon, CloseIcon } from './icons';
import { Monogram } from './Monogram';

interface Props {
  app: AppRule;
  onTarget: (target: Target) => void;
  onRemove: () => void;
}

export function TargetSwitch({ value, onChange }: { value?: Target; onChange: (t: Target) => void }) {
  const { t } = useI18n();
  return (
    <div className="seg">
      <button type="button" aria-pressed={value === 'home'} onClick={() => onChange('home')}>
        {t.target.home}
      </button>
      <button type="button" className="seg__mobile" aria-pressed={value === 'mobile'} onClick={() => onChange('mobile')}>
        {t.target.mobile}
      </button>
    </div>
  );
}

export function AppTile({ app, onTarget, onRemove }: Props) {
  const { t, lang } = useI18n();
  return (
    <div role="group" aria-label={app.name} className={`tile tile--${app.target}`}>
      <div className="tile__top">
        <Monogram name={app.name} exe={app.exe} />
        <button type="button" className="tile__remove" aria-label={t.remove(app.name)} onClick={onRemove}>
          <CloseIcon width={16} height={16} />
        </button>
      </div>
      <div className="tile__name" title={app.exe}>
        {app.name}
      </div>
      <div className="tile__meta">
        {app.running ? (
          <>
            <span className="live-dot" aria-hidden="true" />
            {t.connections(app.connections)} · ↓ {formatRate(app.downBps, lang)}
          </>
        ) : (
          <span className="muted">{t.notRunning}</span>
        )}
      </div>
      {app.valveBypass && app.target === 'mobile' && (
        <div className="tile__badge" title={t.directRouteHint}>
          <BoltIcon width={14} height={14} /> {t.directRoute}
        </div>
      )}
      <TargetSwitch value={app.target} onChange={onTarget} />
    </div>
  );
}
