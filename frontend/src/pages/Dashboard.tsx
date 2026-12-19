import { useEffect, useMemo, useState } from 'react'
import { AlertTriangle, HardDriveDownload, Radio, RefreshCcw, Timer } from 'lucide-react'
import { get, q } from '../api'
import { files, t } from '../i18n'
import { bytes, duration, locale, pct, speed } from '../format'
import { navigate } from '../router'
import { useLive } from '../hooks'
import { Badge, ErrorBox, Loading, Progress, Row, useData } from '../components/ui'
import { BarChart, BarList } from '../components/BarChart'
import { Ring } from '../components/Ring'
import { TransferRow } from '../components/TransferRow'
import { Viewer, ViewItem } from '../components/Viewer'

type Dash = {
  service: { running: boolean; uptime_secs: number; maintenance: boolean }
  version: string
  destinations_total: number
  destinations_active: number
  transfers_active: number
  transfers_pending: number
  speed: number
  files_received: number
  bytes_received: number
  volumes: { path: string; name: string; total: number; available: number }[]
  recent: { id: string; destination_alias: string; sender_alias: string; status: string; file_count: number; total_size: number; created_at: string; error?: string }[]
  discovery: { running: boolean; error?: string; interfaces: string[]; last_announce?: string }
  problems: string[]
  update: { available?: string; last_check?: string }
}


type Photo = ViewItem & { id: number; mime: string; exists: boolean }

