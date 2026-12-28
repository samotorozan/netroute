// Texts and number formats of the app, in Turkish and English.
import { createContext, useContext } from 'react';
import type { EngineMode, NetworkStatus, Problem, Target } from './service/types';

export type Lang = 'tr' | 'en';
export const LANGS: { id: Lang; label: string }[] = [
  { id: 'tr', label: 'Türkçe' },
  { id: 'en', label: 'English' },
];

const STORAGE_KEY = 'netroute.lang';

const tr = {
  // header
  statusStopped: 'Yönlendirme çalışmıyor · her şey ev internetinden',
  statusOn: (n: number) => `Yönlendirme açık · ${n} uygulama mobilde`,
  statusOff: 'Yönlendirme kapalı · her şey ev internetinden',
  routingOn: 'Yönlendirme açık',
  routingOff: 'Yönlendirme kapalı',
  start: 'Başlat',
  stop: 'Durdur',
  addApp: 'Uygulama ekle',
  settings: 'Ayarlar',

  // networks
  network: { home: 'Ev İnterneti', mobile: 'Mobil Veri' } as Record<Target, string>,
  notRunning: 'Çalışmıyor',
  notConnected: 'Bağlı değil',
  phoneNotConnected: 'Telefon bağlı değil',
  phone: 'Telefon',
  backup: 'yedek',
  connected: 'Bağlı',
  standby: 'Beklemede',
  off: 'Kapalı',
  everythingElse: 'Diğer her şey',
  appCount: (n: number) => `${n} uygulama`,
  unused: 'Kullanılmıyor',
  jitter: 'Jitter',
  loss: 'Kayıp',
  percent: (n: number) => `%${n}`,
  download: 'İndirme',
  upload: 'Yükleme',
  today: 'Bugün',
  thisMonth: 'Bu ay',

  // apps
  apps: 'Uygulamalar',
  filter: 'Filtre',
  filterAll: 'Tümü',
  filterMobile: 'Mobilde',
  filterRunning: 'Çalışan',
  addProgram: 'Program ekle',
  noApps: 'Burada henüz uygulama yok.',
  target: { home: 'Ev', mobile: 'Mobil' } as Record<Target, string>,
  remove: (name: string) => `Kaldır: ${name}`,
  connections: (n: number) => `${n} bağlantı`,
  directRoute: 'Doğrudan rota',
  directRouteHint: 'Oyun trafiği sanal ağdan geçmeden doğrudan telefondan çıkar',

  // add dialog
  addSubtitle: 'Şu an açık olan programlar. Hangi ağdan çıkacağını seç.',
  search: 'Program ara',
  loading: 'Yükleniyor…',
  noMatch: 'Eşleşen program yok.',
  close: 'Kapat',

  // settings
  autostart: 'Windows açılışında başlat',
  autostartHint: 'Bilgisayar açılınca yönlendirme kendiliğinden başlar ve her seferinde yönetici izni sorulmaz.',
  autostartOnce: 'Açarken Windows bir kez izin ister.',
  state: 'Durum',
  mode: {
    service: 'Windows hizmeti olarak çalışıyor',
    host: 'Uygulama tarafından başlatıldı',
    stopped: 'Çalışmıyor · her şey ev internetinden',
  } as Record<EngineMode, string>,
  trayHint: 'Pencereyi kapatınca NetRoute saatin yanındaki simgede kalır.',
  language: 'Dil',

  // messages
  moved: (app: string, to: Target) =>
    `${app} ${to === 'home' ? 'ev internetine' : 'mobil veriye'} alındı · açık bağlantılar yeniden kuruluyor`,
  added: (app: string, to: Target) =>
    `${app} eklendi · ${to === 'home' ? 'ev internetine' : 'mobil veriye'} yönlendiriliyor`,
  removed: (app: string) => `${app} listeden kaldırıldı · artık ev internetinden`,
  starting: 'Başlatılıyor…',
  startingUac: 'Başlatılıyor… Windows yönetici izni isteyebilir',
  started: 'Yönlendirme başladı',
  stopped: 'Durduruldu · her şey ev internetinden',
  autostartOn: 'Windows açılışında başlayacak',
  autostartOff: 'Artık Windows açılışında başlamayacak',
  failed: (reason: string) => `Olmadı: ${reason}`,
  errors: {
    not_running: 'yönlendirme çalışmıyor, önce Başlat düğmesine bas',
    cancelled: 'yönetici izni verilmedi',
    engine_missing: 'netroute.exe bulunamadı, NetRoute’u yeniden kur',
    engine_failed: 'yönlendirme motoru yanıt vermedi',
    service_failed: 'Windows hizmeti ayarlanamadı',
  } as Record<string, string>,
  problems: {
    no_home: 'Ev interneti bağlı değil',
    singbox_failed: 'Yönlendirme çekirdeği (sing-box) başlatılamadı, yeniden deneniyor',
    internal: 'Beklenmeyen bir sorun oluştu',
  } as Record<Problem['code'], string>,
};

export type Texts = typeof tr;

