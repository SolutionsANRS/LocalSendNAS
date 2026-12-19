import { DragEvent, MouseEvent, useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  ArrowDownAZ,
  BarChart3,
  ChevronDown,
  ChevronRight,
  Copy,
  Download,
  File,
  FileArchive,
  FileAudio,
  FileText,
  FileVideo,
  Folder,
  FolderInput,
  FolderPlus,
  HardDrive,
  Image as ImageIcon,
  Info,
  LayoutGrid,
  List,
  MoreVertical,
  Pencil,
  Radio,
  RadioTower,
  Search,
  Trash2,
  Upload,
  X,
} from 'lucide-react'
import { downloadPost, get, on, post, q, uploadFile } from '../api'
import { t } from '../i18n'
import { bytes, date, pct } from '../format'
import { navigate, useRoute } from '../router'
import { Badge, confirmDialog, Empty, ErrorBox, FolderPicker, Loading, Modal, Progress, PromptModal, Spinner, toast, toastError } from '../components/ui'
import { Destination, DestinationForm } from '../components/DestinationForm'
import { Viewer } from '../components/Viewer'

export type Entry = {
  name: string
  path: string
  is_dir: boolean
  size: number
  modified?: string
  kind: string
  mime: string
  destination?: { id: string; alias: string; enabled: boolean } | null
}

type Listing = { path: string; parent?: string | null; items: Entry[]; total: number; offset: number; destination?: Entry['destination']; recycle_bin: boolean }
type Root = { path: string; name: string; total: number; available: number; exists: boolean }
type Job = { id: string; kind: string; total_items: number; done_items: number; total_bytes: number; done_bytes: number; current: string; status: string; errors: string[] }

export function KindIcon({ e, size = 18 }: { e: { is_dir: boolean; kind: string }; size?: number }) {
  if (e.is_dir) return <Folder size={size} className="ic-folder" />
  switch (e.kind) {
    case 'image':
      return <ImageIcon size={size} className="ic-image" />
    case 'video':
      return <FileVideo size={size} className="ic-video" />
    case 'audio':
      return <FileAudio size={size} />
    case 'document':
      return <FileText size={size} />
    case 'archive':
      return <FileArchive size={size} />
    default:
      return <File size={size} />
  }
}

export const thumbUrl = (path: string, size: 's' | 'l' = 's') => '/api/fs/thumb' + q({ path, size })
export const canThumb = (e: Entry) => !e.is_dir && (e.kind === 'image' || e.kind === 'video')

export function Thumb({ e, size = 's' }: { e: Entry; size?: 's' | 'l' }) {
  const [failed, setFailed] = useState(false)
  if (!canThumb(e) || failed) return <KindIcon e={e} size={size === 'l' ? 40 : 18} />
  return <img src={thumbUrl(e.path, size)} alt="" loading="lazy" decoding="async" onError={() => setFailed(true)} />
}

