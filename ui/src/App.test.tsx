import { act, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import App from './App';
import { createMockService } from './service/mock';

function setup() {
  const service = createMockService({ autoTick: false, random: () => 0.5 });
  act(() => service.tick());
  const user = userEvent.setup();
  render(<App service={service} />);
  return { service, user };
}

const tile = (name: string) => screen.getByRole('group', { name });

beforeEach(() => localStorage.setItem('netroute.lang', 'tr'));

describe('App', () => {
  it('switches to English from settings, remembers it and tells the tray', async () => {
    const service = createMockService({ autoTick: false });
    const setLanguage = vi.spyOn(service, 'setLanguage');
    const user = userEvent.setup();
    render(<App service={service} />);
    expect(setLanguage).toHaveBeenLastCalledWith('tr');
    await user.click(screen.getByRole('button', { name: /Ayarlar/ }));
    await user.click(screen.getByRole('button', { name: 'English' }));
    expect(screen.getByRole('dialog', { name: 'Settings' })).toBeInTheDocument();
    expect(screen.getByRole('region', { name: 'Home Internet' })).toHaveTextContent('Ethernet · backup Wi-Fi');
    expect(localStorage.getItem('netroute.lang')).toBe('en');
    expect(document.documentElement.lang).toBe('en');
    expect(setLanguage).toHaveBeenLastCalledWith('en');
  });

  it('shows both networks with their ping', () => {
    setup();
    const home = screen.getByRole('region', { name: 'Ev İnterneti' });
    const mobile = screen.getByRole('region', { name: 'Mobil Veri' });
    expect(within(home).getByText(/^\d+$/)).toBeInTheDocument();
    expect(within(mobile).getByText(/bugün/i)).toBeInTheDocument();
  });

  it('moves an app to mobile with one click', async () => {
    const { service, user } = setup();
    await user.click(within(tile('VALORANT')).getByRole('button', { name: 'Mobil' }));
    expect(service.getState().apps.find((a) => a.name === 'VALORANT')?.target).toBe('mobile');
    expect(within(tile('VALORANT')).getByRole('button', { name: 'Mobil' })).toHaveAttribute('aria-pressed', 'true');
    expect(await screen.findByRole('status')).toHaveTextContent(/VALORANT.*mobil/i);
  });

  it('filters to apps on mobile', async () => {
    const { user } = setup();
    await user.click(screen.getByRole('button', { name: /Mobilde/ }));
    expect(tile('Discord')).toBeInTheDocument();
    expect(screen.queryByRole('group', { name: 'Google Chrome' })).not.toBeInTheDocument();
  });

  it('turns routing off and says everything uses home internet', async () => {
    const { service, user } = setup();
    await user.click(screen.getByRole('button', { name: /Yönlendirme/ }));
    expect(service.getState().enabled).toBe(false);
    expect(screen.getByText(/her şey ev internetinden/i)).toBeInTheDocument();
  });

  it('adds a running program from the picker', async () => {
    const { user } = setup();
    await user.click(screen.getByRole('button', { name: /Uygulama ekle/ }));
    const dialog = await screen.findByRole('dialog');
    await user.type(within(dialog).getByRole('searchbox'), 'spot');
    const row = within(dialog).getByRole('listitem');
    expect(row).toHaveTextContent('Spotify');
    await user.click(within(row).getByRole('button', { name: 'Mobil' }));
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(within(tile('Spotify')).getByRole('button', { name: 'Mobil' })).toHaveAttribute('aria-pressed', 'true');
  });

  it('offers to start routing when the engine is not running', async () => {
    const service = createMockService({ autoTick: false, mode: 'stopped' });
    const user = userEvent.setup();
    render(<App service={service} />);
    expect(screen.getByText(/yönlendirme çalışmıyor/i)).toBeInTheDocument();
    await user.click(screen.getAllByRole('button', { name: /Başlat/ })[0]);
    expect(service.getState().mode).toBe('host');
    expect(screen.getByRole('button', { name: /Yönlendirme açık/ })).toBeInTheDocument();
  });

  it('turns on start with Windows from settings', async () => {
    const { service, user } = setup();
    await user.click(screen.getByRole('button', { name: /Ayarlar/ }));
    const dialog = await screen.findByRole('dialog');
    const toggle = within(dialog).getByRole('switch', { name: /Windows açılışında başlat/ });
    expect(toggle).toHaveAttribute('aria-checked', 'false');
    await user.click(toggle);
    expect(service.getState().autostart).toBe(true);
    expect(within(dialog).getByRole('switch', { name: /Windows açılışında başlat/ })).toHaveAttribute('aria-checked', 'true');
    expect(within(dialog).getByText(/Windows hizmeti olarak çalışıyor/)).toBeInTheDocument();
  });

  it('stops routing from settings', async () => {
    const { service, user } = setup();
    await user.click(screen.getByRole('button', { name: /Ayarlar/ }));
    await user.click(within(await screen.findByRole('dialog')).getByRole('button', { name: /Durdur/ }));
    expect(service.getState().mode).toBe('stopped');
  });

  it('removes an app from the list', async () => {
    const { user } = setup();
    await user.click(within(tile('Google Chrome')).getByRole('button', { name: /Kaldır/ }));
    expect(screen.queryByRole('group', { name: 'Google Chrome' })).not.toBeInTheDocument();
  });
});