const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? '' : 's'}`;

const en: Texts = {
  statusStopped: 'Routing is not running · everything uses home internet',
  statusOn: (n) => `Routing on · ${plural(n, 'app')} on mobile`,
  statusOff: 'Routing off · everything uses home internet',
  routingOn: 'Routing on',
  routingOff: 'Routing off',
  start: 'Start',
  stop: 'Stop',
  addApp: 'Add app',
  settings: 'Settings',

  network: { home: 'Home Internet', mobile: 'Mobile Data' },
  notRunning: 'Not running',
  notConnected: 'Not connected',
  phoneNotConnected: 'Phone not connected',
  phone: 'Phone',
  backup: 'backup',
  connected: 'Connected',
  standby: 'Standby',
  off: 'Off',
  everythingElse: 'Everything else',
  appCount: (n) => plural(n, 'app'),
  unused: 'Not used',
  jitter: 'Jitter',
  loss: 'Loss',
  percent: (n) => `${n}%`,
  download: 'Download',
  upload: 'Upload',
  today: 'Today',
  thisMonth: 'This month',

  apps: 'Apps',
  filter: 'Filter',
  filterAll: 'All',
  filterMobile: 'On mobile',
  filterRunning: 'Running',
  addProgram: 'Add a program',
  noApps: 'No apps here yet.',
  target: { home: 'Home', mobile: 'Mobile' },
  remove: (name) => `Remove: ${name}`,
  connections: (n) => plural(n, 'connection'),
  directRoute: 'Direct route',
  directRouteHint: 'Game traffic leaves over the phone directly, without the virtual network',

  addSubtitle: 'Programs that are open now. Choose the network each one uses.',
  search: 'Search programs',
  loading: 'Loading…',
  noMatch: 'No matching program.',
  close: 'Close',

  autostart: 'Start with Windows',
  autostartHint: 'Routing starts when the PC starts, without asking for administrator permission each time.',
  autostartOnce: 'Windows asks for permission once when you turn this on.',
  state: 'Status',
  mode: {
    service: 'Running as a Windows service',
    host: 'Started by the app',
    stopped: 'Not running · everything uses home internet',
  },
  trayHint: 'When you close the window, NetRoute stays in the icon next to the clock.',
  language: 'Language',

  moved: (app, to) => `${app} moved to ${to === 'home' ? 'home internet' : 'mobile data'} · reconnecting`,
  added: (app, to) => `${app} added · using ${to === 'home' ? 'home internet' : 'mobile data'}`,
  removed: (app) => `${app} removed · now uses home internet`,
  starting: 'Starting…',
  startingUac: 'Starting… Windows may ask for administrator permission',
  started: 'Routing started',
  stopped: 'Stopped · everything uses home internet',
  autostartOn: 'NetRoute will start with Windows',
  autostartOff: 'NetRoute will no longer start with Windows',
  failed: (reason) => `Failed: ${reason}`,
  errors: {
    not_running: 'routing is not running, press Start first',
    cancelled: 'administrator permission was not given',
    engine_missing: 'netroute.exe was not found, reinstall NetRoute',
    engine_failed: 'the routing engine did not answer',
    service_failed: 'the Windows service could not be set up',
  },
  problems: {
    no_home: 'Home internet is not connected',
    singbox_failed: 'The routing core (sing-box) could not start, trying again',
    internal: 'Something unexpected went wrong',
  },
};

const TEXTS: Record<Lang, Texts> = { tr, en };

/** The saved choice, otherwise the Windows display language. */
export function initialLang(saved: string | null, system: string): Lang {
  if (saved === 'tr' || saved === 'en') return saved;
  return system.toLowerCase().startsWith('tr') ? 'tr' : 'en';
}

export function loadLang(): Lang {
  return initialLang(localStorage.getItem(STORAGE_KEY), navigator.language);
}

export function saveLang(lang: Lang) {
  localStorage.setItem(STORAGE_KEY, lang);
}

export function textsFor(lang: Lang): Texts {
  return TEXTS[lang];
}

export interface I18n {
  lang: Lang;
  t: Texts;
}

export const I18nContext = createContext<I18n>({ lang: 'tr', t: tr });
export const useI18n = () => useContext(I18nContext);

/** Second line of a network card, e.g. "Ethernet · backup Wi-Fi" or "iPhone · USB". */
export function networkDetail(t: Texts, n: NetworkStatus, running: boolean): string {
  if (!running) return t.notRunning;
  if (!n.up || n.adapters.length === 0) return n.id === 'home' ? t.notConnected : t.phoneNotConnected;
  if (n.id === 'mobile') return `${/apple/i.test(n.description) ? 'iPhone' : t.phone} · USB`;
  const [primary, backup] = n.adapters;
  return backup ? `${primary} · ${t.backup} ${backup}` : primary;
}

export function problemText(t: Texts, p: Problem): string {
  const text = t.problems[p.code] ?? t.problems.internal;
  return p.detail ? `${text} (${p.detail})` : text;
}

/** Known error codes in the user's language; anything else as it came. */
export function errorText(t: Texts, e: unknown): string {
  const raw = e instanceof Error ? e.message : String(e);
  return t.errors[raw] ?? raw;
}
