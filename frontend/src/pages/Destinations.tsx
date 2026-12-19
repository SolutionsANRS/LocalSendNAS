import { useState } from 'react'
import { CheckCircle2, ChevronRight, Copy, FlaskConical, FolderOpen, HardDriveDownload, MoreHorizontal, Pencil, Plus, Trash2, XCircle } from 'lucide-react'
import { del, post } from '../api'
import { t } from '../i18n'
import { bytes, locale, relative } from '../format'
import { navigate } from '../router'
import { ActionMenu, Badge, confirmDialog, Empty, ErrorBox, Loading, PageActions, Switch, toast, toastError, useData } from '../components/ui'
import { Destination, DestinationForm } from '../components/DestinationForm'

export default function Destinations() {
  const { data, error, reload, setData } = useData<Destination[]>('/destinations')
  const [edit, setEdit] = useState<Destination | null | 'new'>(null)

  const [menu, setMenu] = useState<{ x: number; y: number; d: Destination } | null>(null)

  if (error) return <ErrorBox error={error} onRetry={reload} />
  if (!data) return <Loading />

  const replace = (d: Destination) => setData((list) => (list ?? []).some((x) => x.id === d.id) ? list!.map((x) => (x.id === d.id ? d : x)) : [...(list ?? []), d])

  const toggle = async (d: Destination, enabled: boolean) => {
    try {
      replace(await post<Destination>(`/destinations/${d.id}/toggle`, { enabled }))
    } catch (e) {
      toastError(e)
    }
  }
  const remove = async (d: Destination) => {
    if (!(await confirmDialog(t('c.delete'), t('dest.deleteConfirm', { name: d.alias }), { danger: true, ok: t('c.delete') }))) return
    try {
      await del(`/destinations/${d.id}`)
      setData((l) => (l ?? []).filter((x) => x.id !== d.id))
    } catch (e) {
      toastError(e)
    }
  }
  const duplicate = async (d: Destination) => {
    try {
      replace(await post<Destination>(`/destinations/${d.id}/duplicate`))
    } catch (e) {
      toastError(e)
    }
  }
  const test = async (d: Destination) => {
    try {
      const r = await post(`/destinations/${d.id}/test`)
      if (r.writable && r.listening) toast(t('dest.testOk', { free: bytes(r.free_space) }))
      else toast(t('dest.testKo', { err: r.error ?? r.listen_error ?? '?' }), 'err')
    } catch (e) {
      toastError(e)
    }
  }

  return (
    <div className="stack">
      <PageActions>
        <button onClick={() => setEdit('new')} aria-label={t('dest.add')}>
          <Plus size={24} />
          <span className="wide-only">{t('dest.add')}</span>
        </button>
      </PageActions>
      {data.length === 0 ? (
        <>
          <Empty icon={<HardDriveDownload size={40} />}>{t('dest.empty')}</Empty>
          <button className="primary" onClick={() => setEdit('new')}>
            <Plus size={20} /> {t('dest.add')}
          </button>
        </>
      ) : (
        <div className="dest-grid">
          {data.map((d) => (
            <article key={d.id} className={`card dest-card ${d.enabled ? '' : 'off'}`}>
              <header>
                <h3>{d.alias}</h3>
                <div>
                  <Switch checked={d.enabled} onChange={(v) => toggle(d, v)} label={<span className="visually-hidden">{d.alias}</span>} />
                </div>
              </header>
              <div className="badges">
                {d.enabled && d.status.running ? (
                  <Badge kind="ok">
                    <CheckCircle2 size={13} /> {t('dest.listening')}
                  </Badge>
                ) : (
                  <Badge kind={d.enabled ? 'err' : 'neutral'}>
                    <XCircle size={13} /> {d.status.error ?? t('dest.stopped')}
                  </Badge>
                )}
                {!d.folder_exists && <Badge kind="err">{t('dest.folderMissing')}</Badge>}
                <Badge>{d.config.accept_mode === 'auto' ? t('dest.mode.auto') : t('dest.mode.manual')}</Badge>
                {d.config.has_pin && <Badge kind="info">PIN</Badge>}
              </div>
              <dl className="figures">
                <div>
                  <dt>{t('dest.files')}</dt>
                  <dd>{d.stats.files.toLocaleString(locale())}</dd>
                </div>
                <div>
                  <dt>{t('dest.total')}</dt>
                  <dd>{bytes(d.stats.bytes)}</dd>
                </div>
              </dl>
              <button className="path" onClick={() => navigate('explorer', { path: d.path })}>
                <FolderOpen size={18} /> <span>{d.path}</span> <ChevronRight size={16} />
              </button>
              <p className="muted small-text">
                {t('dest.last')} : {d.stats.last_transfer ? relative(d.stats.last_transfer) : t('c.never')} · {t('dest.sort.' + d.config.sort_rule)} · {t('c.port')} {d.port}
              </p>
              <div className="kv">
                <button className="spacer" onClick={() => setEdit(d)}>
                  <Pencil size={18} /> {t('c.edit')}
                </button>
                <button onClick={(e) => setMenu({ x: e.clientX, y: e.clientY, d })} aria-label={`${t('c.actions')} : ${d.alias}`}>
                  <MoreHorizontal size={20} />
                </button>
              </div>
            </article>
          ))}
        </div>
      )}
      {menu && (
        <ActionMenu
          at={menu}
          title={menu.d.alias}
          onClose={() => setMenu(null)}
          actions={[
            { icon: <FlaskConical />, label: t('dest.test'), run: () => void test(menu.d) },
            { icon: <Copy />, label: t('dest.duplicate'), run: () => void duplicate(menu.d) },
            null,
            { icon: <Trash2 />, label: t('c.delete'), danger: true, run: () => void remove(menu.d) },
          ]}
        />
      )}
      {edit && <DestinationForm initial={edit === 'new' ? undefined : edit} onClose={() => setEdit(null)} onSaved={replace} />}
    </div>
  )
}
