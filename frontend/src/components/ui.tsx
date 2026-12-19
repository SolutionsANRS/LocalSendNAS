import { ReactNode, useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react'
import { createPortal } from 'react-dom'
import { CheckCircle2, ChevronRight, Folder, HardDrive, Info, Loader2, X, XCircle } from 'lucide-react'
import { get, q } from '../api'
import { useCompact, useOverlay } from '../hooks'
import { t } from '../i18n'

// ------------------------------------------------------------ data hook

export function useData<T>(path: string | null, deps: unknown[] = []) {
  const [data, setData] = useState<T | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [loading, setLoading] = useState(true)
  const reload = useCallback(async () => {
    if (!path) return
    setLoading(true)
    try {
      setData(await get<T>(path))
      setError(null)
    } catch (e: any) {
      setError(e.message)
    } finally {
      setLoading(false)
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [path, ...deps])
  useEffect(() => {
    reload()
  }, [reload])
  return { data, setData, error, loading, reload }
}

// ------------------------------------------------------------ toasts

type Toast = { id: number; kind: 'ok' | 'err' | 'info'; text: string }
let toasts: Toast[] = []
const toastSubs = new Set<() => void>()
let nextId = 1
export function toast(text: string, kind: Toast['kind'] = 'ok') {
  const id = nextId++
  toasts = [...toasts, { id, kind, text }]
  toastSubs.forEach((s) => s())
  setTimeout(() => {
    toasts = toasts.filter((x) => x.id !== id)
    toastSubs.forEach((s) => s())
  }, kind === 'err' ? 7000 : 3500)
}
export const toastError = (e: any) => toast(e?.message ?? String(e), 'err')

export function Toasts() {
  const list = useSyncExternalStore(
    (cb) => {
      toastSubs.add(cb)
      return () => toastSubs.delete(cb)
    },
    () => toasts,
  )
  return (
    <div className="toasts" role="status" aria-live="polite">
      {list.map((x) => (
        <div key={x.id} className={`toast toast-${x.kind}`}>
          {x.kind === 'ok' ? <CheckCircle2 size={18} /> : x.kind === 'err' ? <XCircle size={18} /> : <Info size={18} />}
          <span>{x.text}</span>
        </div>
      ))}
    </div>
  )
}

// ------------------------------------------------------------ modal

/** Dialog: a sheet rising from the bottom on phones, a centred window on wide screens. */
export function Modal({ title, onClose, children, footer, wide, alert }: { title: ReactNode; onClose: () => void; children: ReactNode; footer?: ReactNode; wide?: boolean; alert?: boolean }) {
  const ref = useRef<HTMLDivElement>(null)
  useOverlay(onClose)
  useEffect(() => {
    if (!ref.current?.contains(document.activeElement)) ref.current?.focus()
  }, [])
  // Dragging the header down closes the sheet.
  const drag = useRef<number | null>(null)
  const move = (y: number) => {
    if (drag.current !== null && ref.current) ref.current.style.transform = `translateY(${Math.max(0, y - drag.current)}px)`
  }
  const drop = (y: number) => {
    if (drag.current === null || !ref.current) return
    ref.current.style.transform = ''
    if (y - drag.current > 90) onClose()
    drag.current = null
  }
  return createPortal(
    <div className={`modal-backdrop ${alert ? 'is-alert' : ''}`} onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className={`modal ${wide ? 'modal-wide' : ''}`} role={alert ? 'alertdialog' : 'dialog'} aria-modal="true" aria-label={typeof title === 'string' ? title : undefined} tabIndex={-1} ref={ref}>
        <div className="modal-head" onTouchStart={(e) => !alert && (drag.current = e.touches[0].clientY)} onTouchMove={(e) => move(e.touches[0].clientY)} onTouchEnd={(e) => drop(e.changedTouches[0].clientY)}>
          <h2>{title}</h2>
          {!alert && (
            <button className="icon-btn close" onClick={onClose} aria-label={t('c.close')}>
              <X size={20} />
            </button>
          )}
        </div>
        <div className="modal-body">{children}</div>
        {footer && <div className="modal-foot">{footer}</div>}
      </div>
    </div>,
    document.body,
  )
}

// ------------------------------------------------------------ action menu

export type Action = { icon: ReactNode; label: string; run: () => void; danger?: boolean; accent?: boolean } | null

/** List of actions: a sheet on phones, a pop-up menu at the pointer on wide screens. */
export function ActionMenu({ at, title, actions, onClose }: { at: { x: number; y: number }; title?: string; actions: (Action | false | undefined)[]; onClose: () => void }) {
  const compact = useCompact()
  const ref = useRef<HTMLDivElement>(null)
  useOverlay(onClose)
  useEffect(() => {
    ref.current?.querySelector('button')?.focus({ preventScroll: true })
  }, [])
  const list = actions.filter((a) => a !== false && a !== undefined) as Action[]
  const height = list.length * 38 + 16
  const style = compact ? undefined : { left: Math.max(8, Math.min(at.x, window.innerWidth - 300)), top: Math.max(8, Math.min(at.y, window.innerHeight - height)) }
  return createPortal(
    <div className={`menu-backdrop ${compact ? 'sheet' : ''}`} onClick={(e) => e.target === e.currentTarget && onClose()} onContextMenu={(e) => { e.preventDefault(); onClose() }}>
      <div className="menu" role="menu" style={style} ref={ref}>
        {compact && title && <div className="menu-title">{title}</div>}
        {list.map((a, i) =>
          a === null ? (
            <hr key={i} />
          ) : (
            <button key={i} role="menuitem" className={a.danger ? 'is-danger' : a.accent ? 'is-accent' : ''} onClick={() => { onClose(); a.run() }}>
              {a.icon}
              <span>{a.label}</span>
            </button>
          ),
        )}
        {compact && (
          <button className="menu-cancel" onClick={onClose}>
            {t('c.cancel')}
          </button>
        )}
      </div>
    </div>,
    document.body,
  )
}

/** Puts a page's own buttons in the top bar. */
export function PageActions({ children }: { children: ReactNode }) {
  const [host, setHost] = useState<HTMLElement | null>(null)
  useEffect(() => setHost(document.getElementById('page-actions')), [])
  return host && createPortal(children, host)
}

/** One line of a grouped list. */
export function Row({ icon, title, sub, value, onClick, href, tone, chevron }: { icon?: ReactNode; title: ReactNode; sub?: ReactNode; value?: ReactNode; onClick?: () => void; href?: string; tone?: string; chevron?: boolean }) {
  const body = (
    <>
      {icon && <span className={`row-icon ${tone ?? ''}`}>{icon}</span>}
      <span className="row-text">
        <span className="row-title">{title}</span>
        {sub && <span className="row-sub">{sub}</span>}
      </span>
      {value !== undefined && <span className="row-value">{value}</span>}
      {(href || chevron) && <ChevronRight size={18} className="row-chevron" aria-hidden="true" />}
    </>
  )
  if (href) return <a className="row" href={href}>{body}</a>
  if (onClick) return <button className="row" onClick={onClick}>{body}</button>
  return <div className="row">{body}</div>
}

// ------------------------------------------------------------ confirm

type ConfirmReq = { title: string; text: ReactNode; danger?: boolean; ok?: string; resolve: (v: boolean) => void }
let confirmReq: ConfirmReq | null = null
const confirmSubs = new Set<() => void>()
export function confirmDialog(title: string, text: ReactNode, opts: { danger?: boolean; ok?: string } = {}): Promise<boolean> {
  return new Promise((resolve) => {
    confirmReq = { title, text, resolve, ...opts }
    confirmSubs.forEach((s) => s())
  })
}
export function ConfirmHost() {
  const req = useSyncExternalStore(
    (cb) => {
      confirmSubs.add(cb)
      return () => confirmSubs.delete(cb)
    },
    () => confirmReq,
  )
  if (!req) return null
  const done = (v: boolean) => {
    req.resolve(v)
    confirmReq = null
    confirmSubs.forEach((s) => s())
  }
  return (
    <Modal
      alert
      title={req.title}
      onClose={() => done(false)}
      footer={
        <>
          <button onClick={() => done(false)}>{t('c.cancel')}</button>
          <button className={req.danger ? 'danger' : 'primary'} onClick={() => done(true)}>
            {req.ok ?? t('c.confirm')}
          </button>
        </>
      }
    >
      {req.text}
    </Modal>
  )
}

// ------------------------------------------------------------ prompt

export function PromptModal({ title, label, initial, onSubmit, onClose }: { title: string; label: string; initial?: string; onSubmit: (v: string) => Promise<void> | void; onClose: () => void }) {
  const [v, setV] = useState(initial ?? '')
  const [busy, setBusy] = useState(false)
  const submit = async () => {
    if (!v.trim()) return
    setBusy(true)
    try {
      await onSubmit(v.trim())
      onClose()
    } catch (e) {
      toastError(e)
    } finally {
      setBusy(false)
    }
  }
  return (
    <Modal
      title={title}
      onClose={onClose}
      footer={
        <>
          <button onClick={onClose}>{t('c.cancel')}</button>
          <button className="primary" disabled={busy || !v.trim()} onClick={submit}>
            {t('c.confirm')}
          </button>
        </>
      }
    >
      <label className="field">
        <span>{label}</span>
        <input value={v} onChange={(e) => setV(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && submit()} autoFocus />
      </label>
    </Modal>
  )
}

// ------------------------------------------------------------ small pieces

export const Spinner = ({ size = 18 }: { size?: number }) => <Loader2 className="spin" size={size} />

export function Loading() {
  return (
    <div className="loading">
      <Spinner /> {t('c.loading')}
    </div>
  )
}

export function ErrorBox({ error, onRetry }: { error: string; onRetry?: () => void }) {
  return (
    <div className="alert alert-err">
      <XCircle size={18} />
      <span>{error}</span>
      {onRetry && (
        <button onClick={onRetry}>
          {t('c.refresh')}
        </button>
      )}
    </div>
  )
}

export function Progress({ value, label }: { value: number; label?: string }) {
  return (
    <div className="progress" role="progressbar" aria-valuenow={value} aria-valuemin={0} aria-valuemax={100} aria-label={label}>
      <div className="progress-bar" style={{ width: `${Math.max(0, Math.min(100, value))}%` }} />
    </div>
  )
}

export function Badge({ kind = 'neutral', children }: { kind?: 'ok' | 'warn' | 'err' | 'neutral' | 'info'; children: ReactNode }) {
  return <span className={`badge badge-${kind}`}>{children}</span>
}

export function statusKind(s: string): 'ok' | 'warn' | 'err' | 'neutral' | 'info' {
  switch (s) {
    case 'completed':
      return 'ok'
    case 'receiving':
      return 'info'
    case 'pending':
    case 'partial':
      return 'warn'
    case 'failed':
    case 'rejected':
      return 'err'
    default:
      return 'neutral'
  }
}

export function Empty({ icon, children }: { icon?: ReactNode; children: ReactNode }) {
  return (
    <div className="empty">
      {icon}
      <p>{children}</p>
    </div>
  )
}

export function Switch({ checked, onChange, label, disabled }: { checked: boolean; onChange: (v: boolean) => void; label?: ReactNode; disabled?: boolean }) {
  return (
    <label className={`switch ${disabled ? 'disabled' : ''}`}>
      <input type="checkbox" checked={checked} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
      <span className="switch-track" aria-hidden="true">
        <span className="switch-thumb" />
      </span>
      {label && <span>{label}</span>}
    </label>
  )
}

export function CopyText({ text, label }: { text: string; label?: string }) {
  const [ok, setOk] = useState(false)
  return (
    <button
      onClick={async () => {
        try {
          await navigator.clipboard.writeText(text)
          setOk(true)
          setTimeout(() => setOk(false), 1500)
        } catch {
          // The clipboard API needs HTTPS: fall back to a temporary field.
          const a = document.createElement('textarea')
          a.value = text
          ;(document.querySelector('.modal-body') ?? document.body).appendChild(a)
          a.select()
          setOk(document.execCommand('copy'))
          a.remove()
          setTimeout(() => setOk(false), 1500)
        }
      }}
    >
      {ok ? t('c.copied') : label ?? t('c.copy')}
    </button>
  )
}

// ------------------------------------------------------------ folder picker

type Entry = { name: string; path: string; is_dir: boolean }

export function FolderPicker({ value, onChange }: { value: string; onChange: (p: string) => void }) {
  const [roots, setRoots] = useState<{ path: string; name: string }[]>([])
  const [dir, setDirOnly] = useState<string | null>(null)
  const setDir = (p: string | null) => {
    setDirOnly(p)
    if (p) onChange(p)
  }
  const [items, setItems] = useState<Entry[]>([])
  const [err, setErr] = useState<string | null>(null)
  useEffect(() => {
    get<{ path: string; name: string }[]>('/fs/roots').then(setRoots).catch((e) => setErr(e.message))
  }, [])
  useEffect(() => {
    if (!dir) return
    get<{ items: Entry[] }>('/fs/list' + q({ path: dir, kind: 'folder_only', limit: 1000 }))
      .then((r) => {
        setItems(r.items.filter((i) => i.is_dir))
        setErr(null)
      })
      .catch((e) => setErr(e.message))
  }, [dir])
  const crumbs = () => {
    if (!dir) return []
    const root = roots.find((r) => dir === r.path || dir.startsWith(r.path + '/') || dir.startsWith(r.path + '\\'))
    if (!root) return [{ name: dir, path: dir }]
    const rest = dir.slice(root.path.length).split(/[\\/]/).filter(Boolean)
    const out = [{ name: root.name, path: root.path }]
    let acc = root.path
    for (const r of rest) {
      acc = acc + (acc.includes('\\') && !acc.includes('/') ? '\\' : '/') + r
      out.push({ name: r, path: acc })
    }
    return out
  }
  return (
    <div className="picker">
      <div className="picker-value">
        <Folder size={16} />
        <input value={value} onChange={(e) => onChange(e.target.value)} placeholder="/volume1/LocalSend" spellCheck={false} />
      </div>
      <div className="picker-browser">
        <div className="crumbs">
          <button className="link" onClick={() => setDir(null)}>
            {t('ex.roots')}
          </button>
          {crumbs().map((c) => (
            <span key={c.path}>
              <ChevronRight size={14} />
              <button className="link" onClick={() => setDir(c.path)}>
                {c.name}
              </button>
            </span>
          ))}
        </div>
        {err && <div className="muted small-text">{err}</div>}
        <ul className="picker-list">
          {!dir &&
            roots.map((r) => (
              <li key={r.path}>
                <button onClick={() => setDir(r.path)}>
                  <HardDrive size={18} /> <span className="ellipsis">{r.name}</span> <ChevronRight size={16} className="row-chevron" />
                </button>
              </li>
            ))}
          {dir &&
            items.map((i) => (
              <li key={i.path}>
                <button onClick={() => setDir(i.path)}>
                  <Folder size={18} className="ic-folder" /> <span className="ellipsis">{i.name}</span> <ChevronRight size={16} className="row-chevron" />
                </button>
              </li>
            ))}
          {dir && items.length === 0 && <li className="muted small-text">{t('ex.empty')}</li>}
        </ul>
      </div>
    </div>
  )
}
