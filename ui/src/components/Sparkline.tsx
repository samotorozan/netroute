interface Props {
  values: number[];
  /** Values are drawn on a 0..max scale; spikes above max stretch the scale. */
  max?: number;
  className?: string;
}

const W = 300;
const H = 56;

export function Sparkline({ values, max = 100, className }: Props) {
  if (values.length < 2) return null;
  const top = Math.max(max, ...values);
  const step = W / (values.length - 1);
  const pts = values.map((v, i) => `${(i * step).toFixed(1)},${(H - (v / top) * (H - 4) - 2).toFixed(1)}`);
  const line = `M${pts.join(' L')}`;
  return (
    <svg className={className} viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" aria-hidden="true">
      <path d={`${line} L${W},${H} L0,${H} Z`} fill="currentColor" opacity="0.10" />
      <path d={line} fill="none" stroke="currentColor" strokeWidth="1.6" vectorEffect="non-scaling-stroke" />
    </svg>
  );
}
