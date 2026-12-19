import { useCallback, useEffect, useState } from 'react'
import { ArrowLeftRight, ChevronLeft, FolderOpen, HardDriveDownload, House, Image as ImageIcon, Info, LogOut, RefreshCcw, Settings as SettingsIcon, ShieldCheck, Stethoscope } from 'lucide-react'
import { connectEvents, disconnectEvents, get, on, onUnauthorized, post, setCsrf } from './api'
import { setLang, t, useLang, Lang } from './i18n'
import { navigate, useRoute } from './router'
import { ConfirmHost, Loading, Toasts } from './components/ui'
import { PendingTransfers } from './components/PendingTransfers'
import Login from './pages/Login'
import Setup from './pages/Setup'
import Dashboard from './pages/Dashboard'
import Explorer from './pages/Explorer'
import Media from './pages/Media'
import Destinations from './pages/Destinations'
import Transfers from './pages/Transfers'
import Devices from './pages/Devices'
import Settings, { isSection } from './pages/Settings'
import Updates from './pages/Updates'
import Diagnostics from './pages/Diagnostics'

type AuthState = { setup_required: boolean; authenticated: boolean; code_set: boolean; csrf?: string; language: Lang; theme: string; version: string; demo: boolean }

// The five tabs of the phone layout; the other pages are listed in Settings.
const TABS = [
  { id: 'dashboard', icon: House },
  { id: 'explorer', icon: FolderOpen },
  { id: 'media', icon: ImageIcon },
  { id: 'transfers', icon: ArrowLeftRight },
  { id: 'settings', icon: SettingsIcon },
]
const MORE = [
  { id: 'destinations', icon: HardDriveDownload },
  { id: 'devices', icon: ShieldCheck },
  { id: 'updates', icon: RefreshCcw },
  { id: 'diagnostics', icon: Stethoscope },
]
const SIDEBAR = [...TABS.slice(0, 4), null, MORE[0], MORE[1], null, TABS[4], MORE[2], MORE[3]]
const PAGES = [...TABS, ...MORE].map((x) => x.id)

const darkQuery = window.matchMedia('(prefers-color-scheme: dark)')
function applyTheme(theme: string) {
  const dark = theme === 'dark' || (theme === 'auto' && darkQuery.matches)
  document.documentElement.dataset.theme = dark ? 'dark' : 'light'
  document.querySelector('meta[name=theme-color]')?.setAttribute('content', dark ? '#000000' : '#f2f2f7')
}

