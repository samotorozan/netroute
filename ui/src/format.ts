import type { Lang } from './i18n';

const LOCALE: Record<Lang, string> = { tr: 'tr-TR', en: 'en-US' };
const numberFormats = (lang: Lang) =>
  [0, 1].map((digits) => new Intl.NumberFormat(LOCALE[lang], { maximumFractionDigits: digits }));
const NF = { tr: numberFormats('tr'), en: numberFormats('en') };

function scaled(value: number, units: string[], lang: Lang): string {
  let i = 0;
  while (value >= 1000 && i < units.length - 1) {
    value /= 1000;
    i++;
  }
  return `${NF[lang][value < 100 ? 1 : 0].format(value)} ${units[i]}`;
}

/** Milliseconds, e.g. "2,4 ms" in Turkish and "2.4 ms" in English. */
export function formatMs(ms: number | null, lang: Lang): string {
  return ms == null ? '—' : `${NF[lang][1].format(ms)} ms`;
}

/** Bits per second, e.g. "1.2 Mb/s". Starts at kb/s so idle values stay readable. */
export function formatRate(bps: number, lang: Lang): string {
  return scaled(bps / 1000, ['kb/s', 'Mb/s', 'Gb/s'], lang);
}

/** Decimal byte units, e.g. "4.1 GB". */
export function formatBytes(bytes: number, lang: Lang): string {
  return scaled(bytes, ['B', 'KB', 'MB', 'GB', 'TB'], lang);
}