export default function Dashboard() {
  const { data, error, reload } = useData<Dash>('/dashboard')
  const { data: dests } = useData<{ id: string; alias: string; enabled: boolean }[]>('/destinations')
  const [photos, setPhotos] = useState<Photo[]>([])
  const [viewer, setViewer] = useState<number | null>(null)

  const loadPhotos = () =>
    get<{ items: Photo[] }>('/media' + q({ limit: 12 }))
      .then((r) => setPhotos(r.items.filter((i) => i.exists)))
      .catch(() => {})
  const live = useLive(() => {
    reload()
    loadPhotos()
  })
  useEffect(() => {
    loadPhotos()
    const iv = setInterval(reload, 30000)
    return () => clearInterval(iv)
  }, [reload])

  if (error && !data) return <ErrorBox error={error} onRetry={reload} />
  if (!data) return <Loading />

  const total = live.active.reduce((a, s) => a + s.total_size, 0)
  const done = live.active.reduce((a, s) => a + s.received_bytes, 0)
  const receiving = live.active.length > 0
  const on = (dests ?? []).filter((d) => d.enabled)

  return (
    <div className="stack">
      <section className="hero" aria-live="polite">
        <Ring progress={receiving ? (total ? done / total : 0) : null} off={!receiving && (data.service.maintenance || data.destinations_active === 0)} />
        <div>
          {receiving ? (
            <>
              <h2>{t('home.receiving')}</h2>
              <p>
                <strong>{pct(done, total)} %</strong> · {files(live.active.reduce((a, s) => a + s.file_count, 0))} · {speed(live.active.reduce((a, s) => a + s.speed, 0))}
              </p>
            </>
          ) : data.service.maintenance ? (
            <h2>{t('home.paused')}</h2>
          ) : data.destinations_active === 0 ? (
            <>
              <h2>{t('home.none')}</h2>
              <p>{t('home.none.sub')}</p>
            </>
          ) : (
            <>
              <h2>{t('home.ready')}</h2>
              {on.length === 1 ? (
                <p>
                  {t('home.ready.one')} <strong>{on[0].alias}</strong>
                </p>
              ) : (
                <p>{t('home.ready.many', { n: data.destinations_active })}</p>
              )}
            </>
          )}
        </div>
        {data.destinations_active === 0 && !receiving && (
          <button className="primary" onClick={() => navigate('destinations')}>
            {t('nav.destinations')}
          </button>
        )}
      </section>

      {data.problems.length > 0 && (
        <div className="alert alert-warn">
          <AlertTriangle size={20} />
          <div>
            <strong>{t('dash.problems')}</strong>
            <ul>
              {data.problems.map((p) => (
                <li key={p}>{p}</li>
              ))}
            </ul>
          </div>
        </div>
      )}
      {data.update.available && (
        <div className="list">
          <Row href="#/updates" tone="info" icon={<RefreshCcw size={18} />} title={t('dash.updateAvail', { v: data.update.available })} />
        </div>
      )}

      {photos.length > 0 && (
        <section className="group">
          <div className="group-head">
            <h3>{t('home.photos')}</h3>
            <a className="button plain" href="#/media">
              {t('c.seeAll')}
            </a>
          </div>
          <div className="strip">
            {photos.map((p, i) => (
              <button key={p.id} className="media-tile" onClick={() => setViewer(i)} aria-label={p.name}>
                <img src={'/api/fs/thumb' + q({ path: p.path })} alt="" loading="lazy" decoding="async" onError={(e) => (e.target as HTMLImageElement).classList.add('broken')} />
              </button>
            ))}
          </div>
        </section>
      )}

      <div className="columns">
        <section className="group">
          <div className="group-head">
            <h3>{t('dash.recent')}</h3>
            {data.recent.length > 0 && (
              <a className="button plain" href="#/transfers">
                {t('c.seeAll')}
              </a>
            )}
          </div>
          {data.recent.length === 0 ? (
            <div className="card muted">{t('tr.none')}</div>
          ) : (
            <div className="list">
              {data.recent.slice(0, 5).map((r) => (
                <TransferRow key={r.id} r={r} onClick={() => navigate('transfers', { open: r.id })} />
              ))}
            </div>
          )}
        </section>

        <section className="group">
          <div className="group-head">
            <h3>{t('home.state')}</h3>
          </div>
          <dl className="card figures">
            <div>
              <dt>{t('dash.files')}</dt>
              <dd>{data.files_received.toLocaleString(locale())}</dd>
            </div>
            <div>
              <dt>{t('dash.volume')}</dt>
              <dd>{bytes(data.bytes_received)}</dd>
            </div>
          </dl>
          <div className="card">
            {data.volumes.map((v) => (
              <div key={v.path} className="volume-row">
                <div className="kv">
                  <span>{v.name}</span>
                  <span className="muted">
                    {bytes(v.available)} {t('dash.free')}
                  </span>
                </div>
                <Progress value={pct(v.total - v.available, v.total)} label={v.name} />
              </div>
            ))}
          </div>
          <div className="list">
            <Row href="#/destinations" icon={<HardDriveDownload size={18} />} title={t('dash.activeDest')} value={`${data.destinations_active} / ${data.destinations_total}`} />
            <Row icon={<Radio size={18} />} tone={data.discovery.running ? 'ok' : 'err'} title={t('dash.discovery')} value={data.discovery.running ? t('home.active') : data.discovery.error ?? t('dash.discovery.ko')} />
            <Row icon={<Timer size={18} />} title={t('dash.uptime')} value={duration(data.service.uptime_secs)} />
            <Row href="#/updates" icon={<RefreshCcw size={18} />} title={t('dash.version')} value={<>{data.version} {!data.update.available && <Badge kind="ok">{t('dash.upToDate')}</Badge>}</>} />
          </div>
        </section>
      </div>

      <Stats />
      {viewer !== null && photos[viewer] && <Viewer items={photos.map((v) => ({ ...v, kind: v.mime?.startsWith('video/') ? 'video' : 'image' }))} index={viewer} onIndex={setViewer} onClose={() => setViewer(null)} />}
    </div>
  )
}

type StatsResp = {
  bucket: string
  series: { bucket: string; files: number; bytes: number }[]
  by_destination: { destination_id: string; alias: string; files: number; bytes: number }[]
  by_type: { type: string; files: number; bytes: number }[]
  transfers: { total: number; ok: number; failed: number }
}

