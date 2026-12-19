import { useEffect, useRef, useState } from 'react'
import { Download, Save, Upload } from 'lucide-react'
import { get, post, put, saveBlob, setCsrf } from '../api'
import { setLang, t, Lang } from '../i18n'
import { bytes, date } from '../format'
import { CodeInput, isCode } from '../components/CodeInput'
import { Card, confirmDialog, ErrorBox, Loading, Spinner, Switch, toast, toastError, useData } from '../components/ui'

type S = Record<string, any>
const MB = 1024 * 1024

export default function Settings({ onThemeChange }: { onThemeChange: (t: string) => void }) {
  const { data, error, reload } = useData<{ settings: S; detected_volumes: { path: string }[]; effective_roots: string[]; defaults: S }>('/settings')
  const [s, setS] = useState<S | null>(null)
  const [roots, setRoots] = useState('')
  const [token, setToken] = useState('')
  const [clearToken, setClearToken] = useState(false)
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    if (data) {
      setS(data.settings)
      setRoots((data.settings.allowed_roots ?? []).join('\n'))
    }
  }, [data])

  if (error) return <ErrorBox error={error} onRetry={reload} />
  if (!data || !s) return <Loading />
  const set = (k: string, v: any) => setS({ ...s, [k]: v })

  const save = async () => {
    setBusy(true)
    try {
      const body: S = { ...s, allowed_roots: roots.split('\n').map((x) => x.trim()).filter(Boolean), github_token: token, clear_github_token: clearToken }
      delete body.github_token_set
      const r = await put('/settings', body)
      setLang(s.language as Lang)
      onThemeChange(s.theme)
      toast(t('c.saved'))
      setToken('')
      setClearToken(false)
      if (r.web_restarting) {
        toast(t('set.restartWeb'), 'info')
        const proto = s.web_https ? 'https:' : 'http:'
        setTimeout(() => (window.location.href = `${proto}//${window.location.hostname}:${s.web_port}/`), 2500)
      } else reload()
    } catch (e) {
      toastError(e)
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="stack settings">
      <Card title={t('set.general')}>
        <div className="form-grid">
          <label className="field">
            <span>{t('set.deviceName')}</span>
            <input value={s.device_name} maxLength={48} onChange={(e) => set('device_name', e.target.value)} />
          </label>
          <label className="field">
            <span>{t('set.language')}</span>
            <select value={s.language} onChange={(e) => set('language', e.target.value)}>
              <option value="fr">Français</option>
              <option value="en">English</option>
            </select>
          </label>
          <label className="field">
            <span>{t('set.theme')}</span>
            <select value={s.theme} onChange={(e) => set('theme', e.target.value)}>
              <option value="light">{t('theme.light')}</option>
              <option value="dark">{t('theme.dark')}</option>
              <option value="auto">{t('theme.auto')}</option>
            </select>
          </label>
        </div>
      </Card>

      <Card title={t('set.network')}>
        <div className="form-grid">
          <label className="field">
            <span>{t('set.webPort')}</span>
            <input type="number" min={1024} max={65535} value={s.web_port} onChange={(e) => set('web_port', Number(e.target.value))} />
          </label>
          <div className="field">
            <Switch checked={s.web_https} onChange={(v) => set('web_https', v)} label={t('set.webHttps')} />
          </div>
          <label className="field">
            <span>{t('set.multicast')}</span>
            <input value={s.multicast_group} onChange={(e) => set('multicast_group', e.target.value)} placeholder={data.defaults.multicast_group} />
          </label>
          <label className="field">
            <span>{t('set.discoveryPort')}</span>
            <input type="number" min={1024} max={65535} value={s.discovery_port} onChange={(e) => set('discovery_port', Number(e.target.value))} />
          </label>
          <label className="field">
            <span>{t('set.protocol')}</span>
            <select value={s.protocol} onChange={(e) => set('protocol', e.target.value)}>
              <option value="https">HTTPS</option>
              <option value="http">HTTP</option>
            </select>
            <small className="muted">{t('set.protocol.help')}</small>
          </label>
          <label className="field">
            <span>{t('set.announce')}</span>
            <input type="number" min={0} value={s.announce_interval_secs} onChange={(e) => set('announce_interval_secs', Number(e.target.value))} />
          </label>
        </div>
      </Card>

      <Card title={t('set.reception')}>
        <div className="form-grid">
          <label className="field">
            <span>{t('set.concurrent')}</span>
            <input type="number" min={1} max={32} value={s.max_concurrent_transfers} onChange={(e) => set('max_concurrent_transfers', Number(e.target.value))} />
          </label>
          <label className="field">
            <span>{t('set.maxFile')}</span>
            <input type="number" min={0} value={Math.round(s.max_file_size / MB)} onChange={(e) => set('max_file_size', Math.max(0, Number(e.target.value)) * MB)} />
          </label>
          <label className="field">
            <span>{t('set.duplicates')}</span>
            <select value={s.duplicate_strategy} onChange={(e) => set('duplicate_strategy', e.target.value)}>
              {['rename', 'skip_identical', 'ask', 'overwrite'].map((x) => (
                <option key={x} value={x}>
                  {t('dup.' + x)}
                </option>
              ))}
            </select>
          </label>
          <label className="field">
            <span>{t('set.pendingTimeout')}</span>
            <input type="number" min={30} max={3600} value={s.pending_timeout_secs} onChange={(e) => set('pending_timeout_secs', Number(e.target.value))} />
          </label>
          <div className="field full">
            <Switch checked={s.convert_heic} onChange={(v) => set('convert_heic', v)} label={t('set.heic')} />
            <small className="muted">{t('set.heic.help')}</small>
          </div>
          {s.convert_heic && (
            <div className="field full">
              <Switch checked={s.heic_keep_original} onChange={(v) => set('heic_keep_original', v)} label={t('set.heicKeep')} />
            </div>
          )}
        </div>
      </Card>

      <Card title={t('set.storage')}>
        <div className="form-grid">
          <label className="field full">
            <span>{t('set.roots')}</span>
            <textarea rows={4} value={roots} placeholder={data.detected_volumes.map((v) => v.path).join('\n')} onChange={(e) => setRoots(e.target.value)} spellCheck={false} />
            <small className="muted">{t('set.roots.help')}</small>
          </label>
          <label className="field">
            <span>{t('set.thumbCache')}</span>
            <input type="number" min={16} value={s.thumb_cache_mb} onChange={(e) => set('thumb_cache_mb', Number(e.target.value))} />
          </label>
          <label className="field">
            <span>{t('set.thumbWorkers')}</span>
            <input type="number" min={1} max={4} value={s.thumb_workers} onChange={(e) => set('thumb_workers', Number(e.target.value))} />
          </label>
          <div className="field">
            <button className="small" onClick={() => post('/thumbs/clear').then(() => toast(t('c.saved'))).catch(toastError)}>
              {t('set.clearThumbs')}
            </button>
          </div>
        </div>
      </Card>

      <Card title={t('set.retention')}>
        <div className="form-grid">
          <label className="field">
            <span>{t('set.history')}</span>
            <input type="number" min={1} value={s.history_days} onChange={(e) => set('history_days', Number(e.target.value))} />
          </label>
          <label className="field">
            <span>{t('set.logs')}</span>
            <input type="number" min={1} value={s.log_days} onChange={(e) => set('log_days', Number(e.target.value))} />
          </label>
        </div>
      </Card>

      <Card title={t('set.updates')}>
        <div className="form-grid">
          <label className="field">
            <span>{t('set.repo')}</span>
            <input value={s.update_repo} placeholder={data.defaults.repo || 'owner/LocalSendNAS'} onChange={(e) => set('update_repo', e.target.value)} spellCheck={false} />
          </label>
          <label className="field">
            <span>{t('set.token')}</span>
            <input type="password" value={token} autoComplete="off" disabled={clearToken} onChange={(e) => setToken(e.target.value)} />
            {s.github_token_set && <small className="muted">{t('set.token.set')}</small>}
            {s.github_token_set && <Switch checked={clearToken} onChange={setClearToken} label={t('set.token.clear')} />}
          </label>
          <label className="field">
            <span>{t('set.channel')}</span>
            <select value={s.update_channel} onChange={(e) => set('update_channel', e.target.value)}>
              <option value="stable">{t('channel.stable')}</option>
              <option value="beta">{t('channel.beta')}</option>
            </select>
          </label>
          <label className="field">
            <span>{t('set.mode')}</span>
            <select value={s.update_mode} onChange={(e) => set('update_mode', e.target.value)}>
              <option value="manual">{t('mode.manual')}</option>
              <option value="notify">{t('mode.notify')}</option>
              <option value="auto">{t('mode.auto')}</option>
            </select>
          </label>
          <label className="field">
            <span>{t('set.frequency')}</span>
            <input type="number" min={1} value={s.update_check_hours} onChange={(e) => set('update_check_hours', Number(e.target.value))} />
          </label>
          <div className="field">
            <Switch checked={s.allow_downgrade} onChange={(v) => set('allow_downgrade', v)} label={t('set.downgrade')} />
          </div>
        </div>
      </Card>

      <Card title={t('set.security')}>
        <div className="form-grid">
          <label className="field">
            <span>{t('set.session')}</span>
            <input type="number" min={1} value={s.session_hours} onChange={(e) => set('session_hours', Number(e.target.value))} />
          </label>
        </div>
        <CodeForm />
      </Card>

      <div className="sticky-save">
        <button className="primary" disabled={busy} onClick={save}>
          {busy ? <Spinner /> : <Save size={16} />} {t('c.save')}
        </button>
      </div>

      <BackupCard />
    </div>
  )
}

