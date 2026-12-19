import { useEffect, useState } from 'react'
import { Check, HardDrive } from 'lucide-react'
import { get, post, setCsrf } from '../api'
import { setLang, t, useLang } from '../i18n'
import { bytes } from '../format'
import { ErrorBox, Loading, Spinner, Switch } from '../components/ui'

type Info = {
  volumes: { path: string; name: string; total: number; available: number }[]
  default_folder: string
  system: { model: string; dsm_version: string; platform: string; demo: boolean }
  settings: { web_port: number }
}

export default function Setup({ onDone }: { onDone: () => void }) {
  const l = useLang()
  const [info, setInfo] = useState<Info | null>(null)
  const [err, setErr] = useState<string | null>(null)
  const [step, setStep] = useState(0)
  const [busy, setBusy] = useState(false)
  const [f, setF] = useState({
    username: 'admin',
    password: '',
    password2: '',
    device_name: 'NAS',
    destination_alias: '',
    receive_folder: '',
    web_port: 53380,
    auto_accept: true,
    pin: '',
    update_channel: 'stable',
    update_mode: 'notify',
  })
  useEffect(() => {
    get<Info>('/setup/info')
      .then((i) => {
        setInfo(i)
        setF((x) => ({ ...x, receive_folder: i.default_folder, web_port: i.settings.web_port }))
      })
      .catch((e) => setErr(e.message))
  }, [])
  const set = (k: string, v: any) => setF({ ...f, [k]: v })

  if (err) return <div className="auth-page"><ErrorBox error={err} /></div>
  if (!info) return <Loading />

  const steps = [t('setup.step.account'), t('setup.step.nas'), t('setup.step.security'), t('setup.step.updates')]
  const valid = [
    f.username.trim() && f.password.length >= 8 && f.password === f.password2,
    f.device_name.trim() && f.receive_folder.trim(),
    !f.pin || /^[A-Za-z0-9]{1,32}$/.test(f.pin),
    true,
  ]
  const alias = f.destination_alias || `${f.device_name} - LocalSend`

  const finish = async () => {
    setBusy(true)
    setErr(null)
    try {
      const r = await post<{ csrf: string; restart_required: boolean }>('/setup', {
        ...f,
        destination_alias: alias,
        language: l,
        pin: f.pin || null,
      })
      setCsrf(r.csrf)
      if (r.restart_required) {
        window.location.port = String(f.web_port)
        return
      }
      onDone()
    } catch (e: any) {
      setErr(e.message)
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="auth-page">
      <div className="setup-card">
        <div className="setup-head">
          <img src="/logo.svg" alt="" width={48} height={48} />
          <div>
            <h1>{t('setup.title')}</h1>
            <p className="muted">{t('setup.intro')}</p>
          </div>
          <div className="seg">
            <button className={l === 'fr' ? 'on' : ''} onClick={() => setLang('fr')}>FR</button>
            <button className={l === 'en' ? 'on' : ''} onClick={() => setLang('en')}>EN</button>
          </div>
        </div>
        <ol className="stepper">
          {steps.map((s, i) => (
            <li key={s} className={i === step ? 'current' : i < step ? 'done' : ''}>
              <span>{i < step ? <Check size={14} /> : i + 1}</span>
              {s}
            </li>
          ))}
        </ol>

        {step === 0 && (
          <div className="form-grid">
            <label className="field">
              <span>{t('login.username')}</span>
              <input value={f.username} onChange={(e) => set('username', e.target.value)} autoComplete="username" />
            </label>
            <label className="field">
              <span>{t('login.password')}</span>
              <input type="password" value={f.password} onChange={(e) => set('password', e.target.value)} autoComplete="new-password" />
              {f.password && f.password.length < 8 && <small className="err-text">{t('setup.pwshort')}</small>}
            </label>
            <label className="field">
              <span>{t('setup.password2')}</span>
              <input type="password" value={f.password2} onChange={(e) => set('password2', e.target.value)} autoComplete="new-password" />
              {f.password2 && f.password !== f.password2 && <small className="err-text">{t('setup.pwmismatch')}</small>}
            </label>
          </div>
        )}

        {step === 1 && (
          <div className="form-grid">
            <label className="field">
              <span>{t('setup.nasname')}</span>
              <input value={f.device_name} onChange={(e) => set('device_name', e.target.value)} maxLength={48} />
              <small className="muted">{t('setup.nasname.help')}</small>
            </label>
            <label className="field">
              <span>{t('setup.alias')}</span>
              <input value={f.destination_alias} placeholder={`${f.device_name} - LocalSend`} onChange={(e) => set('destination_alias', e.target.value)} maxLength={64} />
            </label>
            <div className="field full">
              <span>{t('setup.volumes')}</span>
              <div className="volume-list">
                {info.volumes.map((v) => (
                  <button key={v.path} className={f.receive_folder.startsWith(v.path) ? 'volume on' : 'volume'} onClick={() => set('receive_folder', v.path.replace(/[\\/]$/, '') + (v.path.includes('\\') ? '\\' : '/') + 'LocalSend')}>
                    <HardDrive size={18} />
                    <strong>{v.name}</strong>
                    <span className="muted small-text">
                      {bytes(v.available)} {t('dash.free')} / {bytes(v.total)}
                    </span>
                  </button>
                ))}
              </div>
            </div>
            <label className="field full">
              <span>{t('setup.folder')}</span>
              <input value={f.receive_folder} onChange={(e) => set('receive_folder', e.target.value)} spellCheck={false} />
              <small className="muted">{t('setup.folder.help')}</small>
            </label>
            <label className="field">
              <span>{t('setup.webport')}</span>
              <input type="number" min={1024} max={65535} value={f.web_port} onChange={(e) => set('web_port', Number(e.target.value))} />
            </label>
          </div>
        )}

        {step === 2 && (
          <div className="form-grid">
            <div className="field full">
              <Switch checked={f.auto_accept} onChange={(v) => set('auto_accept', v)} label={t('setup.autoaccept')} />
              <small className="muted">{t('setup.autoaccept.help')}</small>
            </div>
            <label className="field">
              <span>
                {t('setup.pin')} ({t('c.optional')})
              </span>
              <input value={f.pin} onChange={(e) => set('pin', e.target.value.trim())} maxLength={32} inputMode="numeric" />
              <small className="muted">{t('setup.pin.help')}</small>
            </label>
          </div>
        )}

        {step === 3 && (
          <div className="form-grid">
            <label className="field">
              <span>{t('setup.channel')}</span>
              <select value={f.update_channel} onChange={(e) => set('update_channel', e.target.value)}>
                <option value="stable">{t('channel.stable')}</option>
                <option value="beta">{t('channel.beta')}</option>
              </select>
            </label>
            <label className="field">
              <span>{t('set.mode')}</span>
              <select value={f.update_mode} onChange={(e) => set('update_mode', e.target.value)}>
                <option value="manual">{t('mode.manual')}</option>
                <option value="notify">{t('mode.notify')}</option>
                <option value="auto">{t('mode.auto')}</option>
              </select>
            </label>
            <div className="summary full">
              <div><span className="muted">{t('setup.alias')}</span><strong>{alias}</strong></div>
              <div><span className="muted">{t('setup.folder')}</span><strong>{f.receive_folder}</strong></div>
              <div><span className="muted">{t('setup.autoaccept')}</span><strong>{f.auto_accept ? t('c.yes') : t('c.no')}</strong></div>
              <div><span className="muted">{t('setup.pin')}</span><strong>{f.pin ? '••••' : t('c.none')}</strong></div>
            </div>
          </div>
        )}

        {err && <ErrorBox error={err} />}
        <div className="setup-foot">
          <button disabled={step === 0} onClick={() => setStep(step - 1)}>
            {t('c.previous')}
          </button>
          {step < 3 ? (
            <button className="primary" disabled={!valid[step]} onClick={() => setStep(step + 1)}>
              {t('c.next')}
            </button>
          ) : (
            <button className="primary" disabled={busy || !valid.every(Boolean)} onClick={finish}>
              {busy && <Spinner />} {t('setup.finish')}
            </button>
          )}
        </div>
      </div>
    </div>
  )
}
