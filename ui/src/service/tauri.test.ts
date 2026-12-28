import { describe, expect, it } from 'vitest';
import { toServiceState, type WireState } from './tauri';

const wire: WireState = {
  mode: 'service',
  enabled: true,
  autostart: true,
  problem: null,
  networks: [
    {
      id: 'home', adapters: ['Ethernet', 'Wi-Fi'], description: 'Realtek PCIe 2.5GbE', kind: 'ethernet',
      up: true, pingMs: 31, jitterMs: 2.5, lossPct: 0, downBps: 1000, upBps: 10, pingHistory: [30, 31],
    },
    {
      id: 'mobile', adapters: ['Ethernet 4'], description: 'Apple Mobile Device Ethernet', kind: 'tether',
      up: true, pingMs: 22, jitterMs: 1, lossPct: 0, downBps: 0, upBps: 0, pingHistory: [22],
    },
  ],
  apps: [
    { exe: 'cs2.exe', name: 'Counter-Strike 2', target: 'mobile', running: true, connections: 0, downBps: 0, upBps: 0, valveBypass: true },
  ],
  mobileUsage: { todayBytes: 5, monthBytes: 9 },
};

describe('toServiceState', () => {
  it('names networks and describes adapters in Turkish', () => {
    const s = toServiceState(wire);
    expect(s.mode).toBe('service');
    expect(s.networks[0]).toMatchObject({ name: 'Ev İnterneti', detail: 'Ethernet · yedek Wi-Fi', kind: 'ethernet' });
    expect(s.networks[1]).toMatchObject({ name: 'Mobil Veri', detail: 'iPhone · USB', kind: 'tether' });
    expect(s.apps[0].valveBypass).toBe(true);
    expect(s.mobileUsage.monthBytes).toBe(9);
  });

  it('says when the phone or home internet is missing', () => {
    const s = toServiceState({
      ...wire,
      networks: [
        { ...wire.networks[0], adapters: [], up: false },
        { ...wire.networks[1], adapters: [], up: false, description: '' },
      ],
    });
    expect(s.networks[0].detail).toBe('Bağlı değil');
    expect(s.networks[1].detail).toBe('Telefon bağlı değil');
  });

  it('describes an Android phone', () => {
    const s = toServiceState({
      ...wire,
      networks: [wire.networks[0], { ...wire.networks[1], description: 'Remote NDIS based Internet Sharing Device' }],
    });
    expect(s.networks[1].detail).toBe('Telefon · USB');
  });

  it('shows saved apps while the engine is not running', () => {
    const s = toServiceState(null, undefined, {
      enabled: true,
      autostart: true,
      apps: [{ exe: 'Discord.exe', name: 'Discord', target: 'mobile' }],
    });
    expect(s.autostart).toBe(true);
    expect(s.apps[0]).toMatchObject({ exe: 'Discord.exe', target: 'mobile', running: false });
  });

  it('keeps the last known apps when the engine is not running', () => {
    const prev = toServiceState(wire);
    const s = toServiceState(null, prev);
    expect(s.mode).toBe('stopped');
    expect(s.apps).toEqual(prev.apps);
    expect(s.networks.every((n) => n.pingMs === null)).toBe(true);
  });
});
