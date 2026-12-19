import { FormEvent, useState } from 'react'
import { post, setCsrf } from '../api'
import { setLang, t, useLang } from '../i18n'
import { Spinner } from '../components/ui'
import { Ring } from '../components/Ring'
import { CodeInput, isCode } from '../components/CodeInput'

export default function Login({ onDone, version, codeSet }: { onDone: () => void; version: string; codeSet: boolean }) {
  const l = useLang()
  const [code, setCode] = useState('')
  const [password, setPassword] = useState('')
  const [code2, setCode2] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const send = async (body: object) => {
    setBusy(true)
    setError(null)
    try {
      const r = await post<{ csrf: string }>('/auth/login', body)
      setCsrf(r.csrf)
      onDone()
    } catch (err: any) {
      setError(err.message)
      if (codeSet) setCode('')
    } finally {
      setBusy(false)
    }
  }
  // After an update from a version with a password: choose the code once.
  const ready = isCode(code) && (codeSet || (password !== '' && code === code2))
  const submit = (e: FormEvent) => {
    e.preventDefault()
    if (ready && !busy) send(codeSet ? { code } : { password, new_code: code })
  }
  const typed = (v: string) => {
    setCode(v)
    if (codeSet && isCode(v) && !busy) send({ code: v })
  }
  return (
    <div className="auth-page">
      <form className="auth-card" onSubmit={submit}>
        <Ring progress={codeSet ? (busy ? 1 : code.length / 6) : null} size={104} />
        <header>
          <h1>LocalSendNAS</h1>
          {!codeSet && <p className="muted">{t('login.migrate')}</p>}
        </header>
        {codeSet ? (
          <CodeInput key="code" label={t('login.subtitle')} value={code} onChange={typed} autoFocus />
        ) : (
          <>
            <label className="field">
              <span>{t('login.oldPassword')}</span>
              <input type="password" value={password} onChange={(e) => setPassword(e.target.value)} autoComplete="current-password" autoFocus />
            </label>
            <CodeInput label={t('login.newCode')} value={code} onChange={setCode} isNew />
            <CodeInput label={t('login.code2')} value={code2} onChange={setCode2} isNew error={isCode(code2) && code !== code2 ? t('login.codeMismatch') : null} />
          </>
        )}
        {error && (
          <div className="alert alert-err" role="alert">
            <span>{error}</span>
          </div>
        )}
        <button className="primary" disabled={busy || !ready}>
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