export default function App() {
  useLang()
  const [auth, setAuth] = useState<AuthState | null>(null)
  const [maintenance, setMaintenance] = useState(false)
  const [theme, setTheme] = useState(localStorage.getItem('lsn_theme') ?? 'light')
  const [update, setUpdate] = useState(false)
  const [scrolled, setScrolled] = useState(false)
  const route = useRoute()
  const chooseTheme = (x: string) => {
    localStorage.setItem('lsn_theme', x)
    setTheme(x)
  }

  const refresh = useCallback(async () => {
    try {
      const a = await get<AuthState>('/auth/state')
      if (a.csrf) setCsrf(a.csrf)
      if (!localStorage.getItem('lsn_lang')) setLang(a.language)
      if (!localStorage.getItem('lsn_theme')) {
        setTheme(a.theme)
      }
      setAuth(a)
    } catch {
      setTimeout(refresh, 3000)
    }
  }, [])

  useEffect(() => {
    const apply = () => applyTheme(theme)
    apply()
    darkQuery.addEventListener('change', apply)
    return () => darkQuery.removeEventListener('change', apply)
  }, [theme])

  useEffect(() => {
    const onScroll = () => setScrolled(window.scrollY > 44)
    window.addEventListener('scroll', onScroll, { passive: true })
    return () => window.removeEventListener('scroll', onScroll)
  }, [])

  const pageId = PAGES.includes(route.page) ? route.page : 'dashboard'
  const asked = route.params.get('section') ?? ''
  const section = pageId === 'settings' && isSection(asked) ? asked : ''
  useEffect(() => {
    window.scrollTo(0, 0)
  }, [pageId, section])

  useEffect(() => {
    refresh()
    return onUnauthorized(() => setAuth((a) => (a ? { ...a, authenticated: false } : a)))
  }, [refresh])

  useEffect(() => {
    if (!auth?.authenticated) return
    connectEvents()
    const off = on('service', (d) => {
      if (typeof d.maintenance === 'boolean') setMaintenance(d.maintenance)
    })
    get('/dashboard')
      .then((d) => {
        setMaintenance(!!d.service?.maintenance)
        setUpdate(!!d.update?.available)
      })
      .catch(() => {})
    const offUpdate = on('update_available', () => setUpdate(true))
    return () => {
      off()
      offUpdate()
      disconnectEvents()
    }
  }, [auth?.authenticated])

  if (!auth) return <Loading />
  if (auth.setup_required) return <Setup onDone={refresh} />
  if (!auth.authenticated) return <Login onDone={refresh} version={auth.version} codeSet={auth.code_set} />

  const logout = async () => {
    try {
      await post('/auth/logout')
    } catch {
      /* ignore */
    }
    setCsrf(null)
    refresh()
  }

  const page = (() => {
    switch (pageId) {
      case 'explorer':
        return <Explorer />
      case 'media':
        return <Media />
      case 'destinations':
        return <Destinations />
      case 'transfers':
        return <Transfers />
      case 'devices':
        return <Devices />
      case 'settings':
        return <Settings section={section} version={auth.version} update={update} onThemeChange={chooseTheme} onLogout={logout} />
      case 'updates':
        return <Updates />
      case 'diagnostics':
        return <Diagnostics />
      default:
        return <Dashboard />
    }
  })()

  const title = section ? t('set.' + section) : t('nav.' + pageId)
  const inMore = MORE.some((x) => x.id === pageId)
  return (
    <div className="shell">
      <aside className="sidebar">
        <div className="brand">
          <img src="/logo.svg" alt="" width={36} height={36} />
          <div>
            LocalSendNAS
            <span>v{auth.version}</span>
          </div>
        </div>
        <nav aria-label={t('nav.menu')}>
          {SIDEBAR.map((n, i) =>
            n ? (
              <a key={n.id} href={`#/${n.id}`} className={pageId === n.id ? 'active' : ''} aria-current={pageId === n.id ? 'page' : undefined}>
                <n.icon size={19} />
                {t('nav.' + n.id)}
                {n.id === 'updates' && update && <i className="dot" title={t('up.badge')} />}
              </a>
            ) : (
              <hr key={i} />
            ),
          )}
        </nav>
        <span className="spacer" />
        <button className="plain" onClick={logout}>
          <LogOut size={18} /> {t('nav.logout')}
        </button>
      </aside>
      <main>
        <header className={`topbar ${scrolled ? 'scrolled' : ''}`}>
          {(inMore || section) && (
            <a className={`button back ${section ? '' : 'narrow-only'}`} href="#/settings">
              <ChevronLeft size={24} /> {t('nav.settings')}
            </a>
          )}
          <div className="topbar-title ellipsis" aria-hidden="true">
            {title}
          </div>
          <div id="page-actions" />
        </header>
        <div className={`content ${pageId === 'settings' ? 'narrow' : ''}`}>
          <h1 className="page-title">{title}</h1>
          {auth.demo && pageId === 'dashboard' && (
            <div className="alert alert-info banner">
              <Info size={20} />
              <span>{t('demo.banner')}</span>
            </div>
          )}
          {maintenance && (
            <div className="alert alert-warn banner">
              <Info size={20} />
              <span>{t('maintenance.banner')}</span>
              <button onClick={() => navigate('updates')}>{t('c.open')}</button>
            </div>
          )}
          {page}
        </div>
      </main>
      <nav className="tabbar" aria-label={t('nav.menu')}>
        {TABS.map((n) => {
          const active = pageId === n.id || (n.id === 'settings' && inMore)
          return (
            <a key={n.id} href={`#/${n.id}`} className={active ? 'active' : ''} aria-current={active ? 'page' : undefined} onClick={() => pageId === n.id && !section && window.scrollTo({ top: 0, behavior: 'smooth' })}>
              <n.icon size={23} strokeWidth={active ? 2.3 : 1.9} />
              {t('nav.' + n.id)}
              {n.id === 'settings' && update && <i className="dot" title={t('up.badge')} />}
            </a>
          )
        })}
      </nav>
      <PendingTransfers />
      <ConfirmHost />
      <Toasts />
    </div>
  )
}
