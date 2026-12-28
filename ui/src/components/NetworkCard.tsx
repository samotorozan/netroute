import { formatBytes, formatMs, formatRate } from '../format';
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
  /** e.g. "2 uygulama" or "Diğer her şey". */
  appsLabel: string;
  idle?: boolean;
  usage?: UsageStats;
}

export function NetworkCard({ net, appsLabel, idle, usage }: Props) {
  const Icon = KIND_ICON[net.kind];
  const q = net.up ? quality(net.pingMs) : 'off';
  return (
    <section className={`net net--${net.id}${idle ? ' net--idle' : ''}`} aria-label={net.name}>
      <header className="net__head">
        <span className="net__icon">
          <Icon />
        </span>
        <div>
          <h2 className="net__name">{net.name}</h2>
          <p className="net__detail">{net.detail}</p>
        </div>
        <span className={`net__state dot--${q}`}>
          {net.up ? (idle ? 'Beklemede' : 'Bağlı') : idle ? 'Kapalı' : 'Bağlı değil'}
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
          <dt>Jitter</dt>
          <dd>{formatMs(net.jitterMs)}</dd>
        </div>
        <div>
          <dt>Kayıp</dt>
          <dd>%{net.lossPct}</dd>
        </div>
        <div>
          <dt>İndirme</dt>
          <dd>{formatRate(net.downBps)}</dd>
        </div>
        <div>
          <dt>Yükleme</dt>
          <dd>{formatRate(net.upBps)}</dd>
        </div>
      </dl>

      {usage && (
        <p className="net__usage">
          Bugün <strong>{formatBytes(usage.todayBytes)}</strong>
          <span className="sep" aria-hidden="true" />
          Bu ay <strong>{formatBytes(usage.monthBytes)}</strong>
        </p>
      )}
    </section>
  );
}
