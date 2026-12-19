import { describe, expect, it } from 'vitest'
import { bytes, duration, pct, shortFp } from './format'
import { setLang } from './i18n'

describe('format', () => {
  it('formats sizes with French units by default', () => {
    setLang('fr')
    expect(bytes(0)).toBe('0 o')
    expect(bytes(512)).toBe('512 o')
    expect(bytes(1536)).toBe('1,5 Ko')
    expect(bytes(5 * 1024 ** 3)).toBe('5 Go')
    expect(bytes(null)).toBe('—')
  })

  it('formats sizes in English', () => {
    setLang('en')
    expect(bytes(1536)).toBe('1.5 KB')
    setLang('fr')
  })

  it('computes bounded percentages', () => {
    expect(pct(0, 0)).toBe(0)
    expect(pct(50, 200)).toBe(25)
    expect(pct(300, 200)).toBe(100)
  })

  it('formats durations', () => {
    expect(duration(59)).toBe('0 min')
    expect(duration(3 * 3600 + 120)).toBe('3 h 2 min')
    expect(duration(2 * 86400 + 3600)).toBe('2 j 1 h')
  })

  it('shortens fingerprints', () => {
    expect(shortFp('ABCDEF0123456789ABCDEF0123456789')).toBe('ABCDEF01…23456789')
    expect(shortFp('ABCD')).toBe('ABCD')
    expect(shortFp(undefined)).toBe('—')
  })
})
