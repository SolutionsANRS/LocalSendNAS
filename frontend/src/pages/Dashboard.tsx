import { useEffect, useMemo, useState } from 'react'
import { AlertTriangle, ArrowDownToLine, CheckCircle2, Files, Gauge, HardDrive, Radio, RefreshCcw, Server, XCircle } from 'lucide-react'
import { get, on, q } from '../api'
import { t } from '../i18n'
import { bytes, date, duration, locale, pct, relative, speed } from '../format'
import { navigate } from '../router'
import { Badge, Card, ErrorBox, Loading, Progress, statusKind, useData } from '../components/ui'
import { BarChart, BarList } from '../components/BarChart'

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

export default function Dashboard() {
  const { data, error, reload } = useData<Dash>('/dashboard')
  const [live, setLive] = useState<{ speed: number; active: number }>({ speed: 0, active: 0 })

  useEffect(() => {
    const offs = [
      on('transfer_update', () => reload()),
      on('transfer_progress', () => {
        get<{ active: { speed: number }[] }>('/transfers/live')
          .then((r) => setLive({ speed: r.active.reduce((a, s) => a + s.speed, 0), active: r.active.length }))
          .catch(() => {})
      }),
    ]
    const iv = setInterval(reload, 30000)
    return () => {
      offs.forEach((o) => o())
      clearInterval(iv)
    }
  }, [reload])

  if (error) return <ErrorBox error={error} onRetry={reload} />
  if (!data) return <Loading />
  const active = live.active || data.transfers_active
  const curSpeed = live.speed || data.speed

  return (
    <div className="stack">
      {data.problems.length > 0 && (
        <div className="alert alert-warn">
          <AlertTriangle size={18} />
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
        <div className="alert alert-info">
          <RefreshCcw size={18} />
          <span>{t('dash.updateAvail', { v: data.update.available })}</span>
          <button className="small" onClick={() => navigate('updates')}>
            {t('nav.updates')}
          </button>
        </div>
      )}
      <div className="tiles">
        <Tile icon={<Server />} label={t('dash.service')} value={data.service.maintenance ? t('maintenance.banner').split(':')[0] : t('dash.running')} sub={`${t('dash.uptime')} ${duration(data.service.uptime_secs)}`} ok={!data.service.maintenance} />
        <Tile icon={<Radio />} label={t('dash.activeDest')} value={`${data.destinations_active} / ${data.destinations_total}`} onClick={() => navigate('destinations')} />
        <Tile icon={<ArrowDownToLine />} label={t('dash.activeTransfers')} value={String(active)} sub={data.transfers_pending ? `${data.transfers_pending} ${t('dash.pending').toLowerCase()}` : undefined} onClick={() => navigate('transfers')} />
        <Tile icon={<Gauge />} label={t('dash.speed')} value={speed(curSpeed)} />
        <Tile icon={<Files />} label={t('dash.files')} value={data.files_received.toLocaleString(locale())} />
        <Tile icon={<HardDrive />} label={t('dash.volume')} value={bytes(data.bytes_received)} />
      </div>

      <div className="grid-2">
        <Card title={t('dash.discovery')}>
          <div className="status-line">
            {data.discovery.running ? <CheckCircle2 className="ok-icon" size={18} /> : <XCircle className="err-icon" size={18} />}
            <span>{data.discovery.running ? t('dash.discovery.ok', { ifaces: data.discovery.interfaces.join(', ') }) : data.discovery.error ?? t('dash.discovery.ko')}</span>
          </div>
          <div className="kv">
            <span>{t('dash.version')}</span>
            <strong>
              {data.version} {data.update.available ? <Badge kind="info">{data.update.available}</Badge> : <Badge kind="ok">{t('dash.upToDate')}</Badge>}
            </strong>
          </div>
        </Card>
        <Card title={t('dash.storage')}>
          {data.volumes.map((v) => (
            <div key={v.path} className="volume-row">
              <div className="kv">
                <span>
                  <HardDrive size={14} /> {v.name}
                </span>
                <span className="muted">
                  {bytes(v.available)} {t('dash.free')} / {bytes(v.total)}
                </span>
              </div>
              <Progress value={pct(v.total - v.available, v.total)} label={v.name} />
            </div>
          ))}
        </Card>
      </div>

      <Stats />

      <Card
        title={t('dash.recent')}
        actions={
          <button className="small ghost" onClick={() => navigate('transfers')}>
            {t('c.more')}
          </button>
        }
      >
        {data.recent.length === 0 ? (
          <p className="muted">{t('tr.none')}</p>
        ) : (
          <div className="table-wrap">
            <table className="table">
              <thead>
                <tr>
                  <th>{t('c.date')}</th>
                  <th>{t('tr.sender')}</th>
                  <th>{t('tr.destination')}</th>
                  <th>{t('tr.files')}</th>
                  <th>{t('c.size')}</th>
                  <th>{t('c.status')}</th>
                </tr>
              </thead>
              <tbody>
                {data.recent.map((r) => (
                  <tr key={r.id}>
                    <td title={date(r.created_at)}>{relative(r.created_at)}</td>
                    <td>{r.sender_alias}</td>
                    <td>{r.destination_alias}</td>
                    <td>{r.file_count}</td>
                    <td>{bytes(r.total_size)}</td>
                    <td>
                      <Badge kind={statusKind(r.status)}>{t('tr.status.' + r.status)}</Badge>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </Card>
    </div>
  )
}

function Tile({ icon, label, value, sub, ok, onClick }: { icon: React.ReactNode; label: string; value: string; sub?: string; ok?: boolean; onClick?: () => void }) {
  return (
    <div className={`tile ${onClick ? 'clickable' : ''}`} onClick={onClick}>
      <div className={`tile-icon ${ok === false ? 'warn' : ''}`}>{icon}</div>
      <div>
        <div className="tile-label">{label}</div>
        <div className="tile-value">{value}</div>
        {sub && <div className="tile-sub muted">{sub}</div>}
      </div>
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
    <Card title={t('dash.stats')}>
      <div className="filters">
        <div className="seg">
          {['day', 'week', 'month', 'year', 'custom'].map((p) => (
            <button key={p} className={period === p ? 'on' : ''} onClick={() => setPeriod(p)}>
              {t('dash.period.' + p)}
            </button>
          ))}
        </div>
        {period === 'custom' && (
          <span className="inline-fields">
            {t('dash.from')} <input type="date" value={from} onChange={(e) => setFrom(e.target.value)} /> {t('dash.to')} <input type="date" value={to} onChange={(e) => setTo(e.target.value)} />
          </span>
        )}
        <select value={dest} onChange={(e) => setDest(e.target.value)}>
          <option value="">{t('dash.allDest')}</option>
          {dests?.map((d) => (
            <option key={d.id} value={d.id}>
              {d.alias}
            </option>
          ))}
        </select>
        <div className="seg">
          <button className={metric === 'files' ? 'on' : ''} onClick={() => setMetric('files')}>
            {t('tr.files')}
          </button>
          <button className={metric === 'bytes' ? 'on' : ''} onClick={() => setMetric('bytes')}>
            {t('c.size')}
          </button>
        </div>
      </div>
      {error && <ErrorBox error={error} />}
      {data && (
        <>
          <div className="muted small-text stats-summary">
            {t('dash.okTransfers', { n: data.transfers.ok })} · {t('dash.failedTransfers', { n: data.transfers.failed })}
          </div>
          {data.series.length === 0 ? <p className="muted">{t('dash.noData')}</p> : <BarChart data={bars} metric={metric} />}
          <div className="grid-2">
            <div>
              <h4>{t('dash.byDest')}</h4>
              <BarList items={data.by_destination.map((d) => ({ label: d.alias, value: d[metric], sub: `${d.files} · ${bytes(d.bytes)}` }))} />
            </div>
            <div>
              <h4>{t('dash.byType')}</h4>
              <BarList items={data.by_type.map((d) => ({ label: t('type.' + d.type), value: d[metric], sub: `${d.files} · ${bytes(d.bytes)}` }))} />
            </div>
          </div>
        </>
      )}
    </Card>
  )
}
