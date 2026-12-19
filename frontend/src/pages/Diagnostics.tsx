import { useEffect, useRef, useState } from 'react'
import { CheckCircle2, Download, RefreshCcw, XCircle } from 'lucide-react'
import { get } from '../api'
import { t } from '../i18n'
import { bytes, date, duration, pct, shortFp } from '../format'
import { Badge, Card, ErrorBox, Loading, Progress, useData } from '../components/ui'

const Ok = ({ ok }: { ok: boolean }) => (ok ? <CheckCircle2 className="ok-icon" size={16} /> : <XCircle className="err-icon" size={16} />)

export default function Diagnostics() {
  const { data: d, error, reload } = useData<any>('/diagnostics')
  const [logs, setLogs] = useState<string[]>([])
  const logRef = useRef<HTMLPreElement>(null)
  const loadLogs = () =>
    get<{ lines: string[] }>('/diagnostics/logs?lines=400')
      .then((r) => {
        setLogs(r.lines)
        setTimeout(() => logRef.current && (logRef.current.scrollTop = logRef.current.scrollHeight), 50)
      })
      .catch(() => {})
  useEffect(() => {
    loadLogs()
  }, [])

  if (error) return <ErrorBox error={error} onRetry={reload} />
  if (!d) return <Loading />
  const mem = d.memory ?? {}

  return (
    <div className="stack">
      <div className="toolbar">
        <button onClick={() => { reload(); loadLogs() }}>
          <RefreshCcw size={16} /> {t('c.refresh')}
        </button>
        <a className="button primary" href="/api/diagnostics/export">
          <Download size={16} /> {t('diag.export')}
        </a>
        <span className="muted small-text">{t('diag.exportHelp')}</span>
      </div>
      <div className="grid-2">
        <Card title={t('diag.system')}>
          <div className="kv-grid">
            <span>{t('diag.version')}</span>
            <span>
              {d.version} ({d.build_arch})
            </span>
            <span>{t('diag.model')}</span>
            <span>{d.system.model}</span>
            <span>{t('diag.platform')}</span>
            <span>{d.system.platform || '—'}</span>
            <span>{t('diag.arch')}</span>
            <span>{d.system.machine}</span>
            <span>{t('diag.dsm')}</span>
            <span>{d.system.dsm_version || '—'}</span>
            <span>{t('diag.ips')}</span>
            <span>{d.ips.join(', ') || '—'}</span>
            <span>{t('dash.uptime')}</span>
            <span>{duration(d.uptime_secs)}</span>
            <span>{t('diag.load')}</span>
            <span>{d.load ?? '—'}</span>
            <span>{t('diag.ffmpeg')}</span>
            <span>{d.ffmpeg ?? t('diag.notFound')}</span>
            <span>DB</span>
            <span>schema v{d.db_schema}</span>
          </div>
        </Card>
        <Card title={t('diag.memory')}>
          <div className="kv-grid">
            <span>{t('diag.process')}</span>
            <span>{mem.process_rss ? bytes(mem.process_rss) : '—'}</span>
            <span>{t('diag.memory')}</span>
            <span>{mem.total ? `${bytes(mem.total - mem.available)} / ${bytes(mem.total)}` : '—'}</span>
          </div>
          {mem.total > 0 && <Progress value={pct(mem.total - mem.available, mem.total)} />}
          <h4>{t('diag.disk')}</h4>
          {d.volumes.map((v: any) => (
            <div key={v.path} className="volume-row">
              <div className="kv">
                <span>{v.path}</span>
                <span className="muted">
                  {bytes(v.available)} {t('dash.free')} / {bytes(v.total)}
                </span>
              </div>
              <Progress value={pct(v.total - v.available, v.total)} />
            </div>
          ))}
          <div className="kv">
            <span>Cache</span>
            <span className="muted">{bytes(d.thumb_cache_bytes)}</span>
          </div>
        </Card>
      </div>

      <div className="grid-2">
        <Card title={t('diag.ports')}>
          <div className="kv-grid">
            <span>Web</span>
            <span>
              {d.ports.web}/tcp ({d.ports.web_https ? 'HTTPS' : 'HTTP'}) <Ok ok={d.web.running} />
            </span>
            <span>{t('diag.multicast')}</span>
            <span>
              {d.ports.multicast_group}:{d.ports.discovery_udp}/udp <Ok ok={d.multicast.running} />
            </span>
            <span>{t('diag.https')}</span>
            <span>
              {d.ports.destinations.join(', ') || '—'}/tcp ({d.protocol.toUpperCase()})
            </span>
          </div>
        </Card>
        <Card title={t('diag.multicast')}>
          <div className="kv-grid">
            <span>{t('c.status')}</span>
            <span>
              <Ok ok={d.multicast.running} /> {d.multicast.error ?? (d.multicast.interfaces ?? []).join(', ')}
            </span>
            <span>{t('diag.sent')}</span>
            <span>{d.multicast.announcements_sent}</span>
            <span>{t('diag.received')}</span>
            <span>{d.multicast.announcements_received}</span>
            <span>{t('dev.lastSeen')}</span>
            <span>{date(d.multicast.last_announce)}</span>
          </div>
        </Card>
      </div>

      <Card title={t('diag.perms')}>
        <div className="table-wrap">
          <table className="table">
            <thead>
              <tr>
                <th>{t('dest.alias')}</th>
                <th>{t('c.path')}</th>
                <th>{t('c.port')}</th>
                <th className="hide-sm">{t('dest.fingerprint')}</th>
                <th>{t('c.status')}</th>
              </tr>
            </thead>
            <tbody>
              {d.destinations.map((x: any) => (
                <tr key={x.id}>
                  <td>{x.alias}</td>
                  <td>
                    <span className="mono small-text">{x.path}</span>
                    <div className="muted small-text">{x.mode}</div>
                  </td>
                  <td>{x.port}</td>
                  <td className="hide-sm mono small-text" title={x.fingerprint}>
                    {shortFp(x.fingerprint)}
                  </td>
                  <td>
                    <Badge kind={x.writable ? 'ok' : 'err'}>{x.writable ? t('diag.writable') : t('diag.notWritable')}</Badge>{' '}
                    {x.enabled && <Badge kind={x.listening ? 'ok' : 'err'}>{x.listening ? t('dest.listening') : x.error ?? t('dest.stopped')}</Badge>}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </Card>

      <Card title={t('diag.errors')}>
        {d.recent_errors.length === 0 ? (
          <p className="muted">{t('diag.noErrors')}</p>
        ) : (
          <ul className="error-list">
            {d.recent_errors.map((e: any, i: number) => (
              <li key={i}>
                <Badge kind={e.level === 'error' ? 'err' : 'warn'}>{e.level}</Badge>
                <span className="muted small-text">{date(e.time)}</span>
                <span>{e.message}</span>
              </li>
            ))}
          </ul>
        )}
      </Card>

      <Card title={t('diag.logs')}>
        <pre className="logs" ref={logRef}>
          {logs.join('\n')}
        </pre>
      </Card>
    </div>
  )
}