export default function Explorer() {
  const route = useRoute()
  const [roots, setRoots] = useState<Root[] | null>(null)
  const [path, setPath] = useState<string | null>(route.params.get('path'))
  const [listing, setListing] = useState<Listing | null>(null)
  const [items, setItems] = useState<Entry[]>([])
  const [error, setError] = useState<string | null>(null)
  const [loading, setLoading] = useState(false)
  const [view, setView] = useState<'list' | 'grid'>((localStorage.getItem('lsn_view') as 'list') || 'list')
  const [sort, setSort] = useState('name')
  const [order, setOrder] = useState<'asc' | 'desc'>('asc')
  const [kind, setKind] = useState('all')
  const [selected, setSelected] = useState<Set<string>>(new Set())
  const [lastClick, setLastClick] = useState<number | null>(null)
  const [search, setSearch] = useState('')
  const [results, setResults] = useState<{ items: Entry[]; truncated: boolean } | null>(null)
  const [menu, setMenu] = useState<{ x: number; y: number; entry: Entry | null } | null>(null)
  const [modal, setModal] = useState<
    | { type: 'mkdir' }
    | { type: 'rename'; entry: Entry }
    | { type: 'target'; op: 'move' | 'copy'; paths: string[] }
    | { type: 'props'; entry: Entry }
    | { type: 'dest'; path: string; dest?: Destination }
    | null
  >(null)
  const [viewer, setViewer] = useState<number | null>(null)
  const [dragOver, setDragOver] = useState(false)
  const [uploads, setUploads] = useState<{ total: number; done: number; count: number } | null>(null)
  const [jobs, setJobs] = useState<Record<string, Job>>({})
  const [showTree, setShowTree] = useState(window.innerWidth > 900)
  const fileInput = useRef<HTMLInputElement>(null)

  useEffect(() => {
    get<Root[]>('/fs/roots')
      .then((r) => {
        setRoots(r)
        if (!path && r.length) setPath(r[0].path)
      })
      .catch((e) => setError(e.message))
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  useEffect(() => {
    const p = route.params.get('path')
    if (p && p !== path) setPath(p)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [route])

  const load = useCallback(
    async (append = false) => {
      if (!path) return
      setLoading(true)
      try {
        const r = await get<Listing>('/fs/list' + q({ path, sort, order, kind: kind === 'all' ? '' : kind, offset: append ? items.length : 0, limit: 300 }))
        setListing(r)
        setItems(append ? [...items, ...r.items] : r.items)
        setError(null)
      } catch (e: any) {
        setError(e.message)
      } finally {
        setLoading(false)
      }
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [path, sort, order, kind, items.length],
  )

  useEffect(() => {
    setSelected(new Set())
    setResults(null)
    setSearch('')
    load(false)
    if (path && route.params.get('path') !== path) window.history.replaceState(null, '', `#/explorer?path=${encodeURIComponent(path)}`)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [path, sort, order, kind])

  useEffect(
    () =>
      on('job', (j: Job) => {
        setJobs((x) => ({ ...x, [j.id]: j }))
        if (j.status !== 'running') {
          if (j.errors.length) toast(j.errors.slice(0, 3).join('\n'), 'err')
          setTimeout(() => setJobs((x) => {
            const n = { ...x }
            delete n[j.id]
            return n
          }), 2500)
          load(false)
        }
      }),
    [load],
  )

  const shown = results ? results.items : items
  const sel = useMemo(() => shown.filter((e) => selected.has(e.path)), [shown, selected])
  const media = useMemo(() => shown.filter((e) => !e.is_dir && (e.kind === 'image' || e.kind === 'video')), [shown])

  const open = (e: Entry) => {
    if (e.is_dir) setPath(e.path)
    else if (e.kind === 'image' || e.kind === 'video') setViewer(media.findIndex((m) => m.path === e.path))
    else window.open('/api/fs/raw' + q({ path: e.path }), '_blank', 'noopener')
  }

  const click = (ev: MouseEvent, e: Entry, i: number) => {
    const next = new Set(ev.ctrlKey || ev.metaKey ? selected : [])
    if (ev.shiftKey && lastClick !== null) {
      const [a, b] = [Math.min(lastClick, i), Math.max(lastClick, i)]
      for (let k = a; k <= b; k++) next.add(shown[k].path)
    } else if ((ev.ctrlKey || ev.metaKey) && selected.has(e.path)) next.delete(e.path)
    else next.add(e.path)
    setSelected(next)
    setLastClick(i)
  }
  const toggleSel = (e: Entry) => {
    const n = new Set(selected)
    n.has(e.path) ? n.delete(e.path) : n.add(e.path)
    setSelected(n)
  }

  const doSearch = async () => {
    if (!path || search.trim().length < 2) {
      setResults(null)
      return
    }
    setLoading(true)
    try {
      setResults(await get('/fs/search' + q({ path, q: search.trim(), kind: kind === 'all' ? '' : kind })))
    } catch (e) {
      toastError(e)
    } finally {
      setLoading(false)
    }
  }

  const remove = async (paths: string[]) => {
    const text = (
      <>
        <p>{t('ex.deleteConfirm', { n: paths.length })}</p>
        <p className={listing?.recycle_bin ? 'muted' : 'err-text'}>{listing?.recycle_bin ? t('ex.deleteRecycle') : t('ex.deletePermanent')}</p>
      </>
    )
    if (!(await confirmDialog(t('c.delete'), text, { danger: true, ok: t('c.delete') }))) return
    try {
      await post('/fs/delete', { paths, recycle: true })
      setSelected(new Set())
    } catch (e) {
      toastError(e)
    }
  }

  const download = async (entries: Entry[]) => {
    if (entries.length === 1 && !entries[0].is_dir) {
      window.location.href = '/api/fs/download' + q({ path: entries[0].path })
      return
    }
    try {
      await downloadPost('/fs/zip', { paths: entries.map((e) => e.path) }, 'localsendnas.zip')
    } catch (e) {
      toastError(e)
    }
  }

  const uploadFiles = async (files: { file: File; rel: string }[]) => {
    if (!path || !files.length) return
    const total = files.reduce((a, f) => a + f.file.size, 0)
    let base = 0
    setUploads({ total, done: 0, count: files.length })
    for (const f of files) {
      try {
        await uploadFile(path, f.rel, f.file, 'rename', (l) => setUploads({ total, done: base + l, count: files.length }))
      } catch (e) {
        toastError(e)
      }
      base += f.file.size
    }
    setUploads(null)
    load(false)
  }

  const onDrop = async (ev: DragEvent) => {
    ev.preventDefault()
    setDragOver(false)
    const internal = ev.dataTransfer.getData('application/x-lsn-paths')
    if (internal) return // dropped on background: nothing
    const list: { file: File; rel: string }[] = []
    const entries = Array.from(ev.dataTransfer.items).map((i) => (i as any).webkitGetAsEntry?.()).filter(Boolean)
    if (entries.length) {
      const walk = async (entry: any, prefix: string): Promise<void> => {
        if (entry.isFile) {
          const file: File = await new Promise((res, rej) => entry.file(res, rej))
          list.push({ file, rel: prefix + file.name })
        } else if (entry.isDirectory) {
          const reader = entry.createReader()
          let batch: any[] = []
          do {
            batch = await new Promise((res, rej) => reader.readEntries(res, rej))
            for (const b of batch) await walk(b, prefix + entry.name + '/')
          } while (batch.length)
        }
      }
      for (const e of entries) await walk(e, '')
    } else {
      for (const f of Array.from(ev.dataTransfer.files)) list.push({ file: f, rel: f.name })
    }
    uploadFiles(list)
  }

  const dropOnFolder = async (ev: DragEvent, target: Entry) => {
    const data = ev.dataTransfer.getData('application/x-lsn-paths')
    if (!data || !target.is_dir) return
    ev.preventDefault()
    ev.stopPropagation()
    const paths: string[] = JSON.parse(data).filter((p: string) => p !== target.path)
    if (!paths.length) return
    try {
      await post('/fs/move', { paths, target: target.path, conflict: 'rename' })
    } catch (e) {
      toastError(e)
    }
  }

  const dragStart = (ev: DragEvent, e: Entry) => {
    const paths = selected.has(e.path) ? [...selected] : [e.path]
    ev.dataTransfer.setData('application/x-lsn-paths', JSON.stringify(paths))
    ev.dataTransfer.effectAllowed = 'move'
  }

  const contextMenu = (ev: MouseEvent, e: Entry | null) => {
    ev.preventDefault()
    if (e && !selected.has(e.path)) setSelected(new Set([e.path]))
    setMenu({ x: Math.min(ev.clientX, window.innerWidth - 280), y: Math.min(ev.clientY, window.innerHeight - 380), entry: e })
  }

  useEffect(() => {
    const close = () => setMenu(null)
    window.addEventListener('click', close)
    window.addEventListener('scroll', close, true)
    return () => {
      window.removeEventListener('click', close)
      window.removeEventListener('scroll', close, true)
    }
  }, [])

  const openDest = async (entryPath: string, destId?: string) => {
    let dest: Destination | undefined
    if (destId) {
      const all = await get<Destination[]>('/destinations')
      dest = all.find((d) => d.id === destId)
    }
    setModal({ type: 'dest', path: entryPath, dest })
  }
  const disableDest = async (destId: string) => {
    try {
      await post(`/destinations/${destId}/toggle`, { enabled: false })
      toast(t('c.saved'))
      load(false)
    } catch (e) {
      toastError(e)
    }
  }

  const crumbs = useMemo(() => {
    if (!path || !roots) return []
    const root = roots.find((r) => path === r.path || path.startsWith(r.path.replace(/[\\/]$/, '') + '/') || path.startsWith(r.path.replace(/[\\/]$/, '') + '\\'))
    if (!root) return [{ name: path, path }]
    const sep = root.path.includes('\\') && !root.path.includes('/') ? '\\' : '/'
    const rest = path.slice(root.path.length).split(/[\\/]/).filter(Boolean)
    const out = [{ name: root.name, path: root.path }]
    let acc = root.path.replace(/[\\/]$/, '')
    for (const r of rest) {
      acc += sep + r
      out.push({ name: r, path: acc })
    }
    return out
  }, [path, roots])

  if (error && !listing) return <ErrorBox error={error} onRetry={() => load(false)} />
  if (!roots) return <Loading />
  if (roots.length === 0) return <Empty icon={<HardDrive size={40} />}>{t('ex.noRoots')}</Empty>

  const menuEntry = menu?.entry
  const runningJobs = Object.values(jobs)

  return (
    <div className="explorer" onDragOver={(e) => { if (!e.dataTransfer.types.includes('application/x-lsn-paths')) { e.preventDefault(); setDragOver(true) } }} onDragLeave={(e) => e.currentTarget === e.target && setDragOver(false)} onDrop={onDrop}>
      {showTree && (
        <aside className="tree">
          {roots.map((r) => (
            <TreeNode key={r.path} name={r.name} path={r.path} current={path ?? ''} onSelect={setPath} root total={r.total} available={r.available} />
          ))}
        </aside>
      )}
      <section className="explorer-main" onContextMenu={(e) => contextMenu(e, null)}>
        <div className="explorer-bar">
          <button className="icon-btn" onClick={() => setShowTree(!showTree)} title={t('ex.roots')}>
            <HardDrive size={18} />
          </button>
          <nav className="crumbs">
            {crumbs.map((c, i) => (
              <span key={c.path}>
                {i > 0 && <ChevronRight size={14} />}
                <button className="link" onClick={() => setPath(c.path)} onDragOver={(e) => e.preventDefault()} onDrop={(e) => dropOnFolder(e, { ...c, is_dir: true } as Entry)}>
                  {c.name}
                </button>
              </span>
            ))}
          </nav>
          {listing?.destination && (
            <Badge kind={listing.destination.enabled ? 'ok' : 'neutral'}>
              <Radio size={12} /> {listing.destination.alias}
            </Badge>
          )}
        </div>
        <div className="explorer-tools">
          <div className="search-box">
            <Search size={16} />
            <input value={search} placeholder={t('ex.searchHere')} onChange={(e) => setSearch(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && doSearch()} />
            {results && (
              <button className="icon-btn" onClick={() => { setResults(null); setSearch('') }}>
                <X size={14} />
              </button>
            )}
          </div>
          <select value={kind} onChange={(e) => setKind(e.target.value)} aria-label={t('ex.filter')}>
            <option value="all">{t('c.all')}</option>
            {['folder', 'image', 'video', 'audio', 'document', 'archive', 'other'].map((k) => (
              <option key={k} value={k}>
                {t('type.' + k)}
              </option>
            ))}
          </select>
          <select value={sort} onChange={(e) => setSort(e.target.value)} aria-label={t('ex.sort')}>
            <option value="name">{t('c.name')}</option>
            <option value="date">{t('c.date')}</option>
            <option value="size">{t('c.size')}</option>
            <option value="type">{t('c.type')}</option>
          </select>
          <button className="icon-btn" onClick={() => setOrder(order === 'asc' ? 'desc' : 'asc')} title={order}>
            <ArrowDownAZ size={18} style={{ transform: order === 'desc' ? 'scaleY(-1)' : undefined }} />
          </button>
          <div className="seg">
            <button className={view === 'list' ? 'on' : ''} onClick={() => { setView('list'); localStorage.setItem('lsn_view', 'list') }} title={t('ex.list')}>
              <List size={16} />
            </button>
            <button className={view === 'grid' ? 'on' : ''} onClick={() => { setView('grid'); localStorage.setItem('lsn_view', 'grid') }} title={t('ex.grid')}>
              <LayoutGrid size={16} />
            </button>
          </div>
          <span className="spacer" />
          <button onClick={() => setModal({ type: 'mkdir' })}>
            <FolderPlus size={16} /> <span className="hide-sm">{t('ex.newFolder')}</span>
          </button>
          <button onClick={() => fileInput.current?.click()}>
            <Upload size={16} /> <span className="hide-sm">{t('ex.upload')}</span>
          </button>
          <input ref={fileInput} type="file" multiple hidden onChange={(e) => { uploadFiles(Array.from(e.target.files ?? []).map((f) => ({ file: f, rel: f.name }))); e.target.value = '' }} />
        </div>

        {sel.length > 0 && (
          <div className="selection-bar">
            <span>{t('ex.selected', { n: sel.length })}</span>
            <button className="small" onClick={() => download(sel)}>
              <Download size={14} /> {sel.length === 1 && !sel[0].is_dir ? t('c.download') : t('ex.zip')}
            </button>
            <button className="small" onClick={() => setModal({ type: 'target', op: 'move', paths: sel.map((e) => e.path) })}>
              <FolderInput size={14} /> {t('ex.move')}
            </button>
            <button className="small" onClick={() => setModal({ type: 'target', op: 'copy', paths: sel.map((e) => e.path) })}>
              <Copy size={14} /> {t('ex.copy')}
            </button>
            {sel.length === 1 && (
              <button className="small" onClick={() => setModal({ type: 'rename', entry: sel[0] })}>
                <Pencil size={14} /> {t('ex.rename')}
              </button>
            )}
            <button className="small danger-ghost" onClick={() => remove(sel.map((e) => e.path))}>
              <Trash2 size={14} /> {t('c.delete')}
            </button>
            <button className="icon-btn" onClick={() => setSelected(new Set())}>
              <X size={16} />
            </button>
          </div>
        )}

        {(uploads || runningJobs.length > 0) && (
          <div className="jobs">
            {uploads && (
              <div className="job">
                <span>{t('ex.uploading', { n: uploads.count })}</span>
                <Progress value={pct(uploads.done, uploads.total)} />
              </div>
            )}
            {runningJobs.map((j) => (
              <div className="job" key={j.id}>
                <span>
                  {t(j.kind === 'delete' ? 'c.delete' : 'ex.' + j.kind)} — {j.current} ({j.done_items}/{j.total_items})
                </span>
                <Progress value={j.total_bytes ? pct(j.done_bytes, j.total_bytes) : pct(j.done_items, j.total_items)} />
                {j.status === 'running' && (
                  <button className="icon-btn" onClick={() => post('/fs/jobs/cancel', { id: j.id })}>
                    <X size={14} />
                  </button>
                )}
              </div>
            ))}
          </div>
        )}

        {results && (
          <div className="muted small-text results-head">
            {t('ex.searchResults')} ({results.items.length}) {results.truncated && `— ${t('ex.truncated')}`}
          </div>
        )}
        {loading && !shown.length && <Loading />}
        {!loading && shown.length === 0 && <Empty icon={<Folder size={40} />}>{t('ex.empty')}</Empty>}

        {view === 'list' && shown.length > 0 && (
          <div className="table-wrap">
            <table className="table files">
              <thead>
                <tr>
                  <th className="col-check">
                    <input type="checkbox" aria-label={t('ex.selectAll')} checked={sel.length === shown.length && shown.length > 0} onChange={(e) => setSelected(e.target.checked ? new Set(shown.map((x) => x.path)) : new Set())} />
                  </th>
                  <th>{t('c.name')}</th>
                  <th className="hide-sm">{t('c.date')}</th>
                  <th className="num">{t('c.size')}</th>
                  <th className="col-menu" />
                </tr>
              </thead>
              <tbody>
                {shown.map((e, i) => (
                  <tr
                    key={e.path}
                    className={selected.has(e.path) ? 'selected' : ''}
                    onClick={(ev) => click(ev, e, i)}
                    onDoubleClick={() => open(e)}
                    onContextMenu={(ev) => { ev.stopPropagation(); contextMenu(ev, e) }}
                    draggable
                    onDragStart={(ev) => dragStart(ev, e)}
                    onDragOver={(ev) => e.is_dir && ev.dataTransfer.types.includes('application/x-lsn-paths') && ev.preventDefault()}
                    onDrop={(ev) => dropOnFolder(ev, e)}
                  >
                    <td className="col-check" onClick={(ev) => { ev.stopPropagation(); toggleSel(e) }}>
                      <input type="checkbox" checked={selected.has(e.path)} readOnly aria-label={e.name} />
                    </td>
                    <td>
                      <div className="file-name">
                        <span className="file-icon">{canThumb(e) ? <Thumb e={e} /> : <KindIcon e={e} />}</span>
                        <button className="link name" onClick={(ev) => { ev.stopPropagation(); open(e) }}>
                          {e.name}
                        </button>
                        {e.destination && (
                          <span title={t('ex.isDestination', { alias: e.destination.alias })}>
                            <RadioTower size={14} className={e.destination.enabled ? 'ok-icon' : 'muted'} />
                          </span>
                        )}
                        {results && <span className="muted small-text hide-sm">{e.path}</span>}
                      </div>
                    </td>
                    <td className="hide-sm muted">{date(e.modified)}</td>
                    <td className="num muted">{e.is_dir ? '' : bytes(e.size)}</td>
                    <td className="col-menu">
                      <button className="icon-btn" onClick={(ev) => { ev.stopPropagation(); contextMenu(ev, e) }} aria-label="menu">
                        <MoreVertical size={16} />
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}

        {view === 'grid' && shown.length > 0 && (
          <div className="file-grid">
            {shown.map((e, i) => (
              <div
                key={e.path}
                className={`file-tile ${selected.has(e.path) ? 'selected' : ''}`}
                onClick={(ev) => click(ev, e, i)}
                onDoubleClick={() => open(e)}
                onContextMenu={(ev) => { ev.stopPropagation(); contextMenu(ev, e) }}
                draggable
                onDragStart={(ev) => dragStart(ev, e)}
                onDragOver={(ev) => e.is_dir && ev.dataTransfer.types.includes('application/x-lsn-paths') && ev.preventDefault()}
                onDrop={(ev) => dropOnFolder(ev, e)}
              >
                <input type="checkbox" className="tile-check" checked={selected.has(e.path)} onClick={(ev) => ev.stopPropagation()} onChange={() => toggleSel(e)} aria-label={e.name} />
                <div className="file-thumb">
                  <Thumb e={e} size="s" />
                  {e.destination && <RadioTower size={16} className="tile-dest ok-icon" />}
                </div>
                <div className="file-tile-name" title={e.name}>
                  {e.name}
                </div>
                <div className="muted small-text">{e.is_dir ? '' : bytes(e.size)}</div>
              </div>
            ))}
          </div>
        )}

        {!results && listing && items.length < listing.total && (
          <div className="center">
            <button onClick={() => load(true)} disabled={loading}>
              {loading && <Spinner />} {t('c.more')} ({items.length}/{listing.total})
            </button>
          </div>
        )}
        {dragOver && <div className="drop-overlay">{t('ex.dropHere')}</div>}
      </section>

      {menu && (
        <div className="context-menu" style={{ left: menu.x, top: menu.y }} onClick={(e) => e.stopPropagation()}>
          {menuEntry ? (
            <>
              <button onClick={() => { open(menuEntry); setMenu(null) }}>
                <ChevronRight size={16} /> {t('c.open')}
              </button>
              <button onClick={() => { download(sel.length ? sel : [menuEntry]); setMenu(null) }}>
                <Download size={16} /> {t('c.download')}
              </button>
              <button onClick={() => { setModal({ type: 'rename', entry: menuEntry }); setMenu(null) }}>
                <Pencil size={16} /> {t('ex.rename')}
              </button>
              <button onClick={() => { setModal({ type: 'target', op: 'move', paths: sel.length ? sel.map((e) => e.path) : [menuEntry.path] }); setMenu(null) }}>
                <FolderInput size={16} /> {t('ex.move')}
              </button>
              <button onClick={() => { setModal({ type: 'target', op: 'copy', paths: sel.length ? sel.map((e) => e.path) : [menuEntry.path] }); setMenu(null) }}>
                <Copy size={16} /> {t('ex.copy')}
              </button>
              <button onClick={() => { setModal({ type: 'props', entry: menuEntry }); setMenu(null) }}>
                <Info size={16} /> {t('ex.props')}
              </button>
              {menuEntry.is_dir && (
                <>
                  <hr />
                  {menuEntry.destination ? (
                    <>
                      <button onClick={() => { openDest(menuEntry.path, menuEntry.destination!.id); setMenu(null) }}>
                        <RadioTower size={16} /> {t('ex.editLs')}
                      </button>
                      {menuEntry.destination.enabled && (
                        <button onClick={() => { disableDest(menuEntry.destination!.id); setMenu(null) }}>
                          <Radio size={16} /> {t('ex.disableLs')}
                        </button>
                      )}
                      <button onClick={() => { navigate('dashboard'); setMenu(null) }}>
                        <BarChart3 size={16} /> {t('ex.statsLs')}
                      </button>
                    </>
                  ) : (
                    <button className="accent" onClick={() => { openDest(menuEntry.path); setMenu(null) }}>
                      <RadioTower size={16} /> {t('ex.enableLs')}
                    </button>
                  )}
                </>
              )}
              <hr />
              <button className="danger-ghost" onClick={() => { remove(sel.length ? sel.map((e) => e.path) : [menuEntry.path]); setMenu(null) }}>
                <Trash2 size={16} /> {t('c.delete')}
              </button>
            </>
          ) : (
            <>
              <button onClick={() => { setModal({ type: 'mkdir' }); setMenu(null) }}>
                <FolderPlus size={16} /> {t('ex.newFolder')}
              </button>
              <button onClick={() => { fileInput.current?.click(); setMenu(null) }}>
                <Upload size={16} /> {t('ex.upload')}
              </button>
              {path && !listing?.destination && (
                <button className="accent" onClick={() => { openDest(path); setMenu(null) }}>
                  <RadioTower size={16} /> {t('ex.enableLs')}
                </button>
              )}
              {listing?.destination && (
                <button onClick={() => { openDest(path!, listing.destination!.id); setMenu(null) }}>
                  <RadioTower size={16} /> {t('ex.editLs')}
                </button>
              )}
            </>
          )}
        </div>
      )}

      {modal?.type === 'mkdir' && (
        <PromptModal title={t('ex.newFolder')} label={t('c.name')} onClose={() => setModal(null)} onSubmit={async (name) => { await post('/fs/mkdir', { path, name }); load(false) }} />
      )}
      {modal?.type === 'rename' && (
        <PromptModal title={t('ex.rename')} label={t('c.name')} initial={modal.entry.name} onClose={() => setModal(null)} onSubmit={async (v) => { await post('/fs/rename', { path: modal.entry.path, new_name: v }); load(false) }} />
      )}
      {modal?.type === 'target' && <TargetModal op={modal.op} paths={modal.paths} start={path ?? ''} onClose={() => setModal(null)} onDone={() => setSelected(new Set())} />}
      {modal?.type === 'props' && <PropsModal entry={modal.entry} onClose={() => setModal(null)} />}
      {modal?.type === 'dest' && <DestinationForm initial={modal.dest} presetPath={modal.path} onClose={() => setModal(null)} onSaved={() => load(false)} />}
      {viewer !== null && media[viewer] && <Viewer items={media.map((m) => ({ path: m.path, name: m.name, kind: m.kind, size: m.size }))} index={viewer} onIndex={setViewer} onClose={() => setViewer(null)} />}
    </div>
  )
}

function TreeNode({ name, path, current, onSelect, root, total, available }: { name: string; path: string; current: string; onSelect: (p: string) => void; root?: boolean; total?: number; available?: number }) {
  const inside = current === path || current.startsWith(path.replace(/[\\/]$/, '') + '/') || current.startsWith(path.replace(/[\\/]$/, '') + '\\')
  const [open, setOpen] = useState(inside)
  const [children, setChildren] = useState<{ name: string; path: string; has_children: boolean; destination?: unknown }[] | null>(null)
  useEffect(() => {
    if (inside) setOpen(true)
  }, [inside])
  useEffect(() => {
    if (open && !children) get('/fs/tree' + q({ path })).then(setChildren).catch(() => setChildren([]))
  }, [open, children, path])
  return (
    <div className="tree-node">
      <div className={`tree-row ${current === path ? 'active' : ''}`}>
        <button className="icon-btn tiny" onClick={() => setOpen(!open)} aria-label="toggle">
          {open ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
        </button>
        <button className="tree-label" onClick={() => onSelect(path)} title={path}>
          {root ? <HardDrive size={15} /> : <Folder size={15} className="ic-folder" />}
          <span>{name}</span>
        </button>
      </div>
      {root && total ? <div className="tree-space"><Progress value={pct(total - (available ?? 0), total)} /></div> : null}
      {open && children && (
        <div className="tree-children">
          {children.map((c) => (
            <TreeNode key={c.path} name={c.name} path={c.path} current={current} onSelect={onSelect} />
          ))}
        </div>
      )}
    </div>
  )
}

function TargetModal({ op, paths, start, onClose, onDone }: { op: 'move' | 'copy'; paths: string[]; start: string; onClose: () => void; onDone: () => void }) {
  const [target, setTarget] = useState(start)
  const [conflict, setConflict] = useState('rename')
  const [busy, setBusy] = useState(false)
  const go = async () => {
    setBusy(true)
    try {
      await post(`/fs/${op}`, { paths, target, conflict })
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
      title={`${t('ex.' + op)} — ${t('ex.chooseTarget')}`}
      onClose={onClose}
      footer={
        <>
          <button onClick={onClose}>{t('c.cancel')}</button>
          <button className="primary" disabled={busy || !target} onClick={go}>
            {busy && <Spinner />} {t('ex.' + op)}
          </button>
        </>
      }
    >
      <FolderPicker value={target} onChange={setTarget} />
      <label className="field">
        <span>{t('ex.conflict')}</span>
        <select value={conflict} onChange={(e) => setConflict(e.target.value)}>
          <option value="rename">{t('conflict.rename')}</option>
          <option value="skip">{t('conflict.skip')}</option>
          <option value="overwrite">{t('conflict.overwrite')}</option>
        </select>
      </label>
    </Modal>
  )
}

function PropsModal({ entry, onClose }: { entry: Entry; onClose: () => void }) {
  const [p, setP] = useState<any>(null)
  const [err, setErr] = useState<string | null>(null)
  useEffect(() => {
    get('/fs/props' + q({ path: entry.path })).then(setP).catch((e) => setErr(e.message))
  }, [entry.path])
  return (
    <Modal title={`${t('ex.props')} — ${entry.name}`} onClose={onClose}>
      {err && <ErrorBox error={err} />}
      {!p && !err && <Loading />}
      {p && (
        <dl className="props">
          <dt>{t('c.path')}</dt>
          <dd className="mono">{p.path}</dd>
          <dt>{t('c.type')}</dt>
          <dd>{p.is_dir ? t('type.folder') : `${t('type.' + p.kind)} (${p.mime})`}</dd>
          {!p.is_dir && (
            <>
              <dt>{t('c.size')}</dt>
              <dd>
                {bytes(p.size)} ({p.size.toLocaleString()} o)
              </dd>
            </>
          )}
          {p.content && (
            <>
              <dt>{t('ex.content')}</dt>
              <dd>
                {p.content.files} {t('tr.files').toLowerCase()}, {p.content.folders} {t('type.folder').toLowerCase()}, {bytes(p.content.bytes)}
                {!p.content.complete && ' …'}
              </dd>
            </>
          )}
          <dt>{t('ex.modified')}</dt>
          <dd>{date(p.modified)}</dd>
          {p.created && (
            <>
              <dt>{t('ex.created')}</dt>
              <dd>{date(p.created)}</dd>
            </>
          )}
          {p.mode && (
            <>
              <dt>{t('ex.permissions')}</dt>
              <dd className="mono">
                {p.mode} (uid {p.uid}, gid {p.gid})
              </dd>
            </>
          )}
          {p.destination && (
            <>
              <dt>LocalSend</dt>
              <dd>{t('ex.isDestination', { alias: p.destination.alias })}</dd>
            </>
          )}
          {p.received && (
            <>
              <dt>{t('media.received')}</dt>
              <dd>{t('ex.receivedFrom', { sender: p.received.sender ?? '?', date: date(p.received.received_at) })}</dd>
              {p.received.sha256 && (
                <>
                  <dt>SHA-256</dt>
                  <dd className="mono small-text">{p.received.sha256}</dd>
                </>
              )}
            </>
          )}
          {p.media &&
            Object.entries(p.media).map(([k, v]) => (
              <span key={k} className="contents">
                <dt>{k === 'taken_at' ? t('media.taken') : k}</dt>
                <dd>{k === 'gps' ? `${(v as any).lat}, ${(v as any).lon}` : k === 'taken_at' ? date(v as string) : String(v)}</dd>
              </span>
            ))}
        </dl>
      )}
    </Modal>
  )
}
