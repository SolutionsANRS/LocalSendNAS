import { useEffect, useRef, useState, useSyncExternalStore } from 'react'
import { get, on } from './api'

// ------------------------------------------------------------ layout

/** Below this width the interface uses the tab bar and bottom sheets (phones, small tablets). */
const compactQuery = window.matchMedia('(max-width: 899px)')

export function useCompact() {
  return useSyncExternalStore(
    (cb) => {
      compactQuery.addEventListener('change', cb)
      return () => compactQuery.removeEventListener('change', cb)
    },
    () => compactQuery.matches,
  )
}

// ------------------------------------------------------------ overlays

// Sheets, menus and the photo viewer share one history entry, so that the
// phone's back gesture closes what is on top instead of leaving the page.
const stack: { current: () => void }[] = []
let timer: ReturnType<typeof setTimeout>

function reconcile() {
  document.documentElement.classList.toggle('locked', stack.length > 0)
  clearTimeout(timer)
  timer = setTimeout(() => {
    const marked = window.history.state?.lsnOverlay === true
    if (stack.length && !marked) window.history.pushState({ lsnOverlay: true }, '')
    else if (!stack.length && marked) window.history.back()
  }, 60)
}
const closeTop = () => stack[stack.length - 1]?.current()
window.addEventListener('popstate', () => {
  if (!stack.length) return
  closeTop()
  reconcile()
})
window.addEventListener('keydown', (e) => e.key === 'Escape' && closeTop())

/** Registers an open overlay: Escape and the back gesture close the topmost one. */
export function useOverlay(onClose: () => void) {
  const ref = useRef(onClose)
  ref.current = onClose
  useEffect(() => {
    stack.push(ref)
    reconcile()
    return () => {
      stack.splice(stack.indexOf(ref), 1)
      reconcile()
    }
  }, [])
}

// ------------------------------------------------------------ live transfers

export type Live = {
  id: string
  destination_alias: string
  sender_alias: string
  file_count: number
  total_size: number
  received_bytes: number
  speed: number
  files: { id: string; name: string; size: number; status: string; received: number }[]
}

export function useLive(onUpdate?: () => void) {
  const [live, setLive] = useState<{ active: Live[]; pending: any[] }>({ active: [], pending: [] })
  const cb = useRef(onUpdate)
  cb.current = onUpdate
  useEffect(() => {
    const load = () => get('/transfers/live').then(setLive).catch(() => {})
    load()
    const offs = [
      on('transfer_progress', (p: { id: string; received_bytes: number; speed: number }) =>
        setLive((l) => {
          if (!l.active.some((a) => a.id === p.id)) {
            load()
            return l
          }
          return { ...l, active: l.active.map((a) => (a.id === p.id ? { ...a, received_bytes: p.received_bytes, speed: p.speed } : a)) }
        }),
      ),
      on('transfer_update', () => {
        load()
        cb.current?.()
      }),
      on('transfer_pending', load),
    ]
    return () => offs.forEach((o) => o())
  }, [])
  return live
}
