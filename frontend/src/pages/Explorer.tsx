import { DragEvent, MouseEvent, useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  ArrowDownAZ,
  CheckCheck,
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
  MoreHorizontal,
  MoreVertical,
  Pencil,
  Plus,
  Radio,
  SlidersHorizontal,
  RadioTower,
  Search,
  Trash2,
  Upload,
  X,
} from 'lucide-react'
import { get, on, post, q, uploadFile } from '../api'
import { t } from '../i18n'
import { bytes, date, locale, pct } from '../format'
import { navigate, useRoute } from '../router'
import { useCompact } from '../hooks'
import { deletePaths, downloadPaths as download } from '../components/fileActions'
import { ActionMenu, Badge, Empty, ErrorBox, FolderPicker, Loading, Modal, PageActions, Progress, PromptModal, Spinner, toast, toastError } from '../components/ui'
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
  const compact = useCompact()
  const [roots, setRoots] = useState<Root[] | null>(null)
  const [path, setPathOnly] = useState<string | null>(route.params.get('path'))
  // Each folder is a step of the browser history: the back gesture goes back to the previous one.
  const setPath = (p: string) => navigate('explorer', { path: p })
  const [listing, setListing] = useState<Listing | null>(null)
  const [items, setItems] = useState<Entry[]>([])
  const [error, setError] = useState<string | null>(null)
  const [loading, setLoading] = useState(false)
  const [view, setView] = useState<'list' | 'grid'>((localStorage.getItem('lsn_view') as 'list') || 'list')
  const [sort, setSort] = useState('name')
  const [order, setOrder] = useState<'asc' | 'desc'>('asc')
  const [kind, setKind] = useState('all')
  const [selected, setSelected] = useState<Set<string>>(new Set())
  const [selecting, setSelecting] = useState(false)
  const [display, setDisplay] = useState(false)
  const [addMenu, setAddMenu] = useState<{ x: number; y: number } | null>(null)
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
  const [showTree, setShowTree] = useState(true)
  const fileInput = useRef<HTMLInputElement>(null)

  useEffect(() => {
    get<Root[]>('/fs/roots')
      .then((r) => {
        setRoots(r)
      })
      .catch((e) => setError(e.message))
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  useEffect(() => {
    const p = route.params.get('path') || roots?.[0]?.path
    if (p && p !== path) {
      setPathOnly(p)
      setItems([])
      setListing(null)
      window.scrollTo(0, 0)
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [route, roots])

  const clearSel = () => {
    setSelected(new Set())
    setSelecting(false)
  }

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
    clearSel()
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
    // Phone layout: a tap opens, or ticks once "Select" has been pressed.
    if (compact) return selecting ? toggleSel(e) : open(e)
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
    if (await deletePaths(paths)) clearSel()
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
    if (!compact && e && !selected.has(e.path)) setSelected(new Set([e.path]))
    setMenu({ x: ev.clientX, y: ev.clientY, entry: e })
  }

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

  // Keep the current folder visible at the end of a long path.
  const crumbBar = useRef<HTMLElement>(null)
  useEffect(() => {
    if (crumbBar.current) crumbBar.current.scrollLeft = crumbBar.current.scrollWidth
  }, [crumbs])

  if (error && !listing) return <ErrorBox error={error} onRetry={() => load(false)} />
  if (!roots) return <Loading />
  if (roots.length === 0) return <Empty icon={<HardDrive size={40} />}>{t('ex.noRoots')}</Empty>

  const menuEntry = menu?.entry
  // The menu acts on the whole selection when opened on one of the selected items.
  const menuSel = !menuEntry ? [] : selected.has(menuEntry.path) && sel.length > 1 ? sel : [menuEntry]
  const multi = menuSel.length > 1
  const kindOptions = ['all', 'folder', 'image', 'video', 'audio', 'document', 'archive', 'other'].map((k) => (
    <option key={k} value={k}>
      {k === 'all' ? t('c.all.types') : t('type.' + k)}
    </option>
  ))
  const sortOptions = ['name', 'date', 'size', 'type'].map((k) => (
    <option key={k} value={k}>
      {t('c.' + k)}
    </option>
  ))
  const choose = (v: 'list' | 'grid') => {
    setView(v)
    localStorage.setItem('lsn_view', v)
  }
  const viewSeg = (
    <div className="seg">
      <button className={view === 'list' ? 'on' : ''} aria-pressed={view === 'list'} onClick={() => choose('list')} title={t('ex.list')}>
        <List size={18} /> <span className="narrow-only">{t('ex.list')}</span>
      </button>
      <button className={view === 'grid' ? 'on' : ''} aria-pressed={view === 'grid'} onClick={() => choose('grid')} title={t('ex.grid')}>
        <LayoutGrid size={18} /> <span className="narrow-only">{t('ex.grid')}</span>
      </button>
    </div>
  )
  const create = [
    { icon: <Upload />, label: t('ex.upload'), run: () => fileInput.current?.click() },
    { icon: <FolderPlus />, label: t('ex.newFolder'), run: () => setModal({ type: 'mkdir' }) },
    listing?.destination
      ? { icon: <RadioTower />, label: t('ex.editLs'), run: () => void openDest(path!, listing.destination!.id) }
      : { icon: <RadioTower />, label: t('ex.enableLs'), accent: true, run: () => void openDest(path!) },
  ]
  const runningJobs = Object.values(jobs)

  return (
    <div className={`explorer ${showTree && !compact ? 'with-tree' : ''}`} onDragOver={(e) => { if (!e.dataTransfer.types.includes('application/x-lsn-paths')) { e.preventDefault(); setDragOver(true) } }} onDragLeave={(e) => e.currentTarget === e.target && setDragOver(false)} onDrop={onDrop}>
      <PageActions>
        {!selecting && (
          <button onClick={(e) => setAddMenu({ x: e.clientX - 150, y: e.clientY + 18 })} aria-label={t('ex.add')}>
            <Plus size={24} />
            <span className="wide-only">{t('ex.add')}</span>
          </button>
        )}
        <button className="narrow-only" onClick={() => (selecting ? clearSel() : setSelecting(true))}>
          {selecting ? t('c.done') : t('c.selectMode')}
        </button>
      </PageActions>
      <input ref={fileInput} type="file" multiple hidden onChange={(e) => { uploadFiles(Array.from(e.target.files ?? []).map((f) => ({ file: f, rel: f.name }))); e.target.value = '' }} />
      {showTree && !compact && (
        <aside className="tree">
          {roots.map((r) => (
            <TreeNode key={r.path} name={r.name} path={r.path} current={path ?? ''} onSelect={setPath} root total={r.total} available={r.available} />
          ))}
        </aside>
      )}
      <section className="explorer-main" onContextMenu={(e) => contextMenu(e, null)}>
        <div className="explorer-bar">
          <button className="icon-btn" onClick={() => (compact ? setDisplay(true) : setShowTree(!showTree))} aria-label={t('ex.roots')}>
            <HardDrive size={20} />
          </button>
          <nav className="crumbs" ref={crumbBar}>
            {crumbs.map((c, i) => (
              <span key={c.path}>
                {i > 0 && <ChevronRight size={14} />}
                <button className="link" onClick={() => setPath(c.path)} onDragOver={(e) => e.preventDefault()} onDrop={(e) => dropOnFolder(e, { ...c, is_dir: true } as Entry)}>
                  {c.name}
                </button>
              </span>
            ))}
          </nav>
          {listing?.destination && !compact && (
            <Badge kind={listing.destination.enabled ? 'ok' : 'neutral'}>
              <Radio size={12} /> {listing.destination.alias}
            </Badge>
          )}
        </div>
        <div className="explorer-tools">
          <div className="search-box">
            <Search size={16} />
            <input type="search" enterKeyHint="search" value={search} placeholder={t('ex.searchHere')} aria-label={t('ex.searchHere')} onChange={(e) => setSearch(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && doSearch()} />
            {(results || search) && (
              <button className="icon-btn" aria-label={t('c.close')} onClick={() => { setResults(null); setSearch('') }}>
                <X size={18} />
              </button>
            )}
          </div>
          <button className="icon-btn narrow-only" onClick={() => setDisplay(true)} aria-label={t('ex.display')}>
            <SlidersHorizontal size={20} />
          </button>
          <select className="wide-only" value={kind} onChange={(e) => setKind(e.target.value)} aria-label={t('ex.filter')}>
            {kindOptions}
          </select>
          <select className="wide-only" value={sort} onChange={(e) => setSort(e.target.value)} aria-label={t('ex.sort')}>
            {sortOptions}
          </select>
          <button className="icon-btn wide-only" onClick={() => setOrder(order === 'asc' ? 'desc' : 'asc')} title={t(order === 'asc' ? 'ex.asc' : 'ex.desc')}>
            <ArrowDownAZ size={18} style={{ transform: order === 'desc' ? 'scaleY(-1)' : undefined }} />
          </button>
          <div className="wide-only">{viewSeg}</div>
        </div>
        {listing?.destination && compact && (
          <span className="row-sub">
            <Radio size={14} className={listing.destination.enabled ? 'ok-icon' : ''} style={{ verticalAlign: -2 }} /> {t('ex.isDestination', { alias: listing.destination.alias })}
          </span>
        )}

        {sel.length > 0 && (
          <div className="selection-bar" role="toolbar" aria-label={t('ex.selected', { n: sel.length })}>
            <button onClick={() => download(sel)}>
              <Download size={20} /> {t('c.download')}
            </button>
            <button onClick={() => setModal({ type: 'target', op: 'move', paths: sel.map((e) => e.path) })}>
              <FolderInput size={20} /> {t('ex.move')}
            </button>
            <button onClick={() => setModal({ type: 'target', op: 'copy', paths: sel.map((e) => e.path) })}>
              <Copy size={20} /> {t('ex.copy')}
            </button>
            <button className="is-danger" onClick={() => remove(sel.map((e) => e.path))}>
              <Trash2 size={20} /> {t('c.delete')}
            </button>
            <button onClick={clearSel}>
              <X size={20} /> {t('ex.selected', { n: sel.length })}
            </button>
          </div>
        )}
        {(selecting || sel.length > 0) && (
          <button className="plain" style={{ justifySelf: 'start' }} onClick={() => setSelected(sel.length === shown.length ? new Set() : new Set(shown.map((x) => x.path)))}>
            <CheckCheck size={18} /> {sel.length === shown.length ? t('ex.selectNone') : t('ex.selectAll')}
          </button>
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
                  {t(j.kind === 'delete' ? 'c.delete' : 'ex.' + j.kind)} — {j.current?.split(/[\\/]/).pop()} ({j.done_items}/{j.total_items})
                </span>
                <Progress value={j.total_bytes ? pct(j.done_bytes, j.total_bytes) : pct(j.done_items, j.total_items)} />
                {j.status === 'running' && (
                  <button className="icon-btn" aria-label={t('c.cancel')} onClick={() => post('/fs/jobs/cancel', { id: j.id })}>
                    <X size={18} />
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
        {!loading && listing && shown.length === 0 && <Empty icon={<Folder size={40} />}>{results ? t('c.empty') : t('ex.empty')}</Empty>}
        {error && listing && <ErrorBox error={error} onRetry={() => load(false)} />}

        {view === 'list' && shown.length > 0 && (
          <div className="list">
            {shown.map((e, i) => (
              <div
                key={e.path}
                className={`file-row ${selected.has(e.path) ? 'selected' : ''}`}
                onClick={(ev) => click(ev, e, i)}
                onDoubleClick={() => !compact && open(e)}
                onContextMenu={(ev) => { ev.stopPropagation(); contextMenu(ev, e) }}
                draggable={!compact}
                onDragStart={(ev) => dragStart(ev, e)}
                onDragOver={(ev) => e.is_dir && ev.dataTransfer.types.includes('application/x-lsn-paths') && ev.preventDefault()}
                onDrop={(ev) => dropOnFolder(ev, e)}
              >
                {(selecting || !compact) && <input type="checkbox" checked={selected.has(e.path)} onClick={(ev) => ev.stopPropagation()} onChange={() => toggleSel(e)} aria-label={e.name} />}
                <span className="file-icon">{canThumb(e) ? <Thumb e={e} /> : <KindIcon e={e} size={e.is_dir ? 28 : 24} />}</span>
                <div className="file-text">
                  <button className="name" onClick={(ev) => { if (selecting) return; ev.stopPropagation(); open(e) }}>
                    {e.name}
                  </button>
                  <span className="meta">
                    {e.destination && <RadioTower size={13} className={e.destination.enabled ? 'ok-icon' : ''} aria-label={t('ex.isDestination', { alias: e.destination.alias })} />}
                    <span className="ellipsis">{results ? e.path : compact ? [e.is_dir ? '' : bytes(e.size), date(e.modified)].filter(Boolean).join(' · ') : e.destination?.alias}</span>
                  </span>
                </div>
                <span className="col col-date wide-only">{date(e.modified)}</span>
                <span className="col col-size wide-only">{e.is_dir ? '' : bytes(e.size)}</span>
                {!selecting && (
                  <button className="icon-btn" onClick={(ev) => { ev.stopPropagation(); contextMenu(ev, e) }} aria-label={`${t('c.actions')} : ${e.name}`}>
                    {compact ? <MoreHorizontal size={20} /> : <MoreVertical size={18} />}
                  </button>
                )}
              </div>
            ))}
          </div>
        )}

        {view === 'grid' && shown.length > 0 && (
          <div className="file-grid">
            {shown.map((e, i) => (
              <div
                key={e.path}
                className={`file-tile ${selected.has(e.path) ? 'selected' : ''}`}
                onClick={(ev) => click(ev, e, i)}
                onDoubleClick={() => !compact && open(e)}
                onContextMenu={(ev) => { ev.stopPropagation(); contextMenu(ev, e) }}
                draggable={!compact}
                onDragStart={(ev) => dragStart(ev, e)}
                onDragOver={(ev) => e.is_dir && ev.dataTransfer.types.includes('application/x-lsn-paths') && ev.preventDefault()}
                onDrop={(ev) => dropOnFolder(ev, e)}
              >
                {(selecting || selected.has(e.path)) && <input type="checkbox" className="tile-check" checked={selected.has(e.path)} readOnly tabIndex={-1} aria-hidden="true" />}
                <div className="file-thumb">
                  <Thumb e={e} size="l" />
                  {e.destination && <RadioTower size={18} className="ok-icon" aria-label={t('ex.isDestination', { alias: e.destination.alias })} />}
                </div>
                <button className="name" title={e.name} onClick={(ev) => { if (selecting) return; ev.stopPropagation(); open(e) }}>
                  {e.name}
                </button>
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

      {addMenu && <ActionMenu at={addMenu} onClose={() => setAddMenu(null)} actions={create} />}
      {menu && !menuEntry && <ActionMenu at={menu} onClose={() => setMenu(null)} actions={create} />}
      {menu && menuEntry && (
        <ActionMenu
          at={menu}
          title={multi ? t('ex.selected', { n: menuSel.length }) : menuEntry.name}
          onClose={() => setMenu(null)}
          actions={[
            !multi && { icon: <ChevronRight />, label: t('c.open'), run: () => open(menuEntry) },
            { icon: <Download />, label: menuEntry.is_dir || multi ? t('ex.zip') : t('c.download'), run: () => void download(menuSel) },
            !multi && { icon: <Pencil />, label: t('ex.rename'), run: () => setModal({ type: 'rename', entry: menuEntry }) },
            { icon: <FolderInput />, label: t('ex.move'), run: () => setModal({ type: 'target', op: 'move', paths: menuSel.map((x) => x.path) }) },
            { icon: <Copy />, label: t('ex.copy'), run: () => setModal({ type: 'target', op: 'copy', paths: menuSel.map((x) => x.path) }) },
            !multi && { icon: <Info />, label: t('ex.props'), run: () => setModal({ type: 'props', entry: menuEntry }) },
            ...(menuEntry.is_dir && !multi
              ? [
                  null,
                  menuEntry.destination
                    ? { icon: <RadioTower />, label: t('ex.editLs'), run: () => void openDest(menuEntry.path, menuEntry.destination!.id) }
                    : { icon: <RadioTower />, label: t('ex.enableLs'), accent: true, run: () => void openDest(menuEntry.path) },
                  !!menuEntry.destination?.enabled && { icon: <Radio />, label: t('ex.disableLs'), run: () => void disableDest(menuEntry.destination!.id) },
                ]
              : []),
            null,
            { icon: <Trash2 />, label: t('c.delete'), danger: true, run: () => void remove(menuSel.map((x) => x.path)) },
          ]}
        />
      )}
      {display && (
        <Modal title={t('ex.display')} onClose={() => setDisplay(false)}>
          {roots.length > 1 && (
            <div className="field">
              <span>{t('ex.roots')}</span>
              <div className="album-list" style={{ margin: 0 }}>
                {roots.map((r) => (
                  <button key={r.path} className={`album ${crumbs[0]?.path === r.path ? 'on' : ''}`} onClick={() => { setDisplay(false); setPath(r.path) }}>
                    {r.name}
                  </button>
                ))}
              </div>
            </div>
          )}
          <div className="field">
            <span>{t('ex.view')}</span>
            {viewSeg}
          </div>
          <div className="filters">
            <div className="pair">
              <label className="field">
                <span>{t('ex.sort')}</span>
                <select value={sort} onChange={(e) => setSort(e.target.value)}>
                  {sortOptions}
                </select>
              </label>
              <label className="field">
                <span>{t('ex.order')}</span>
                <select value={order} onChange={(e) => setOrder(e.target.value as 'asc' | 'desc')}>
                  <option value="asc">{t('ex.asc')}</option>
                  <option value="desc">{t('ex.desc')}</option>
                </select>
              </label>
            </div>
          </div>
          <label className="field">
            <span>{t('ex.filter')}</span>
            <select value={kind} onChange={(e) => setKind(e.target.value)}>
              {kindOptions}
            </select>
          </label>
        </Modal>
      )}

      {modal?.type === 'mkdir' && (
        <PromptModal title={t('ex.newFolder')} label={t('c.name')} onClose={() => setModal(null)} onSubmit={async (name) => { await post('/fs/mkdir', { path, name }); load(false) }} />
      )}
      {modal?.type === 'rename' && (
        <PromptModal title={t('ex.rename')} label={t('c.name')} initial={modal.entry.name} onClose={() => setModal(null)} onSubmit={async (v) => { await post('/fs/rename', { path: modal.entry.path, new_name: v }); load(false) }} />
      )}
      {modal?.type === 'target' && <TargetModal op={modal.op} paths={modal.paths} start={path ?? ''} onClose={() => setModal(null)} onDone={clearSel} />}
      {modal?.type === 'props' && <PropsModal entry={modal.entry} onClose={() => setModal(null)} />}
      {modal?.type === 'dest' && <DestinationForm initial={modal.dest} presetPath={modal.path} onClose={() => setModal(null)} onSaved={() => load(false)} />}
      {viewer !== null && media[viewer] && <Viewer items={media.map((m) => ({ path: m.path, name: m.name, kind: m.kind, size: m.size }))} index={viewer} onIndex={setViewer} onClose={() => setViewer(null)} onDeleted={(p) => setItems((l) => l.filter((x) => x.path !== p))} />}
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
                {bytes(p.size)} ({p.size.toLocaleString(locale())})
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
