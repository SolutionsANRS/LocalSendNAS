// Minimal API client: JSON, CSRF header, typed errors, Server-Sent Events.

let csrf: string | null = sessionStorage.getItem('lsn_csrf')

export function setCsrf(token: string | null) {
  csrf = token
  if (token) sessionStorage.setItem('lsn_csrf', token)
  else sessionStorage.removeItem('lsn_csrf')
}

export class ApiError extends Error {
  status: number
  code: string
  constructor(status: number, code: string, message: string) {
    super(message)
    this.status = status
    this.code = code
  }
}

type Listener = () => void
const unauthorizedListeners = new Set<Listener>()
export function onUnauthorized(l: Listener) {
  unauthorizedListeners.add(l)
  return () => {
    unauthorizedListeners.delete(l)
  }
}

export async function api<T = any>(method: string, path: string, body?: unknown, opts: { raw?: boolean; signal?: AbortSignal } = {}): Promise<T> {
  const headers: Record<string, string> = {}
  if (method !== 'GET' && csrf) headers['X-CSRF-Token'] = csrf
  let payload: BodyInit | undefined
  if (body instanceof Blob || body instanceof ArrayBuffer) {
    payload = body as BodyInit
  } else if (body !== undefined) {
    headers['Content-Type'] = 'application/json'
    payload = JSON.stringify(body)
  }
  const res = await fetch('/api' + path, { method, headers, body: payload, credentials: 'same-origin', signal: opts.signal })
  if (!res.ok) {
    let code = 'error'
    let message = res.statusText
    try {
      const j = await res.json()
      code = j.error ?? code
      message = j.message ?? message
    } catch {
      /* not json */
    }
    if (res.status === 401 && !path.startsWith('/auth/')) unauthorizedListeners.forEach((l) => l())
    throw new ApiError(res.status, code, message)
  }
  if (opts.raw) return res as unknown as T
  if (res.status === 204) return undefined as T
  const ct = res.headers.get('content-type') ?? ''
  return (ct.includes('json') ? res.json() : res.text()) as Promise<T>
}

export const get = <T = any>(p: string, signal?: AbortSignal) => api<T>('GET', p, undefined, { signal })
export const post = <T = any>(p: string, b?: unknown) => api<T>('POST', p, b ?? {})
export const put = <T = any>(p: string, b?: unknown) => api<T>('PUT', p, b ?? {})
export const del = <T = any>(p: string) => api<T>('DELETE', p)

export const q = (params: Record<string, string | number | boolean | undefined | null>) => {
  const s = new URLSearchParams()
  for (const [k, v] of Object.entries(params)) if (v !== undefined && v !== null && v !== '') s.set(k, String(v))
  const str = s.toString()
  return str ? '?' + str : ''
}

/** Download a POST response (zip) as a file. */
export async function downloadPost(path: string, body: unknown, fallbackName: string) {
  const res = await api<Response>('POST', path, body, { raw: true })
  const blob = await res.blob()
  const cd = res.headers.get('content-disposition') ?? ''
  const m = /filename="([^"]+)"/.exec(cd)
  saveBlob(blob, m?.[1] ?? fallbackName)
}

export function saveBlob(blob: Blob, name: string) {
  const a = document.createElement('a')
  a.href = URL.createObjectURL(blob)
  a.download = name
  document.body.appendChild(a)
  a.click()
  setTimeout(() => {
    URL.revokeObjectURL(a.href)
    a.remove()
  }, 1000)
}

/** Upload a browser File with progress (XMLHttpRequest for upload events). */
export function uploadFile(dir: string, name: string, file: Blob, conflict: string, onProgress: (loaded: number) => void): Promise<void> {
  return new Promise((resolve, reject) => {
    const xhr = new XMLHttpRequest()
    xhr.open('PUT', '/api/fs/upload' + q({ dir, name, conflict }))
    if (csrf) xhr.setRequestHeader('X-CSRF-Token', csrf)
    xhr.upload.onprogress = (e) => onProgress(e.loaded)
    xhr.onload = () => {
      if (xhr.status >= 200 && xhr.status < 300) resolve()
      else {
        let msg = xhr.statusText
        try {
          msg = JSON.parse(xhr.responseText).message ?? msg
        } catch {
          /* ignore */
        }
        reject(new ApiError(xhr.status, 'upload', msg))
      }
    }
    xhr.onerror = () => reject(new ApiError(0, 'network', 'Network error'))
    xhr.send(file)
  })
}

// ---------------------------------------------------------------- events

type Handler = (data: any) => void
const handlers = new Map<string, Set<Handler>>()
let source: EventSource | null = null

export function connectEvents() {
  if (source) return
  source = new EventSource('/api/events')
  const kinds = ['transfer_pending', 'transfer_update', 'transfer_progress', 'job', 'update', 'update_progress', 'update_available', 'service']
  for (const k of kinds) {
    source.addEventListener(k, (e) => {
      let data: any = null
      try {
        data = JSON.parse((e as MessageEvent).data)
      } catch {
        return
      }
      handlers.get(k)?.forEach((h) => h(data))
      handlers.get('*')?.forEach((h) => h({ kind: k, data }))
    })
  }
  source.onerror = () => {
    // EventSource reconnects automatically.
  }
}

export function disconnectEvents() {
  source?.close()
  source = null
}

export function on(kind: string, h: Handler) {
  if (!handlers.has(kind)) handlers.set(kind, new Set())
  handlers.get(kind)!.add(h)
  return () => {
    handlers.get(kind)?.delete(h)
  }
}
