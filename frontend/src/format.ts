import { lang } from './i18n'

export function bytes(n: number | null | undefined, digits = 1): string {
  if (n === null || n === undefined || isNaN(n)) return '—'
  const u = lang() === 'fr' ? ['o', 'Ko', 'Mo', 'Go', 'To', 'Po'] : ['B', 'KB', 'MB', 'GB', 'TB', 'PB']
  let i = 0
  let v = n
  while (v >= 1024 && i < u.length - 1) {
    v /= 1024
    i++
  }
  return `${v.toLocaleString(locale(), { maximumFractionDigits: i === 0 ? 0 : digits })} ${u[i]}`
}

export const speed = (n: number) => `${bytes(n)}/s`

export function locale() {
  return lang() === 'fr' ? 'fr-FR' : 'en-GB'
}

export function date(s: string | null | undefined, withTime = true): string {
  if (!s) return '—'
  const d = new Date(s)
  if (isNaN(d.getTime())) return s
  return d.toLocaleString(locale(), withTime ? { dateStyle: 'short', timeStyle: 'short' } : { dateStyle: 'medium' })
}

export function relative(s: string | null | undefined): string {
  if (!s) return '—'
  const d = new Date(s).getTime()
  const diff = (Date.now() - d) / 1000
  const rtf = new Intl.RelativeTimeFormat(locale(), { numeric: 'auto' })
  if (Math.abs(diff) < 60) return rtf.format(-Math.round(diff), 'second')
  if (Math.abs(diff) < 3600) return rtf.format(-Math.round(diff / 60), 'minute')
  if (Math.abs(diff) < 86400) return rtf.format(-Math.round(diff / 3600), 'hour')
  if (Math.abs(diff) < 86400 * 30) return rtf.format(-Math.round(diff / 86400), 'day')
  return date(s, false)
}

export function duration(secs: number): string {
  const d = Math.floor(secs / 86400)
  const h = Math.floor((secs % 86400) / 3600)
  const m = Math.floor((secs % 3600) / 60)
  if (d > 0) return `${d} j ${h} h`
  if (h > 0) return `${h} h ${m} min`
  return `${m} min`
}

export function pct(done: number, total: number) {
  if (!total) return 0
  return Math.min(100, Math.round((done / total) * 100))
}

export function shortFp(fp: string | null | undefined) {
  if (!fp) return '—'
  return fp.length > 16 ? `${fp.slice(0, 8)}…${fp.slice(-8)}` : fp
}
