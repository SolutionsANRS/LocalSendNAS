import { useState } from 'react'
import { CheckCircle2, Copy, FlaskConical, FolderOpen, HardDriveDownload, Pencil, Plus, Trash2, XCircle } from 'lucide-react'
import { del, post } from '../api'
import { t } from '../i18n'
import { bytes, relative } from '../format'
import { navigate } from '../router'
import { Badge, confirmDialog, Empty, ErrorBox, Loading, Switch, toast, toastError, useData } from '../components/ui'
import { Destination, DestinationForm } from '../components/DestinationForm'

export default function Destinations() {
  const { data, error, reload, setData } = useData<Destination[]>('/destinations')
  const [edit, setEdit] = useState<Destination | null | 'new'>(null)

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
      <div className="toolbar">
        <button className="primary" onClick={() => setEdit('new')}>
          <Plus size={16} /> {t('dest.add')}
        </button>
      </div>
      {data.length === 0 ? (
        <Empty icon={<HardDriveDownload size={40} />}>{t('dest.empty')}</Empty>
      ) : (
        <div className="dest-grid">
          {data.map((d) => (
            <article key={d.id} className={`dest-card ${d.enabled ? '' : 'off'}`}>
              <header>
                <div>
                  <h3>{d.alias}</h3>
                  <button className="link path" onClick={() => navigate('explorer', { path: d.path })}>
                    <FolderOpen size={14} /> {d.path}
                  </button>
                </div>
                <Switch checked={d.enabled} onChange={(v) => toggle(d, v)} />
              </header>
              <div className="dest-status">
                {d.enabled && d.status.running ? (
                  <Badge kind="ok">
                    <CheckCircle2 size={12} /> {t('dest.listening')}
                  </Badge>
                ) : (
                  <Badge kind={d.enabled ? 'err' : 'neutral'}>
                    <XCircle size={12} /> {d.status.error ?? t('dest.stopped')}
                  </Badge>
                )}
                {!d.folder_exists && <Badge kind="err">{t('dest.folderMissing')}</Badge>}
                <Badge>{d.config.accept_mode === 'auto' ? t('dest.mode.auto') : t('dest.mode.manual')}</Badge>
                {d.config.has_pin && <Badge kind="info">PIN</Badge>}
              </div>
              <dl className="dest-stats">
                <div>
                  <dt>{t('c.port')}</dt>
                  <dd>{d.port}</dd>
                </div>
                <div>
                  <dt>{t('dest.files')}</dt>
                  <dd>{d.stats.files}</dd>
                </div>
                <div>
                  <dt>{t('dest.total')}</dt>
                  <dd>{bytes(d.stats.bytes)}</dd>
                </div>
                <div>
                  <dt>{t('dest.last')}</dt>
                  <dd>{d.stats.last_transfer ? relative(d.stats.last_transfer) : t('c.never')}</dd>
                </div>
                <div>
                  <dt>{t('dest.sort')}</dt>
                  <dd>{t('dest.sort.' + d.config.sort_rule)}</dd>
                </div>
              </dl>
              <footer>
                <button className="small" onClick={() => setEdit(d)}>
                  <Pencil size={14} /> {t('c.edit')}
                </button>
                <button className="small" onClick={() => test(d)}>
                  <FlaskConical size={14} /> {t('dest.test')}
                </button>
                <button className="small" onClick={() => duplicate(d)}>
                  <Copy size={14} /> {t('dest.duplicate')}
                </button>
                <button className="small danger-ghost" onClick={() => remove(d)}>
                  <Trash2 size={14} /> {t('c.delete')}
                </button>
              </footer>
            </article>
          ))}
        </div>
      )}
      {edit && <DestinationForm initial={edit === 'new' ? undefined : edit} onClose={() => setEdit(null)} onSaved={replace} />}
    </div>
  )
}
