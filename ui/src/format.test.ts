import { describe, expect, it } from 'vitest';
import { formatBytes, formatMs, formatRate } from './format';

describe('formatRate (bits per second, Turkish decimals)', () => {
  it.each([
    [0, '0 kb/s'],
    [800, '0,8 kb/s'],
    [12_500, '12,5 kb/s'],
    [1_240_000, '1,2 Mb/s'],
    [48_000_000, '48 Mb/s'],
  ])('%d -> %s', (bps, text) => expect(formatRate(bps, 'tr')).toBe(text));
});

describe('formatMs', () => {
  it.each([
    [2.24, '2,2 ms'],
    [14, '14 ms'],
    [null, '—'],
  ])('%s -> %s', (ms, text) => expect(formatMs(ms, 'tr')).toBe(text));
});

describe('formatBytes', () => {
  it.each([
    [512, '512 B'],
    [3_400, '3,4 KB'],
    [312_000_000, '312 MB'],
    [4_100_000_000, '4,1 GB'],
  ])('%d -> %s', (b, text) => expect(formatBytes(b, 'tr')).toBe(text));
});

it('uses English number formats', () => {
  expect(formatRate(1_240_000, 'en')).toBe('1.2 Mb/s');
  expect(formatMs(2.24, 'en')).toBe('2.2 ms');
  expect(formatBytes(4_100_000_000, 'en')).toBe('4.1 GB');
});
