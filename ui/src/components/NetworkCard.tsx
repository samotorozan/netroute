import { formatBytes, formatMs, formatRate } from '../format';
import { useI18n } from '../i18n';
import type { NetworkStatus, UsageStats } from '../service/types';
import { EthernetIcon, PhoneIcon, WifiIcon } from './icons';
import { Sparkline } from './Sparkline';

const KIND_ICON = { ethernet: EthernetIcon, wifi: WifiIcon, tether: PhoneIcon };

function quality(ping: number | null): 'good' | 'warn' | 'bad' | 'off' {
  if (ping == null) return 'off';
  if (ping < 45) return 'good';
  if (ping < 90) return 'warn';
  return 'bad';
}

interface Props {
  net: NetworkStatus;
  /** Second line, e.g. "iPhone · USB". */
  detail: string;
  /** e.g. "2 apps" or "Everything else". */
  appsLabel: string;
  idle?: boolean;
  usage?: UsageStats;
}

export function NetworkCard({ net, detail, appsLabel, idle, usage }: Props) {
  const { t, lang } = useI18n();
  const name = t.network[net.id];
  const Icon = KIND_ICON[net.kind];
  const q = net.up ? quality(net.pingMs) : 'off';
  return (
    <section className={`net net--${net.id}${idle ? ' net--idle' : ''}`} aria-label={name}>
      <header className="net__head">
        <span className="net__icon">
          <Icon />
        </span>
        <div>
          <h2 className="net__name">{name}</h2>
          <p className="net__detail">{detail}</p>
        </div>
        <span className={`net__state dot--${q}`}>
          {net.up ? (idle ? t.standby : t.connected) : idle ? t.off : t.notConnected}
        </span>
      </header>

      <div className="net__ping">
        {net.pingMs == null ? (
          <span className="net__ping-value net__ping-value--none">—</span>
        ) : (
          <>
            <span className="net__ping-value">{net.pingMs}</span>
            <span className="net__ping-unit">ms</span>
          </>
        )}
        <span className="net__apps">{appsLabel}</span>
      </div>

      <Sparkline className="net__spark" values={net.pingHistory} />

      <dl className="net__stats">
        <div>
          <dt>{t.jitter}</dt>
          <dd>{formatMs(net.jitterMs, lang)}</dd>
        </div>
        <div>
          <dt>{t.loss}</dt>
          <dd>{t.percent(net.lossPct)}</dd>
        </div>
        <div>
          <dt>{t.download}</dt>
          <dd>{formatRate(net.downBps, lang)}</dd>
        </div>
        <div>
          <dt>{t.upload}</dt>
          <dd>{formatRate(net.upBps, lang)}</dd>
        </div>
      </dl>

      {usage && (
        <p className="net__usage">
          {t.today} <strong>{formatBytes(usage.todayBytes, lang)}</strong>
          <span className="sep" aria-hidden="true" />
          {t.thisMonth} <strong>{formatBytes(usage.monthBytes, lang)}</strong>
        </p>
      )}
    </section>
  );
}
