import { useEffect, useState } from 'react'
import { AlertTriangle, CheckCircle2, Download, ExternalLink, PackageCheck, RefreshCcw, ShieldCheck } from 'lucide-react'
import { get, on, post } from '../api'
import { t } from '../i18n'
import { bytes, date, pct } from '../format'
import { Badge, Card, CopyText, ErrorBox, Loading, Progress, Spinner, toast, toastError } from '../components/ui'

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
      <div className="grid-2">
        <Card title={t('up.installed')}>
          <div className="big-version">{info.installed}</div>
          <div className="kv-grid">
            <span>{t('up.arch')}</span>
            <span>
              {info.arch} {info.platform && `(${info.platform})`}
            </span>
            <span>{t('up.dsm')}</span>
            <span>{info.dsm_version || '—'}</span>
            <span>{t('set.repo')}</span>
            <span className="mono small-text">{info.repo || '—'}</span>
            <span>{t('up.channel')}</span>
            <span>{t('channel.' + info.channel)}</span>
            <span>{t('up.mode')}</span>
            <span>{t('mode.' + info.mode)}</span>
            <span>{t('up.lastCheck')}</span>
            <span>{date(st.last_check)}</span>
          </div>
          <div className="row-actions">
            <button className="primary" disabled={!!busy || !info.repo} onClick={() => act('check')}>
              {busy === 'check' ? <Spinner /> : <RefreshCcw size={16} />} {t('up.check')}
            </button>
          </div>
          {st.error && <ErrorBox error={st.error} />}
        </Card>

        <Card title={t('up.latest')}>
          {!a && st.up_to_date && (
            <div className="status-line">
              <CheckCircle2 className="ok-icon" size={20} /> {t('up.upToDate')}
            </div>
          )}
          {!a && !st.up_to_date && <p className="muted">—</p>}
          {a && (
            <>
              <div className="big-version">
                {a.version} {a.channel !== 'stable' && <Badge kind="warn">{t('channel.beta')}</Badge>}
              </div>
              <div className="kv-grid">
                <span>{t('up.published')}</span>
                <span>{date(a.published_at)}</span>
                {a.package && (
                  <>
                    <span>{t('up.size')}</span>
                    <span>{bytes(a.package.size)}</span>
                    <span>SPK</span>
                    <span className="mono small-text">{a.package.file}</span>
                  </>
                )}
                <span>{t('up.compat')}</span>
                <span>{a.compatible ? <Badge kind="ok">{t('up.compatible')}</Badge> : <Badge kind="err">{a.incompatibility}</Badge>}</span>
              </div>
              {dl && <Progress value={pct(dl.done, dl.total)} label={t('up.download')} />}
              <div className="row-actions wrap">
                {a.compatible && (!staged || staged.version !== a.version) && (
                  <button className="primary" disabled={!!busy} onClick={() => act('download')}>
                    {busy === 'download' ? <Spinner /> : <Download size={16} />} {t('up.download')}
                  </button>
                )}
                {staged && staged.version === a.version && (
                  <button className="primary" disabled={!!busy} onClick={() => act('install')}>
                    {busy === 'install' ? <Spinner /> : <PackageCheck size={16} />} {t('up.install')}
                  </button>
                )}
                {staged && (
                  <a className="button" href="/api/updates/package">
                    <Download size={16} /> {t('up.spk')}
                  </a>
                )}
                <a className="button ghost" href={a.release_url} target="_blank" rel="noopener noreferrer">
                  <ExternalLink size={16} /> {t('up.github')}
                </a>
              </div>
              {staged && staged.version === a.version && (
                <div className="status-line small-text">
                  <ShieldCheck className="ok-icon" size={16} /> {t('up.verified')}
                </div>
              )}
            </>
          )}
        </Card>
      </div>

      {(result || st.result || info.maintenance) && (
        <Card title={t('up.howto')}>
          {(result?.message || st.result) && <div className="alert alert-info">{result?.message ?? st.result}</div>}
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
            <button className="small" onClick={() => post('/updates/cancel-maintenance').then(load).catch(toastError)}>
              {t('up.resumeTransfers')}
            </button>
          )}
        </Card>
      )}

      {a?.notes && (
        <Card title={t('up.notes')}>
          <pre className="notes">{a.notes}</pre>
        </Card>
      )}
    </div>
  )
}
