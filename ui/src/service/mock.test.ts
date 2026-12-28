import { describe, expect, it, vi } from 'vitest';
import { createMockService } from './mock';

const app = (s: ReturnType<typeof createMockService>, exe: string) =>
  s.getState().apps.find((a) => a.exe === exe);

describe('mock service', () => {
  it('starts enabled with home and mobile networks', () => {
    const s = createMockService({ autoTick: false });
    const st = s.getState();
    expect(st.enabled).toBe(true);
    expect(st.networks.map((n) => n.id)).toEqual(['home', 'mobile']);
  });

  it('moves an app to another network and notifies listeners', async () => {
    const s = createMockService({ autoTick: false });
    const listener = vi.fn();
    s.subscribe(listener);
    await s.setTarget('Discord.exe', 'home');
    expect(app(s, 'Discord.exe')?.target).toBe('home');
    expect(listener).toHaveBeenCalled();
  });

  it('returns a new state object after a change (for React)', async () => {
    const s = createMockService({ autoTick: false });
    const before = s.getState();
    await s.setEnabled(false);
    expect(s.getState()).not.toBe(before);
    expect(s.getState().enabled).toBe(false);
  });

  it('adds a running process and removes it from the process list', async () => {
    const s = createMockService({ autoTick: false });
    const [first] = await s.listProcesses();
    await s.addApp(first, 'mobile');
    expect(app(s, first.exe)?.target).toBe('mobile');
    expect((await s.listProcesses()).some((p) => p.exe === first.exe)).toBe(false);
  });

  it('removes an app', async () => {
    const s = createMockService({ autoTick: false });
    await s.removeApp('chrome.exe');
    expect(app(s, 'chrome.exe')).toBeUndefined();
  });

  it('counts mobile usage only from running mobile apps while enabled', () => {
    const s = createMockService({ autoTick: false, random: () => 0.5 });
    const start = s.getState().mobileUsage.todayBytes;
    s.tick();
    const afterOn = s.getState().mobileUsage.todayBytes;
    expect(afterOn).toBeGreaterThan(start);

    void s.setEnabled(false);
    s.tick();
    expect(s.getState().mobileUsage.todayBytes).toBe(afterOn);
  });

  it('keeps ping history bounded', () => {
    const s = createMockService({ autoTick: false });
    for (let i = 0; i < 200; i++) s.tick();
    for (const n of s.getState().networks) expect(n.pingHistory.length).toBeLessThanOrEqual(60);
  });
});
