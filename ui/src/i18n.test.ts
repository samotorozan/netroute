import { describe, expect, it } from 'vitest';
import { errorText, initialLang, networkDetail, problemText, textsFor } from './i18n';
import type { NetworkStatus } from './service/types';

const net = (over: Partial<NetworkStatus>): NetworkStatus => ({
  id: 'home', adapters: ['Ethernet', 'Wi-Fi'], description: '', kind: 'ethernet', up: true,
  pingMs: 1, jitterMs: 1, lossPct: 0, downBps: 0, upBps: 0, pingHistory: [], ...over,
});
const [tr, en] = [textsFor('tr'), textsFor('en')];

describe('initialLang', () => {
  it.each([
    [null, 'tr-TR', 'tr'],
    [null, 'en-US', 'en'],
    [null, 'de-DE', 'en'],
    ['en', 'tr-TR', 'en'],
    ['xx', 'tr', 'tr'],
  ])('saved %s, system %s -> %s', (saved, system, lang) => expect(initialLang(saved, system)).toBe(lang));
});

describe('networkDetail', () => {
  it('describes home adapters in both languages', () => {
    expect(networkDetail(tr, net({}), true)).toBe('Ethernet · yedek Wi-Fi');
    expect(networkDetail(en, net({}), true)).toBe('Ethernet · backup Wi-Fi');
    expect(networkDetail(en, net({ adapters: ['Wi-Fi'] }), true)).toBe('Wi-Fi');
  });
  it('tells an iPhone from another phone', () => {
    const phone = net({ id: 'mobile', adapters: ['Ethernet 4'], description: 'Apple Mobile Device Ethernet' });
    expect(networkDetail(tr, phone, true)).toBe('iPhone · USB');
    expect(networkDetail(tr, { ...phone, description: 'Remote NDIS based Internet Sharing Device' }, true)).toBe('Telefon · USB');
  });
  it('says what is missing', () => {
    expect(networkDetail(tr, net({ up: false, adapters: [] }), true)).toBe('Bağlı değil');
    expect(networkDetail(en, net({ id: 'mobile', up: false, adapters: [] }), true)).toBe('Phone not connected');
    expect(networkDetail(en, net({}), false)).toBe('Not running');
  });
});

describe('messages', () => {
  it('translates codes and passes other errors through', () => {
    expect(errorText(en, 'cancelled')).toBe('administrator permission was not given');
    expect(errorText(tr, new Error('disk full'))).toBe('disk full');
    expect(problemText(tr, { code: 'no_home' })).toBe('Ev interneti bağlı değil');
    expect(problemText(en, { code: 'singbox_failed', detail: 'x' })).toMatch(/sing-box.*\(x\)$/);
  });
  it('uses English plurals', () => {
    expect(en.appCount(1)).toBe('1 app');
    expect(en.appCount(2)).toBe('2 apps');
  });
});
