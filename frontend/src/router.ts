import { useSyncExternalStore } from 'react'

// Tiny hash router: #/page?param=value
function parse() {
  const h = window.location.hash.replace(/^#\/?/, '')
  const [page, query] = h.split('?')
  return { page: page || 'dashboard', params: new URLSearchParams(query ?? '') }
}

let cache = { hash: '', value: parse() }

export function useRoute() {
  return useSyncExternalStore(
    (cb) => {
      window.addEventListener('hashchange', cb)
      return () => window.removeEventListener('hashchange', cb)
    },
    () => {
      if (cache.hash !== window.location.hash) cache = { hash: window.location.hash, value: parse() }
      return cache.value
    },
  )
}

export function navigate(page: string, params?: Record<string, string>) {
  const qs = params ? new URLSearchParams(params).toString() : ''
  window.location.hash = `#/${page}${qs ? '?' + qs : ''}`
}
