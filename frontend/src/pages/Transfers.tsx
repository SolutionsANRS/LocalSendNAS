import { Fragment, useEffect, useState } from 'react'
import { ArrowLeftRight, ChevronDown, ChevronRight, Search, StopCircle, Trash2 } from 'lucide-react'
import { del, get, on, post, q } from '../api'
import { t } from '../i18n'
import { bytes, date, pct, relative, speed } from '../format'
import { Badge, Card, confirmDialog, Empty, ErrorBox, Loading, Progress, statusKind, toastError, useData } from '../components/ui'

type Live = {
  id: string
  destination_alias: string
  sender_alias: string
  sender_ip: string
  sender_model?: string
  file_count: number
  total_size: number
  received_bytes: number
  speed: number
  created_at: string
  files: { id: string; name: string; size: number; status: string; received: number }[]
}
type Row = {
  id: string
  destination_alias: string
  sender_alias: string
  sender_ip: string
  sender_model?: string
  status: string
  file_count: number
  total_size: number
  received_bytes: number
  created_at: string
  finished_at?: string
  error?: string
  file_names: string[]
}

export default function Transfers() {
  const [live, setLive] = useState<{ active: Live[]; pending: any[] }>({ active: [], pending: [] })
  const [status, setStatus] = useState('')
  const [dest, setDest] = useState('')
  const [search, setSearch] = useState('')
  const [appliedSearch, setAppliedSearch] = useState('')
  const [offset, setOffset] = useState(0)
  const path = '/transfers' + q({ status, destination: dest, q: appliedSearch, offset, limit: 50 })
  const { data, error, reload } = useData<{ items: Row[]; total: number }>(path, [path])
  const { data: dests } = useData<{ id: string; alias: string }[]>('/destinations')
  const [open, setOpen] = useState<string | null>(null)
  const [details, setDetails] = useState<Record<string, any[]>>({})

  useEffect(() => {
    const loadLive = () => get('/transfers/live').then(setLive).catch(() => {})
    loadLive()
    const offs = [
      on('transfer_progress', (p: { id: string; received_bytes: number; speed: number }) =>
        setLive((l) => ({ ...l, active: l.active.map((a) => (a.id === p.id ? { ...a, received_bytes: p.received_bytes, speed: p.speed } : a)) })),
      ),
      on('transfer_update', () => {
        loadLive()
        reload()
      }),
      on('transfer_pending', loadLive),
    ]
    return () => offs.forEach((o) => o())
  }, [reload])

  const toggle = async (id: string) => {
    if (open === id) return setOpen(null)
    setOpen(id)
    if (!details[id]) {
      try {
        const r = await get<{ files: any[] }>(`/transfers/${id}`)
        setDetails((d) => ({ ...d, [id]: r.files }))
      } catch (e) {
        toastError(e)
      }
    }
  }

  const clear = async () => {
    if (!(await confirmDialog(t('tr.clear'), t('tr.clearConfirm'), { danger: true }))) return
    try {
      await del('/transfers')
      reload()
    } catch (e) {
      toastError(e)
    }
  }

  return (
    <div className="stack">
      <Card title={`${t('tr.active')} (${live.active.length})`}>
        {live.active.length === 0 ? (
          <p className="muted">{t('tr.none')}</p>
        ) : (
          live.active.map((a) => (
            <div key={a.id} className="live-transfer">
              <div className="live-head">
                <strong>{a.sender_alias}</strong>
                <span className="muted">→ {a.destination_alias}</span>
                <span className="spacer" />
                <span>
                  {bytes(a.received_bytes)} / {bytes(a.total_size)} · {speed(a.speed)}
                </span>
                <button className="small danger-ghost" onClick={() => post(`/transfers/${a.id}/cancel`).catch(toastError)}>
                  <StopCircle size={14} /> {t('tr.cancel')}
                </button>
              </div>
              <Progress value={pct(a.received_bytes, a.total_size)} />
              <div className="muted small-text">
                {a.files.filter((f) => f.status === 'done' || f.status === 'skipped').length}/{a.file_count} — {a.files.find((f) => f.status === 'receiving')?.name ?? ''}
              </div>
            </div>
          ))
        )}
      </Card>

      {live.pending.length > 0 && (
        <Card title={`${t('tr.waiting')} (${live.pending.length})`}>
          {live.pending.map((p) => (
            <div key={p.id} className="live-transfer">
              <div className="live-head">
                <strong>{p.sender_alias}</strong>
                <span className="muted">→ {p.destination_alias}</span>
                <span className="spacer" />
                <span>
                  {p.file_count} · {bytes(p.total_size)}
                </span>
                <button className="small danger-ghost" onClick={() => post(`/transfers/${p.id}/reject`).catch(toastError)}>
                  {t('tr.reject')}
                </button>
                <button className="small primary" onClick={() => post(`/transfers/${p.id}/accept`, {}).catch(toastError)}>
                  {t('tr.accept')}
                </button>
              </div>
            </div>
          ))}
        </Card>
      )}

      <Card
        title={t('tr.history')}
        actions={
          <button className="small danger-ghost" onClick={clear}>
            <Trash2 size={14} /> {t('tr.clear')}
          </button>
        }
      >
        <div className="filters">
          <select value={status} onChange={(e) => { setStatus(e.target.value); setOffset(0) }}>
            <option value="">{t('c.all')}</option>
            <option value="receiving">{t('tr.status.receiving')}</option>
            <option value="pending">{t('tr.status.pending')}</option>
            <option value="finished">{t('tr.filter.finished')}</option>
            <option value="cancelled">{t('tr.status.cancelled')}</option>
            <option value="failed">{t('tr.status.failed')}</option>
            <option value="rejected">{t('tr.status.rejected')}</option>
          </select>
          <select value={dest} onChange={(e) => { setDest(e.target.value); setOffset(0) }}>
            <option value="">{t('dash.allDest')}</option>
            {dests?.map((d) => (
              <option key={d.id} value={d.id}>
                {d.alias}
              </option>
            ))}
          </select>
          <div className="search-box">
            <Search size={16} />
            <input value={search} placeholder={t('c.search')} onChange={(e) => setSearch(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && (setAppliedSearch(search), setOffset(0))} />
          </div>
        </div>
        {error && <ErrorBox error={error} onRetry={reload} />}
        {!data && !error && <Loading />}
        {data && data.items.length === 0 && <Empty icon={<ArrowLeftRight size={36} />}>{t('tr.none')}</Empty>}
        {data && data.items.length > 0 && (
          <div className="table-wrap">
            <table className="table">
              <thead>
                <tr>
                  <th />
                  <th>{t('c.date')}</th>
                  <th>{t('tr.sender')}</th>
                  <th>{t('tr.destination')}</th>
                  <th className="hide-sm">{t('tr.files')}</th>
                  <th className="num">{t('c.size')}</th>
                  <th>{t('c.status')}</th>
                </tr>
              </thead>
              <tbody>
                {data.items.map((r) => (
                  <Fragment key={r.id}>
                    <tr className="clickable" onClick={() => toggle(r.id)}>
                      <td>{open === r.id ? <ChevronDown size={14} /> : <ChevronRight size={14} />}</td>
                      <td title={date(r.created_at)}>{relative(r.created_at)}</td>
                      <td>
                        {r.sender_alias}
                        <div className="muted small-text">{r.sender_model} {r.sender_ip}</div>
                      </td>
                      <td>{r.destination_alias}</td>
                      <td className="hide-sm">
                        <span className="ellipsis">{r.file_names.join(', ')}</span>
                        {r.file_count > r.file_names.length && <span className="muted"> +{r.file_count - r.file_names.length}</span>}
                      </td>
                      <td className="num">{bytes(r.total_size)}</td>
                      <td>
                        <Badge kind={statusKind(r.status)}>{t('tr.status.' + r.status)}</Badge>
                      </td>
                    </tr>
                    {open === r.id && (
                      <tr className="detail-row">
                        <td colSpan={7}>
                          <div className="detail">
                            <div className="kv-grid">
                              <span>{t('c.date')}</span>
                              <span>{date(r.created_at)} → {date(r.finished_at)}</span>
                              <span>{t('tr.progress')}</span>
                              <span>{bytes(r.received_bytes)} / {bytes(r.total_size)}</span>
                              {r.error && (
                                <>
                                  <span>{t('c.error')}</span>
                                  <span className="err-text">{r.error}</span>
                                </>
                              )}
                            </div>
                            {!details[r.id] ? (
                              <Loading />
                            ) : (
                              <ul className="file-list">
                                {details[r.id].map((f) => (
                                  <li key={f.id}>
                                    <span className="ellipsis">{f.final_path ?? f.name}</span>
                                    <span className="muted">{bytes(f.size)}</span>
                                    <Badge kind={f.status === 'done' ? 'ok' : f.status === 'failed' ? 'err' : 'neutral'}>{f.status}</Badge>
                                    {f.error && <span className="err-text small-text">{f.error}</span>}
                                  </li>
                                ))}
                              </ul>
                            )}
                          </div>
                        </td>
                      </tr>
                    )}
                  </Fragment>
                ))}
              </tbody>
            </table>
          </div>
        )}
        {data && data.total > 50 && (
          <div className="pager">
            <button disabled={offset === 0} onClick={() => setOffset(Math.max(0, offset - 50))}>
              {t('c.previous')}
            </button>
            <span className="muted">
              {offset + 1}–{Math.min(offset + 50, data.total)} / {data.total}
            </span>
            <button disabled={offset + 50 >= data.total} onClick={() => setOffset(offset + 50)}>
              {t('c.next')}
            </button>
          </div>
        )}
      </Card>
    </div>
  )
}
