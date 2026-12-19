import { useEffect, useMemo, useRef, useState } from 'react'
import { Download, FolderInput, FolderOpen, FolderPlus, Image as ImageIcon, Play, Trash2, X } from 'lucide-react'
import { get, on, post, q } from '../api'
import { locale } from '../format'
import { t } from '../i18n'
import { navigate } from '../router'
import { Empty, ErrorBox, Loading, Modal, PageActions, Spinner, toast, toastError } from '../components/ui'
import { deletePaths, downloadPaths } from '../components/fileActions'
import { Viewer, ViewItem } from '../components/Viewer'

type Item = ViewItem & { id: number; mime: string; destination_id: string; exists: boolean }
type Resp = { items: Item[]; total: number; months: { month: string; count: number }[] }
type Albums = { destination_id: string; alias: string; path: string; albums: { name: string; path: string }[] }[]

function monthLabel(m: string) {
  const [y, mo] = m.split('-').map(Number)
  if (!y || !mo) return m
  return new Date(y, mo - 1, 1).toLocaleDateString(locale(), { month: 'long', year: 'numeric' })
}

export default function Media() {
  const [kind, setKind] = useState('')
  const [dest, setDest] = useState('')
  const [month, setMonth] = useState('')
  const [data, setData] = useState<Resp | null>(null)
  const [items, setItems] = useState<Item[]>([])
  const [error, setError] = useState<string | null>(null)
  const [loading, setLoading] = useState(false)
  const [selected, setSelected] = useState<Set<number>>(new Set())
  const [selecting, setSelecting] = useState(false)
  const [viewer, setViewer] = useState<number | null>(null)
  const [moveOpen, setMoveOpen] = useState(false)
  const { data: dests } = useDests()

  const stop = () => {
    setSelected(new Set())
    setSelecting(false)
  }
  const load = async (append = false) => {
    setLoading(true)
    try {
      const [y, m] = month ? month.split('-') : ['', '']
      const r = await get<Resp>('/media' + q({ kind, destination: dest, year: y, month: m, offset: append ? items.length : 0, limit: 120 }))
      setData(r)
      setItems(append ? [...items, ...r.items] : r.items)
      setError(null)
    } catch (e: any) {
      setError(e.message)
    } finally {
      setLoading(false)
    }
  }
  useEffect(() => {
    stop()
    load(false)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [kind, dest, month])

  // New photos and finished operations appear by themselves.
  const reload = useRef(() => {})
  reload.current = () => void (items.length <= 120 && load(false))
  useEffect(() => {
    const offs = [on('transfer_update', () => reload.current()), on('job', (j) => j.status !== 'running' && reload.current())]
    return () => offs.forEach((o) => o())
  }, [])

  // Load the next page when the end of this one comes near.
  const end = useRef<HTMLDivElement>(null)
  const more = !!data && items.length < data.total
  const next = useRef(() => {})
  next.current = () => void (!loading && load(true))
  useEffect(() => {
    if (!more || !end.current) return
    const o = new IntersectionObserver((e) => e[0].isIntersecting && next.current(), { rootMargin: '600px' })
    o.observe(end.current)
    return () => o.disconnect()
  }, [more, items.length])

  const groups = useMemo(() => {
    const g: { key: string; items: { item: Item; index: number }[] }[] = []
    items.forEach((item, index) => {
      const key = (item.taken_at ?? item.received_at ?? '').slice(0, 7)
      if (!g.length || g[g.length - 1].key !== key) g.push({ key, items: [] })
      g[g.length - 1].items.push({ item, index })
    })
    return g
  }, [items])

  const toggle = (id: number) => {
    const n = new Set(selected)
    n.has(id) ? n.delete(id) : n.add(id)
    setSelected(n)
  }

  const chosen = items.filter((i) => selected.has(i.id))
  const forget = (paths: string[]) => setItems((l) => l.map((i) => (paths.includes(i.path) ? { ...i, exists: false } : i)))
  const remove = async () => {
    const paths = chosen.map((i) => i.path)
    if (!(await deletePaths(paths))) return
    forget(paths)
    stop()
  }

  if (error) return <ErrorBox error={error} onRetry={() => load(false)} />
  if (!data) return <Loading />
  const visible = items.filter((i) => i.exists)

  return (
    <div className="stack">
      <PageActions>
        {visible.length > 0 && <button onClick={() => (selecting ? stop() : setSelecting(true))}>{selecting ? t('c.done') : t('c.selectMode')}</button>}
      </PageActions>
      <div className="filters">
        <div className="seg">
          {[
            ['', 'media.all'],
            ['image', 'media.photos'],
            ['video', 'media.videos'],
          ].map(([k, label]) => (
            <button key={k} className={kind === k ? 'on' : ''} aria-pressed={kind === k} onClick={() => setKind(k)}>
              {t(label)}
            </button>
          ))}
        </div>
        <div className="pair">
          <select value={month} aria-label={t('c.date')} onChange={(e) => setMonth(e.target.value)}>
            <option value="">{t('c.all.dates')}</option>
            {data.months.map((m) => (
              <option key={m.month} value={m.month}>
                {monthLabel(m.month)} ({m.count})
              </option>
            ))}
          </select>
          <select value={dest} aria-label={t('tr.destination')} onChange={(e) => setDest(e.target.value)}>
            <option value="">{t('dash.allDest')}</option>
            {dests?.map((d) => (
              <option key={d.destination_id} value={d.destination_id}>
                {d.alias}
              </option>
            ))}
          </select>
        </div>
      </div>

      {selected.size > 0 && (
        <div className="selection-bar" role="toolbar" aria-label={t('ex.selected', { n: selected.size })}>
          <button onClick={() => downloadPaths(chosen)}>
            <Download size={20} /> {t('c.download')}
          </button>
          <button onClick={() => setMoveOpen(true)}>
            <FolderInput size={20} /> {t('ex.move')}
          </button>
          <button className="is-danger" onClick={remove}>
            <Trash2 size={20} /> {t('c.delete')}
          </button>
          <button onClick={stop}>
            <X size={20} /> {t('ex.selected', { n: selected.size })}
          </button>
        </div>
      )}

      {visible.length === 0 && !loading && <Empty icon={<ImageIcon size={40} />}>{t('media.empty')}</Empty>}

      {groups.map((g) => (
        <section key={g.key} className="media-group">
          <h3>{monthLabel(g.key)}</h3>
          <div className="media-grid">
            {g.items
              .filter(({ item }) => item.exists)
              .map(({ item }) => (
                <button
                  key={item.id}
                  className={`media-tile ${selected.has(item.id) ? 'selected' : ''}`}
                  aria-label={item.name}
                  aria-pressed={selecting ? selected.has(item.id) : undefined}
                  onClick={() => (selecting ? toggle(item.id) : setViewer(visible.findIndex((v) => v.id === item.id)))}
                >
                  <img src={'/api/fs/thumb' + q({ path: item.path })} alt="" loading="lazy" decoding="async" onError={(e) => (e.target as HTMLImageElement).classList.add('broken')} />
                  {item.mime?.startsWith('video/') && (
                    <span className="media-badge">
                      <Play size={14} />
                    </span>
                  )}
                  {selecting && <input type="checkbox" className="tile-check" checked={selected.has(item.id)} readOnly tabIndex={-1} aria-hidden="true" />}
                </button>
              ))}
          </div>
        </section>
      ))}

      {more && (
        <div className="center" ref={end}>
          <button onClick={() => load(true)} disabled={loading}>
            {loading && <Spinner />} {t('c.more')}
          </button>
        </div>
      )}

      {viewer !== null && visible[viewer] && (
        <Viewer
          items={visible.map((v) => ({ ...v, kind: v.mime?.startsWith('video/') ? 'video' : 'image' }))}
          index={viewer}
          onIndex={setViewer}
          onClose={() => setViewer(null)}
          onDeleted={(p) => forget([p])}
        />
      )}
      {moveOpen && (
        <MoveToAlbum
          paths={chosen.map((i) => i.path)}
          onClose={() => setMoveOpen(false)}
          onDone={() => {
            stop()
          }}
        />
      )}
    </div>
  )
}

function useDests() {
  const [data, setData] = useState<Albums | null>(null)
  const reload = () => get<Albums>('/media/folders').then(setData).catch(() => {})
  useEffect(() => {
    reload()
  }, [])
  return { data, reload }
}

function MoveToAlbum({ paths, onClose, onDone }: { paths: string[]; onClose: () => void; onDone: () => void }) {
  const { data, reload } = useDests()
  const [target, setTarget] = useState('')
  const [newName, setNewName] = useState('')
  const [parent, setParent] = useState('')
  const [busy, setBusy] = useState(false)

  const create = async () => {
    if (!newName.trim() || !parent) return
    try {
      const r = await post<{ path: string }>('/fs/mkdir', { path: parent, name: newName.trim() })
      setTarget(r.path)
      setNewName('')
      reload()
      toast(t('c.saved'))
    } catch (e) {
      toastError(e)
    }
  }
  const move = async () => {
    setBusy(true)
    try {
      await post('/fs/move', { paths, target, conflict: 'rename' })
      onDone()
      onClose()
    } catch (e) {
      toastError(e)
    } finally {
      setBusy(false)
    }
  }
  return (
    <Modal
      title={t('media.moveTo')}
      onClose={onClose}
      footer={
        <>
          <button onClick={onClose}>{t('c.cancel')}</button>
          <button className="primary" disabled={!target || busy} onClick={move}>
            {busy && <Spinner />} {t('ex.move')}
          </button>
        </>
      }
    >
      {!data && <Loading />}
      {data?.map((d) => (
        <div key={d.destination_id} className="album-group">
          <h4>
            <FolderOpen size={14} /> {d.alias}
          </h4>
          <div className="album-list">
            <button className={target === d.path ? 'album on' : 'album'} onClick={() => setTarget(d.path)}>
              {d.path.split(/[\\/]/).pop()}
            </button>
            {d.albums.map((a) => (
              <button key={a.path} className={target === a.path ? 'album on' : 'album'} onClick={() => setTarget(a.path)}>
                {a.name}
              </button>
            ))}
          </div>
        </div>
      ))}
      <div className="field">
        <span>{t('media.newAlbum')}</span>
        <div className="inline-fields">
          <select value={parent} onChange={(e) => setParent(e.target.value)}>
            <option value="">—</option>
            {data?.map((d) => (
              <option key={d.path} value={d.path}>
                {d.alias}
              </option>
            ))}
          </select>
          <input value={newName} placeholder={t('media.albumName')} onChange={(e) => setNewName(e.target.value)} />
          <button onClick={create} disabled={!newName.trim() || !parent}>
            <FolderPlus size={14} /> {t('c.create')}
          </button>
        </div>
      </div>
      <button className="plain" onClick={() => navigate('explorer', { path: target || data?.[0]?.path || '' })}>
        {t('media.browse')}
      </button>
    </Modal>
  )
}
