import { useEffect, useState } from 'react'
import { Download, ShieldAlert, ShieldCheck } from 'lucide-react'
import { get, on, post } from '../api'
import { t } from '../i18n'
import { bytes } from '../format'
import { toastError } from './ui'

type Pending = {
  id: string
  destination_alias: string
  sender_alias: string
  sender_verified: boolean
  sender_ip: string
  sender_model?: string
  file_count: number
  total_size: number
  files: { id: string; name: string; size: number }[]
  conflicts: string[]
  refused: { name: string; reason: string }[]
}

/** Global panel: transfers waiting for the administrator's decision. */
export function PendingTransfers() {
  const [list, setList] = useState<Pending[]>([])
  const [dup, setDup] = useState<Record<string, string>>({})

  useEffect(() => {
    const load = () =>
      get<{ pending: Pending[] }>('/transfers/live')
        .then((r) => setList(r.pending))
        .catch(() => {})
    load()
    const a = on('transfer_pending', (p: Pending) => {
      setList((l) => (l.some((x) => x.id === p.id) ? l : [...l, p]))
      if ('Notification' in window && Notification.permission === 'granted' && document.hidden) {
        new Notification('LocalSendNAS', { body: t('tr.incomingText', { sender: p.sender_alias, n: p.file_count, size: bytes(p.total_size), dest: p.destination_alias }) })
      }
    })
    const b = on('transfer_update', (u: { id: string }) => setList((l) => l.filter((x) => x.id !== u.id)))
    const iv = setInterval(load, 15000)
    return () => {
      a()
      b()
      clearInterval(iv)
    }
  }, [])

  const decide = async (p: Pending, accept: boolean) => {
    try {
      if (accept) await post(`/transfers/${p.id}/accept`, { duplicates: p.conflicts.length ? dup[p.id] ?? 'rename' : undefined })
      else await post(`/transfers/${p.id}/reject`)
    } catch (e) {
      toastError(e)
    }
    setList((l) => l.filter((x) => x.id !== p.id))
  }

  if (!list.length) return null
  return (
    <div className="pending-stack">
      {list.map((p) => (
        <div className="pending-card" key={p.id}>
          <div className="pending-title">
            <Download size={18} />
            <strong>{t('tr.incoming')}</strong>
          </div>
          <p>{t('tr.incomingText', { sender: p.sender_alias, n: p.file_count, size: bytes(p.total_size), dest: p.destination_alias })}</p>
          <p className="small-text muted">
            {p.sender_verified ? <ShieldCheck size={14} /> : <ShieldAlert size={14} />} {p.sender_verified ? t('tr.verified') : t('tr.unverified')} · {p.sender_model ?? ''} {p.sender_ip}
          </p>
          <ul className="pending-files">
            {p.files.slice(0, 5).map((f) => (
              <li key={f.id}>
                <span>{f.name}</span>
                <span className="muted">{bytes(f.size)}</span>
              </li>
            ))}
            {p.files.length > 5 && <li className="muted">+{p.file_count - 5}</li>}
          </ul>
          {p.refused.length > 0 && <p className="small-text muted">{t('tr.refused', { n: p.refused.length })}</p>}
          {p.conflicts.length > 0 && (
            <label className="field">
              <span>{t('tr.conflicts', { n: p.conflicts.length })}</span>
              <select value={dup[p.id] ?? 'rename'} onChange={(e) => setDup({ ...dup, [p.id]: e.target.value })}>
                <option value="rename">{t('tr.dupRename')}</option>
                <option value="skip_identical">{t('tr.dupSkip')}</option>
                <option value="overwrite">{t('tr.dupOverwrite')}</option>
              </select>
            </label>
          )}
          <div className="row-actions">
            <button className="danger" onClick={() => decide(p, false)}>
              {t('tr.reject')}
            </button>
            <button className="primary" onClick={() => decide(p, true)}>
              {t('tr.accept')}
            </button>
          </div>
        </div>
      ))}
    </div>
  )
}
