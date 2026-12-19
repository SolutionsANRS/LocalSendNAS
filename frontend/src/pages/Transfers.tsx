import { useEffect, useState } from 'react'
import { ArrowLeftRight, MoreHorizontal, Search, Trash2 } from 'lucide-react'
import { del, get, post, q } from '../api'
import { files, t } from '../i18n'
import { bytes, date, pct, speed } from '../format'
import { useLive } from '../hooks'
import { useRoute } from '../router'
import { ActionMenu, Badge, confirmDialog, Empty, ErrorBox, Loading, PageActions, Progress, Row, toastError, useData } from '../components/ui'
import { TransferRow } from '../components/TransferRow'

type Item = {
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
  const route = useRoute()
  const [status, setStatus] = useState('')
  const [dest, setDest] = useState('')
  const [search, setSearch] = useState('')
  const [appliedSearch, setAppliedSearch] = useState('')
  const [offset, setOffset] = useState(0)
  const path = '/transfers' + q({ status, destination: dest, q: appliedSearch, offset, limit: 50 })
  const { data, error, reload } = useData<{ items: Item[]; total: number }>(path, [path])
  const { data: dests } = useData<{ id: string; alias: string }[]>('/destinations')
  const [open, setOpen] = useState<string | null>(null)
  const [details, setDetails] = useState<Record<string, any[]>>({})
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null)
  const live = useLive(reload)

  // Search while typing.
  useEffect(() => {
    const id = setTimeout(() => {
      setAppliedSearch(search.trim())
      setOffset(0)
    }, 350)
    return () => clearTimeout(id)
  }, [search])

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

  const asked = route.params.get('open')
  useEffect(() => {
    if (asked) toggle(asked)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [asked])

  return (
    <div className="stack">
      <PageActions>
        <button onClick={(e) => setMenu({ x: e.clientX - 240, y: e.clientY + 16 })} aria-label={t('c.actions')}>
          <MoreHorizontal size={22} />
        </button>
      </PageActions>
      {menu && <ActionMenu at={menu} onClose={() => setMenu(null)} actions={[{ icon: <Trash2 />, label: t('tr.clear'), danger: true, run: clear }]} />}

      {live.active.length > 0 && (
        <section className="group">
          <div className="group-head">
            <h3>{t('tr.active')}</h3>
          </div>
          <div className="list">
            {live.active.map((a) => (
              <div key={a.id} className="live">
                <div className="live-head">
                  <div className="row-text">
                    <strong>{a.sender_alias}</strong>
                    <span className="row-sub">{a.destination_alias}</span>
                  </div>
                  <button className="plain is-danger" onClick={() => post(`/transfers/${a.id}/cancel`).catch(toastError)}>
                    {t('tr.cancel')}
                  </button>
                </div>
                <Progress value={pct(a.received_bytes, a.total_size)} label={t('tr.progress')} />
                <div className="kv muted small-text">
                  <span className="ellipsis">
                    {a.files.filter((f) => f.status === 'done' || f.status === 'skipped').length}/{a.file_count} {a.files.find((f) => f.status === 'receiving')?.name ?? ''}
                  </span>
                  <span>
                    {pct(a.received_bytes, a.total_size)} % · {speed(a.speed)}
                  </span>
                </div>
              </div>
            ))}
          </div>
        </section>
      )}

      {live.pending.length > 0 && (
        <section className="group">
          <div className="group-head">
            <h3>{t('tr.waiting')}</h3>
          </div>
          <div className="list">
            {live.pending.map((p) => (
              <Row key={p.id} title={p.sender_alias} sub={`${files(p.file_count)} · ${bytes(p.total_size)} → ${p.destination_alias}`} />
            ))}
          </div>
        </section>
      )}

      <section className="group">
        {(live.active.length > 0 || live.pending.length > 0) && (
          <div className="group-head">
            <h3>{t('tr.history')}</h3>
          </div>
        )}
        <div className="filters">
          <label className="search-box">
            <Search size={18} />
            <input type="search" value={search} placeholder={t('c.search')} aria-label={t('c.search')} onChange={(e) => setSearch(e.target.value)} />
          </label>
          <div className="pair">
            <select value={status} aria-label={t('c.status')} onChange={(e) => { setStatus(e.target.value); setOffset(0) }}>
              <option value="">{t('c.all.status')}</option>
              <option value="receiving">{t('tr.status.receiving')}</option>
              <option value="pending">{t('tr.status.pending')}</option>
              <option value="finished">{t('tr.filter.finished')}</option>
              <option value="cancelled">{t('tr.status.cancelled')}</option>
              <option value="failed">{t('tr.status.failed')}</option>
              <option value="rejected">{t('tr.status.rejected')}</option>
            </select>
            <select value={dest} aria-label={t('tr.destination')} onChange={(e) => { setDest(e.target.value); setOffset(0) }}>
              <option value="">{t('dash.allDest')}</option>
              {dests?.map((d) => (
                <option key={d.id} value={d.id}>
                  {d.alias}
                </option>
              ))}
            </select>
          </div>
        </div>
        {error && <ErrorBox error={error} onRetry={reload} />}
        {!data && !error && <Loading />}
        {data && data.items.length === 0 && <Empty icon={<ArrowLeftRight size={40} />}>{t('tr.none')}</Empty>}
        {data && data.items.length > 0 && (
          <div className="list">
            {data.items.map((r) => (
              <div key={r.id}>
                <TransferRow r={r} onClick={() => toggle(r.id)} />
                {open === r.id && (
                  <div className="detail">
                    <dl className="props">
                      <dt>{t('tr.destination')}</dt>
                      <dd>{r.destination_alias}</dd>
                      <dt>{t('tr.sender')}</dt>
                      <dd>{[r.sender_alias, r.sender_model, r.sender_ip].filter(Boolean).join(' · ')}</dd>
                      <dt>{t('c.date')}</dt>
                      <dd>{date(r.created_at)}</dd>
                      {r.received_bytes !== r.total_size && (
                        <>
                          <dt>{t('tr.progress')}</dt>
                          <dd>
                            {bytes(r.received_bytes)} / {bytes(r.total_size)}
                          </dd>
                        </>
                      )}
                      {r.error && (
                        <>
                          <dt>{t('c.error')}</dt>
                          <dd className="err-text">{r.error}</dd>
                        </>
                      )}
                    </dl>
                    {!details[r.id] ? (
                      <Loading />
                    ) : (
                      <ul className="file-list">
                        {details[r.id].map((f) => (
                          <li key={f.id}>
                            <span title={f.final_path ?? undefined}>{f.final_path?.split(/[\\/]/).pop() ?? f.name}</span>
                            <span className="muted">{bytes(f.size)}</span>
                            {f.status !== 'done' && (
                              <span>
                                <Badge kind={f.status === 'failed' ? 'err' : 'neutral'}>{t('tr.file.' + f.status)}</Badge> {f.error && <span className="err-text small-text">{f.error}</span>}
                              </span>
                            )}
                          </li>
                        ))}
                      </ul>
                    )}
                  </div>
                )}
              </div>
            ))}
          </div>
        )}
        {data && data.total > 50 && (
          <div className="pager">
            <button disabled={offset === 0} onClick={() => setOffset(Math.max(0, offset - 50))}>
              {t('c.previous')}
            </button>
            <span className="muted small-text">
              {offset + 1}–{Math.min(offset + 50, data.total)} / {data.total}
            </span>
            <button disabled={offset + 50 >= data.total} onClick={() => setOffset(offset + 50)}>
              {t('c.next')}
            </button>
          </div>
        )}
      </section>
    </div>
  )
}
