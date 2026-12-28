const nf = [0, 1].map(
  (digits) => new Intl.NumberFormat('tr-TR', { maximumFractionDigits: digits }),
);

function scaled(value: number, units: string[]): string {
  let i = 0;
  while (value >= 1000 && i < units.length - 1) {
    value /= 1000;
    i++;
  }
  return `${nf[value < 100 ? 1 : 0].format(value)} ${units[i]}`;
}

/** Milliseconds with a Turkish decimal comma, e.g. "2,4 ms". */
export function formatMs(ms: number | null): string {
  return ms == null ? '—' : `${nf[1].format(ms)} ms`;
}

/** Bits per second, e.g. "1,2 Mb/s". Starts at kb/s so idle values stay readable. */
export function formatRate(bps: number): string {
  return scaled(bps / 1000, ['kb/s', 'Mb/s', 'Gb/s']);
}

/** Decimal byte units, e.g. "4,1 GB". */
export function formatBytes(bytes: number): string {
  return scaled(bytes, ['B', 'KB', 'MB', 'GB', 'TB']);
}
