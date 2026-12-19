import { useEffect, useState } from 'react'
import { AlertTriangle, CheckCircle2, Download, ExternalLink, PackageCheck, RefreshCcw, ShieldCheck } from 'lucide-react'
import { get, on, post } from '../api'
import { t } from '../i18n'
import { bytes, date, pct } from '../format'
import { Badge, CopyText, ErrorBox, Loading, Progress, Row, Spinner, toast, toastError } from '../components/ui'

type Pkg = { arch: string; dsm: string; file: string; size: number; sha256: string; os_min_ver: string }
type Status = {
  checking: boolean
  last_check?: string
  error?: string
  available?: { version: string; channel: string; published_at: string; notes: string; release_url: string; package?: Pkg; compatible: boolean; incompatibility?: string }
  up_to_date: boolean
  downloading: boolean
  download_total: number
  download_done: number
  staged?: { version: string; file: string; size: number; sha256: string }
  result?: string
}
type Info = { installed: string; arch: string; platform: string; dsm_version: string; repo: string; channel: string; mode: string; key_embedded: boolean; maintenance: boolean; status: Status }

export default function Updates() {
  const [info, setInfo] = useState<Info | null>(null)
  const [err, setErr] = useState<string | null>(null)
  const [busy, setBusy] = useState<string | null>(null)
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null)
  const [result, setResult] = useState<any>(null)

  const load = () => get<Info>('/updates').then(setInfo).catch((e) => setErr(e.message))
  useEffect(() => {
    load()
    const a = on('update_progress', setProgress)
    const b = on('update', () => load())
    return () => {
      a()
      b()
    }
  }, [])

  const act = async (what: 'check' | 'download' | 'install') => {
    setBusy(what)
    try {
      const r = await post(`/updates/${what}`)
      if (what === 'install') setResult(r)
      if (what === 'check' && r.up_to_date) toast(t('up.upToDate'))
      await load()
    } catch (e) {
      toastError(e)
      await load()
    } finally {
      setBusy(null)
      setProgress(null)
    }
  }

  if (err) return <ErrorBox error={err} onRetry={load} />
  if (!info) return <Loading />
  const st = info.status
  const a = st.available
  const staged = st.staged && a && st.staged.version === a.version ? st.staged : st.staged
  const sourceUrl = `${window.location.protocol}//${window.location.host}/pkgsrc`
  const dl = progress ?? (st.downloading ? { done: st.download_done, total: st.download_total } : null)

  return (
    <div className="stack">
      {!info.key_embedded && (
        <div className="alert alert-warn">
          <AlertTriangle size={18} /> <span>{t('up.noKey')}</span>
        </div>
      )}
      {!info.repo && (
        <div className="alert alert-warn">
          <AlertTriangle size={18} /> <span>{t('up.noRepo')}</span>
        </div>
      )}
      <section className="card">
        {a ? (
          <>
            <div className="big-version">
              {t('up.versionN', { v: a.version })} {a.channel !== 'stable' && <Badge kind="warn">{t('channel.beta')}</Badge>}
            </div>
            <p className="muted">
              {t('up.badge')} · {date(a.published_at)} {a.package && `· ${bytes(a.package.size)}`}
            </p>
            {!a.compatible && <ErrorBox error={a.incompatibility ?? ''} />}
            {dl && <Progress value={pct(dl.done, dl.total)} label={t('up.download')} />}
            {staged && staged.version === a.version && (
              <p className="status-line small-text">
                <ShieldCheck className="ok-icon" size={18} /> {t('up.verified')}
              </p>
            )}
            <div className="actions">
              {a.compatible && (!staged || staged.version !== a.version) && (
                <button className="primary" disabled={!!busy} onClick={() => act('download')}>
                  {busy === 'download' ? <Spinner /> : <Download size={18} />} {t('up.download')}
                </button>
              )}
              {staged && staged.version === a.version && (
                <button className="primary" disabled={!!busy} onClick={() => act('install')}>
                  {busy === 'install' ? <Spinner /> : <PackageCheck size={18} />} {t('up.install')}
                </button>
              )}
              {staged && (
                <a className="button" href="/api/updates/package">
                  <Download size={18} /> {t('up.spk')}
                </a>
              )}
            </div>
          </>
        ) : (
          <div className="status-line">
            {st.up_to_date && <CheckCircle2 className="ok-icon" size={28} />}
            <div>
              <div className="big-version">{t('up.versionN', { v: info.installed })}</div>
              <span className="muted">{st.up_to_date ? t('up.upToDate') : t('up.installed')}</span>
            </div>
          </div>
        )}
        {st.error && <ErrorBox error={st.error} />}
        <div className="actions">
          <button className={a ? '' : 'primary'} disabled={!!busy || !info.repo} onClick={() => act('check')}>
            {busy === 'check' ? <Spinner /> : <RefreshCcw size={18} />} {t('up.check')}
          </button>
        </div>
      </section>

      {(a || info.maintenance) && (
        <section className="group">
          <div className="group-head">
            <h3>{t('up.howto')}</h3>
          </div>
          <div className="card">
          {(result?.message || st.result) && <div className="alert alert-info">
              <span>{result?.message ?? st.result}</span>
            </div>}
          <ol className="howto">
            <li>
              {t('up.howto1')}
              <div className="mono-row">
                <code className="mono">{sourceUrl}</code>
                <CopyText text={sourceUrl} />
              </div>
            </li>
            <li>{t('up.howto2')}</li>
            <li>{t('up.howto3')}</li>
          </ol>
          <p className="muted small-text">
            {t('up.howtoManual')} {t('up.why')}
          </p>
          {info.maintenance && (
            <button onClick={() => post('/updates/cancel-maintenance').then(load).catch(toastError)}>
              {t('up.resumeTransfers')}
            </button>
          )}
          </div>
        </section>
      )}

      {a?.notes && (
        <section className="group">
          <div className="group-head">
            <h3>{t('up.notes')}</h3>
            <a className="button plain" href={a.release_url} target="_blank" rel="noopener noreferrer">
              <ExternalLink size={16} /> GitHub
            </a>
          </div>
          <div className="card">
            <pre className="notes">{a.notes.replace(/^#+\s*/gm, '').replace(/\*\*/g, '').trim()}</pre>
          </div>
        </section>
      )}

      <div className="list">
        {a && <Row title={t('up.installed')} value={info.installed} />}
        <Row title={t('up.lastCheck')} value={date(st.last_check)} />
        <Row href="#/settings?section=updates" title={t('set.updates')} value={t('channel.' + info.channel)} sub={t('mode.' + info.mode)} />
        <Row title={t('up.arch')} value={[info.arch, info.platform].filter(Boolean).join(' · ')} />
        <Row title={t('up.dsm')} value={info.dsm_version || '—'} />
      </div>

    </div>
  )
}
