import { readdirSync, readFileSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { allKeys, hasKey, setLang, t } from './i18n'

function sources(dir: string): string[] {
  return readdirSync(dir).flatMap((n) => {
    const p = join(dir, n)
    if (statSync(p).isDirectory()) return sources(p)
    return /\.tsx?$/.test(n) && !n.includes('.test.') ? [p] : []
  })
}

describe('i18n', () => {
  it('every entry has a French and an English text', () => {
    for (const [key, [fr, en]] of allKeys()) {
      expect(fr.trim(), key).not.toBe('')
      expect(en.trim(), key).not.toBe('')
    }
  })

  it('every literal key used in the interface exists', () => {
    const missing: string[] = []
    for (const file of sources(join(__dirname))) {
      const src = readFileSync(file, 'utf8')
      for (const m of src.matchAll(/\bt\('([a-zA-Z0-9_.]*[a-zA-Z0-9_])'(?!\s*\+)/g)) {
        if (!hasKey(m[1])) missing.push(`${m[1]} (${file})`)
      }
    }
    expect(missing).toEqual([])
  })

  it('placeholders are kept in both languages', () => {
    for (const [key, [fr, en]] of allKeys()) {
      const vars = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort()
      expect(vars(fr), key).toEqual(vars(en))
    }
  })

  it('switches language and substitutes variables', () => {
    setLang('en')
    expect(t('nav.dashboard')).toBe('Dashboard')
    setLang('fr')
    expect(t('nav.dashboard')).toBe('Tableau de bord')
    expect(t('unknown.key')).toBe('unknown.key')
  })
})