function CodeForm() {
  const [cur, setCur] = useState('')
  const [nw, setNw] = useState('')
  const [nw2, setNw2] = useState('')
  const submit = async () => {
    try {
      await post('/auth/code', { current: cur, new: nw })
      toast(t('set.codeChanged'))
      setCsrf(null)
      setTimeout(() => window.location.reload(), 1200)
    } catch (e) {
      toastError(e)
    }
  }
  return (
    <div className="form-grid">
      <h4 className="full">{t('set.code')}</h4>
      <CodeInput label={t('set.currentCode')} value={cur} onChange={setCur} />
      <CodeInput label={t('login.newCode')} value={nw} onChange={setNw} isNew />
      <CodeInput label={t('login.code2')} value={nw2} onChange={setNw2} isNew error={isCode(nw2) && nw !== nw2 ? t('login.codeMismatch') : null} />
      <div className="field">
        <button disabled={!isCode(cur) || !isCode(nw) || nw !== nw2} onClick={submit}>
          {t('set.code')}
        </button>
      </div>
    </div>
  )
}

function BackupCard() {
  const [ids, setIds] = useState(false)
  const { data: backups, reload } = useData<{ name: string; size: number; created: string }[]>('/backups')
  const file = useRef<HTMLInputElement>(null)
  const exportCfg = async () => {
    try {
      const r = await get('/settings/export' + (ids ? '?identities=true' : ''))
      saveBlob(new Blob([JSON.stringify(r, null, 2)], { type: 'application/json' }), `localsendnas-config-${new Date().toISOString().slice(0, 10)}.json`)
    } catch (e) {
      toastError(e)
    }
  }
  const importCfg = async (f: File) => {
    if (!(await confirmDialog(t('set.import'), t('set.importConfirm'), { danger: true }))) return
    try {
      const json = JSON.parse(await f.text())
      const r = await post('/settings/import', json)
      toast(`${t('c.saved')} (${r.destinations})`)
      setTimeout(() => window.location.reload(), 1000)
    } catch (e) {
      toastError(e)
    }
  }
  return (
    <Card title={t('set.backup')}>
      <div className="row-actions wrap">
        <button onClick={exportCfg}>
          <Download size={16} /> {t('set.export')}
        </button>
        <button onClick={() => file.current?.click()}>
          <Upload size={16} /> {t('set.import')}
        </button>
        <input ref={file} type="file" accept="application/json" hidden onChange={(e) => e.target.files?.[0] && importCfg(e.target.files[0])} />
      </div>
      <Switch checked={ids} onChange={setIds} label={t('set.exportIds')} />
      <h4>{t('set.backups')}</h4>
      <ul className="file-list">
        {backups?.map((b) => (
          <li key={b.name}>
            <span className="mono small-text">{b.name}</span>
            <span className="muted">{bytes(b.size)}</span>
            <span className="muted">{date(b.created)}</span>
          </li>
        ))}
      </ul>
      <div className="row-actions">
        <button className="small" onClick={() => post('/backups').then(() => { toast(t('c.saved')); reload() }).catch(toastError)}>
          {t('set.backupNow')}
        </button>
      </div>
      <p className="muted small-text">{t('set.restoreHelp')}</p>
    </Card>
  )
}
