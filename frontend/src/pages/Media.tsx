import { useEffect, useMemo, useState } from 'react'
import { FolderInput, FolderOpen, FolderPlus, Image as ImageIcon, Play, X } from 'lucide-react'
import { get, post, q } from '../api'
import { locale } from '../format'
import { t } from '../i18n'
import { navigate } from '../router'
import { Empty, ErrorBox, Loading, Modal, Spinner, toast, toastError } from '../components/ui'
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
  const [viewer, setViewer] = useState<number | null>(null)
  const [moveOpen, setMoveOpen] = useState(false)
  const { data: dests } = useDests()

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
    setSelected(new Set())
    load(false)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [kind, dest, month])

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

  if (error) return <ErrorBox error={error} onRetry={() => load(false)} />
  if (!data) return <Loading />
  const visible = items.filter((i) => i.exists)

  return (
    <div className="stack">
      <div className="filters">
        <div className="seg">
          <button className={kind === '' ? 'on' : ''} onClick={() => setKind('')}>
            {t('media.all')}
          </button>
          <button className={kind === 'image' ? 'on' : ''} onClick={() => setKind('image')}>
            {t('media.photos')}
          </button>
          <button className={kind === 'video' ? 'on' : ''} onClick={() => setKind('video')}>
            {t('media.videos')}
          </button>
        </div>
        <select value={dest} onChange={(e) => setDest(e.target.value)}>
          <option value="">{t('dash.allDest')}</option>
          {dests?.map((d) => (
            <option key={d.destination_id} value={d.destination_id}>
              {d.alias}
            </option>
          ))}
        </select>
        <select value={month} onChange={(e) => setMonth(e.target.value)}>
          <option value="">{t('c.all')}</option>
          {data.months.map((m) => (
            <option key={m.month} value={m.month}>
              {monthLabel(m.month)} ({m.count})
            </option>
          ))}
        </select>
        <span className="spacer" />
        <span className="muted small-text">{data.total}</span>
      </div>

      {selected.size > 0 && (
        <div className="selection-bar">
          <span>{t('ex.selected', { n: selected.size })}</span>
          <button className="small" onClick={() => setMoveOpen(true)}>
            <FolderInput size={14} /> {t('media.moveTo')}
          </button>
          <button className="icon-btn" onClick={() => setSelected(new Set())}>
            <X size={16} />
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
                <div key={item.id} className={`media-tile ${selected.has(item.id) ? 'selected' : ''}`} onClick={() => setViewer(visible.findIndex((v) => v.id === item.id))}>
                  <img src={'/api/fs/thumb' + q({ path: item.path })} alt={item.name} loading="lazy" decoding="async" onError={(e) => ((e.target as HTMLImageElement).classList.add('broken'))} />
                  {item.kind === 'video' || item.mime?.startsWith('video/') ? (
                    <span className="media-badge">
                      <Play size={14} />
                    </span>
                  ) : null}
                  <input
                    type="checkbox"
                    className="tile-check"
                    checked={selected.has(item.id)}
                    onClick={(e) => e.stopPropagation()}
                    onChange={() => toggle(item.id)}
                    aria-label={item.name}
                  />
                  <span className="media-name">{item.name}</span>
                </div>
              ))}
          </div>
        </section>
      ))}

      {items.length < data.total && (
        <div className="center">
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
        />
      )}
      {moveOpen && (
        <MoveToAlbum
          paths={items.filter((i) => selected.has(i.id)).map((i) => i.path)}
          onClose={() => setMoveOpen(false)}
          onDone={() => {
            setSelected(new Set())
            setTimeout(() => load(false), 1200)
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
          <button className="small" onClick={create} disabled={!newName.trim() || !parent}>
            <FolderPlus size={14} /> {t('c.create')}
          </button>
        </div>
      </div>
      <button className="link" onClick={() => navigate('explorer', { path: target || data?.[0]?.path || '' })}>
        {t('media.browse')}
      </button>
    </Modal>
  )
}