function Stats() {
  const [period, setPeriod] = useState('week')
  const [dest, setDest] = useState('')
  const [from, setFrom] = useState(new Date(Date.now() - 30 * 86400000).toISOString().slice(0, 10))
  const [to, setTo] = useState(new Date().toISOString().slice(0, 10))
  const [metric, setMetric] = useState<'files' | 'bytes'>('files')
  const { data: dests } = useData<{ id: string; alias: string }[]>('/destinations')
  const path = '/stats' + q({ period, destination: dest, from: period === 'custom' ? from : undefined, to: period === 'custom' ? to : undefined })
  const { data, error } = useData<StatsResp>(path, [path])

  const bars = useMemo(() => {
    if (!data) return []
    // Fill empty buckets so the time axis is continuous.
    const map = new Map(data.series.map((s) => [s.bucket, s]))
    const out: { label: string; files: number; bytes: number }[] = []
    const end = period === 'custom' ? new Date(to + 'T23:59:59') : new Date()
    const start = period === 'custom' ? new Date(from + 'T00:00:00') : new Date(end.getTime() - ({ day: 1, week: 7, month: 30, year: 365 } as Record<string, number>)[period] * 86400000)
    const d = new Date(start)
    let guard = 0
    while (d <= end && guard++ < 400) {
      let key: string
      let label: string
      if (data.bucket === 'hour') {
        key = d.toISOString().slice(0, 13) + ':00'
        label = d.toISOString().slice(11, 13) + 'h'
        d.setUTCHours(d.getUTCHours() + 1)
      } else if (data.bucket === 'month') {
        key = d.toISOString().slice(0, 7)
        label = d.toLocaleDateString(locale(), { month: 'short' })
        d.setUTCMonth(d.getUTCMonth() + 1, 1)
      } else {
        key = d.toISOString().slice(0, 10)
        label = d.toLocaleDateString(locale(), { day: '2-digit', month: '2-digit' })
        d.setUTCDate(d.getUTCDate() + 1)
      }
      const s = map.get(key)
      out.push({ label, files: s?.files ?? 0, bytes: s?.bytes ?? 0 })
    }
    return out
  }, [data, period, from, to])

  return (
    <section className="group">
      <div className="group-head">
        <h3>{t('dash.stats')}</h3>
      </div>
      <div className="card">
        <div className="seg">
          {['day', 'week', 'month', 'year', 'custom'].map((p) => (
            <button key={p} className={period === p ? 'on' : ''} onClick={() => setPeriod(p)}>
              {t('dash.period.' + p)}
            </button>
          ))}
        </div>
        {period === 'custom' && (
          <div className="filters">
            <div className="pair">
              <label className="field">
                <span>{t('dash.from')}</span>
                <input type="date" value={from} onChange={(e) => setFrom(e.target.value)} />
              </label>
              <label className="field">
                <span>{t('dash.to')}</span>
                <input type="date" value={to} onChange={(e) => setTo(e.target.value)} />
              </label>
            </div>
          </div>
        )}
        <div className="filters">
          <div className="pair">
            <select value={metric} onChange={(e) => setMetric(e.target.value as 'files' | 'bytes')} aria-label={t('dash.stats')}>
              <option value="files">{t('tr.files')}</option>
              <option value="bytes">{t('c.size')}</option>
            </select>
            <select value={dest} onChange={(e) => setDest(e.target.value)} aria-label={t('tr.destination')}>
              <option value="">{t('dash.allDest')}</option>
              {dests?.map((d) => (
                <option key={d.id} value={d.id}>
                  {d.alias}
                </option>
              ))}
            </select>
          </div>
        </div>
      {error && <ErrorBox error={error} />}
      {data && (
        <>
          <p className="muted small-text">
            {t('dash.okTransfers', { n: data.transfers.ok })} · {t('dash.failedTransfers', { n: data.transfers.failed })}
          </p>
          {data.series.length === 0 ? <p className="muted">{t('dash.noData')}</p> : <BarChart data={bars} metric={metric} />}
          {data.series.length > 0 && <div className="columns">
            <div className="group">
              <h4>{t('dash.byDest')}</h4>
              <BarList items={data.by_destination.map((d) => ({ label: d.alias, value: d[metric], sub: `${d.files} · ${bytes(d.bytes)}` }))} />
            </div>
            <div className="group">
              <h4>{t('dash.byType')}</h4>
              <BarList items={data.by_type.map((d) => ({ label: t('type.' + d.type), value: d[metric], sub: `${d.files} · ${bytes(d.bytes)}` }))} />
            </div>
          </div>}
        </>
      )}
      </div>
    </section>
  )
}
