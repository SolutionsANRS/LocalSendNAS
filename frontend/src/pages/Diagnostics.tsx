import { useEffect, useRef, useState } from 'react'
import { CheckCircle2, Download, RefreshCcw, XCircle } from 'lucide-react'
import { get } from '../api'
import { t } from '../i18n'
import { bytes, date, duration, pct, shortFp } from '../format'
import { Badge, ErrorBox, Loading, PageActions, Progress, Row, useData } from '../components/ui'

const Ok = ({ ok }: { ok: boolean }) => (ok ? <CheckCircle2 size={18} aria-label={t('c.yes')} /> : <XCircle size={18} aria-label={t('c.no')} />)

function Group({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="group">
      <div className="group-head">
        <h3>{title}</h3>
      </div>
      <div className="list">{children}</div>
    </section>
  )
}

function Gauge({ label, used, total }: { label: string; used: number; total: number }) {
  return (
    <div className="volume-row">
      <div className="kv">
        <span>{label}</span>
        <span className="muted">
          {bytes(used)} / {bytes(total)}
        </span>
      </div>
      <Progress value={pct(used, total)} label={label} />
    </div>
  )
}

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
      <PageActions>
        <button onClick={() => { reload(); loadLogs() }} aria-label={t('c.refresh')}>
          <RefreshCcw size={20} />
        </button>
      </PageActions>
      <section className="group">
        <a className="button primary" href="/api/diagnostics/export">
          <Download size={20} /> {t('diag.export')}
        </a>
        <p className="note muted small-text">{t('diag.exportHelp')}</p>
      </section>

      {d.recent_errors.length > 0 && (
        <Group title={t('diag.errors')}>
          {d.recent_errors.map((e: any, i: number) => (
            <Row key={i} title={e.message} sub={date(e.time)} value={<Badge kind={e.level === 'error' ? 'err' : 'warn'}>{e.level === 'error' ? t('c.error') : t('diag.warning')}</Badge>} />
          ))}
        </Group>
      )}

      <div className="columns">
        <div className="stack">
          <Group title={t('diag.system')}>
            <Row title={t('diag.model')} value={d.system.model} />
            <Row title={t('diag.dsm')} value={d.system.dsm_version || '—'} />
            <Row title={t('diag.version')} value={`${d.version} (${d.build_arch})`} />
            <Row title={t('diag.platform')} value={[d.system.platform, d.system.machine].filter(Boolean).join(' · ') || '—'} />
            <Row title={t('diag.ips')} value={d.ips.join(', ') || '—'} />
            <Row title={t('dash.uptime')} value={duration(d.uptime_secs)} />
            <Row title={t('diag.load')} value={d.load ?? '—'} />
            <Row title={t('diag.ffmpeg')} value={d.ffmpeg ?? t('diag.notFound')} />
            <Row title={t('diag.db')} value={`v${d.db_schema}`} />
          </Group>
        </div>
        <div className="stack">
          <section className="group">
            <div className="group-head">
              <h3>{t('diag.resources')}</h3>
            </div>
            <div className="card">
              {mem.total > 0 && <Gauge label={t('diag.memory')} used={mem.total - mem.available} total={mem.total} />}
              {d.volumes.map((v: any) => (
                <Gauge key={v.path} label={v.path} used={v.total - v.available} total={v.total} />
              ))}
              <p className="muted small-text">
                {t('diag.process')} : {mem.process_rss ? bytes(mem.process_rss) : '—'} · {t('diag.cache')} : {bytes(d.thumb_cache_bytes)}
              </p>
            </div>
          </section>
          <Group title={t('set.network')}>
            <Row icon={<Ok ok={d.web.running} />} tone={d.web.running ? 'ok' : 'err'} title={t('diag.web')} value={`${d.ports.web}/tcp (${d.ports.web_https ? 'HTTPS' : 'HTTP'})`} />
            <Row
              icon={<Ok ok={d.multicast.running} />}
              tone={d.multicast.running ? 'ok' : 'err'}
              title={t('dash.discovery')}
              sub={d.multicast.error ?? (d.multicast.interfaces ?? []).join(', ')}
              value={`${d.ports.multicast_group}:${d.ports.discovery_udp}/udp`}
            />
            <Row title={t('diag.https')} value={`${d.ports.destinations.join(', ') || '—'}/tcp (${d.protocol.toUpperCase()})`} />
            <Row title={t('diag.sent')} value={d.multicast.announcements_sent} />
            <Row title={t('diag.received')} value={d.multicast.announcements_received} />
            <Row title={t('diag.lastAnnounce')} value={date(d.multicast.last_announce)} />
          </Group>
        </div>
      </div>

      {d.destinations.length > 0 && (
        <Group title={t('nav.destinations')}>
          {d.destinations.map((x: any) => (
            <Row
              key={x.id}
              title={x.alias}
              sub={
                <>
                  {x.path}
                  <br />
                  {[x.mode, `${t('c.port')} ${x.port}`, shortFp(x.fingerprint)].filter(Boolean).join(' · ')}
                  <span className="badges" style={{ marginTop: 6 }}>
                    <Badge kind={x.writable ? 'ok' : 'err'}>{x.writable ? t('diag.writable') : t('diag.notWritable')}</Badge>
                    {x.enabled && <Badge kind={x.listening ? 'ok' : 'err'}>{x.listening ? t('dest.listening') : x.error ?? t('dest.stopped')}</Badge>}
                  </span>
                </>
              }
            />
          ))}
        </Group>
      )}

      <section className="group">
        <div className="group-head">
          <h3>{t('diag.logs')}</h3>
        </div>
        <div className="card">
          <pre className="logs" ref={logRef} tabIndex={0}>
            {logs.join('\n')}
          </pre>
        </div>
      </section>
    </div>
  )
}
