import { useCallback, useEffect, useState } from 'react'
import {
  Activity,
  ArrowLeftRight,
  FolderOpen,
  HardDriveDownload,
  Image as ImageIcon,
  LayoutDashboard,
  LogOut,
  Menu,
  Moon,
  RefreshCcw,
  Settings as SettingsIcon,
  ShieldCheck,
  Stethoscope,
  Sun,
} from 'lucide-react'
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
import Settings from './pages/Settings'
import Updates from './pages/Updates'
import Diagnostics from './pages/Diagnostics'

type AuthState = { setup_required: boolean; authenticated: boolean; username?: string; csrf?: string; language: Lang; theme: string; version: string; demo: boolean }

const NAV = [
  { id: 'dashboard', icon: LayoutDashboard },
  { id: 'explorer', icon: FolderOpen },
  { id: 'media', icon: ImageIcon },
  { id: 'destinations', icon: HardDriveDownload },
  { id: 'transfers', icon: ArrowLeftRight },
  { id: 'devices', icon: ShieldCheck },
  { id: 'settings', icon: SettingsIcon },
  { id: 'updates', icon: RefreshCcw },
  { id: 'diagnostics', icon: Stethoscope },
]

export function applyTheme(theme: string) {
  const dark = theme === 'dark' || (theme === 'auto' && window.matchMedia('(prefers-color-scheme: dark)').matches)
  document.documentElement.dataset.theme = dark ? 'dark' : 'light'
  localStorage.setItem('lsn_theme', theme)
}

export default function App() {
  const currentLang = useLang()
  const [auth, setAuth] = useState<AuthState | null>(null)
  const [menuOpen, setMenuOpen] = useState(false)
  const [maintenance, setMaintenance] = useState(false)
  const [theme, setTheme] = useState(localStorage.getItem('lsn_theme') ?? 'light')
  const route = useRoute()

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
    applyTheme(theme)
  }, [theme])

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
      .then((d) => setMaintenance(!!d.service?.maintenance))
      .catch(() => {})
    return () => {
      off()
      disconnectEvents()
    }
  }, [auth?.authenticated])

  useEffect(() => setMenuOpen(false), [route.page])

  if (!auth) return <Loading />
  if (auth.setup_required) return <Setup onDone={refresh} />
  if (!auth.authenticated) return <Login onDone={refresh} version={auth.version} />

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
    switch (route.page) {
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
        return <Settings onThemeChange={setTheme} />
      case 'updates':
        return <Updates />
      case 'diagnostics':
        return <Diagnostics />
      default:
        return <Dashboard />
    }
  })()

  return (
    <div className={`shell ${menuOpen ? 'menu-open' : ''}`}>
      <aside className="sidebar">
        <div className="brand">
          <img src="/logo.svg" alt="" width={34} height={34} />
          <div>
            <strong>LocalSendNAS</strong>
            <span>v{auth.version}</span>
          </div>
        </div>
        <nav>
          {NAV.map((n) => (
            <a key={n.id} href={`#/${n.id}`} className={route.page === n.id || (n.id === 'dashboard' && !NAV.some((x) => x.id === route.page)) ? 'active' : ''}>
              <n.icon size={18} />
              <span>{t('nav.' + n.id)}</span>
            </a>
          ))}
        </nav>
        <div className="sidebar-foot">
          <div className="seg">
            <button className={currentLang === 'fr' ? 'on' : ''} onClick={() => setLang('fr')}>
              FR
            </button>
            <button className={currentLang === 'en' ? 'on' : ''} onClick={() => setLang('en')}>
              EN
            </button>
          </div>
          <button className="icon-btn" title={t('nav.theme')} onClick={() => setTheme(document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark')}>
            {document.documentElement.dataset.theme === 'dark' ? <Sun size={18} /> : <Moon size={18} />}
          </button>
          <button className="icon-btn" title={t('nav.logout')} onClick={logout}>
            <LogOut size={18} />
          </button>
        </div>
      </aside>
      <div className="backdrop" onClick={() => setMenuOpen(false)} />
      <main>
        <header className="topbar">
          <button className="icon-btn menu-btn" onClick={() => setMenuOpen(!menuOpen)} aria-label={t('nav.menu')}>
            <Menu size={20} />
          </button>
          <h1>{t('nav.' + (NAV.some((x) => x.id === route.page) ? route.page : 'dashboard'))}</h1>
          <div className="topbar-right">
            <span className="muted user">
              <Activity size={14} /> {auth.username}
            </span>
          </div>
        </header>
        {auth.demo && <div className="banner banner-info">{t('demo.banner')}</div>}
        {maintenance && (
          <div className="banner banner-warn">
            {t('maintenance.banner')}{' '}
            <button className="link" onClick={() => navigate('updates')}>
              {t('nav.updates')}
            </button>
          </div>
        )}
        <div className="content">{page}</div>
      </main>
      <PendingTransfers />
      <ConfirmHost />
      <Toasts />
    </div>
  )
}
