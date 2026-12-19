import { FormEvent, useState } from 'react'
import { post, setCsrf } from '../api'
import { setLang, t, useLang } from '../i18n'
import { Spinner } from '../components/ui'

export default function Login({ onDone, version }: { onDone: () => void; version: string }) {
  const l = useLang()
  const [username, setUsername] = useState('')
  const [password, setPassword] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const submit = async (e: FormEvent) => {
    e.preventDefault()
    setBusy(true)
    setError(null)
    try {
      const r = await post<{ csrf: string }>('/auth/login', { username, password })
      setCsrf(r.csrf)
      onDone()
    } catch (err: any) {
      setError(err.message)
    } finally {
      setBusy(false)
    }
  }
  return (
    <div className="auth-page">
      <form className="auth-card" onSubmit={submit}>
        <img src="/logo.svg" alt="" width={64} height={64} />
        <h1>LocalSendNAS</h1>
        <p className="muted">{t('login.subtitle')}</p>
        <label className="field">
          <span>{t('login.username')}</span>
          <input value={username} onChange={(e) => setUsername(e.target.value)} autoComplete="username" autoFocus required />
        </label>
        <label className="field">
          <span>{t('login.password')}</span>
          <input type="password" value={password} onChange={(e) => setPassword(e.target.value)} autoComplete="current-password" required />
        </label>
        {error && <div className="alert alert-err">{error}</div>}
        <button className="primary block" disabled={busy}>
          {busy && <Spinner />} {t('login.submit')}
        </button>
        <div className="auth-foot">
          <div className="seg">
            <button type="button" className={l === 'fr' ? 'on' : ''} onClick={() => setLang('fr')}>
              FR
            </button>
            <button type="button" className={l === 'en' ? 'on' : ''} onClick={() => setLang('en')}>
              EN
            </button>
          </div>
          <span className="muted small-text">v{version}</span>
        </div>
      </form>
    </div>
  )
}
