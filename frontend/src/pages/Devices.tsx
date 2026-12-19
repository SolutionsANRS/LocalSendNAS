import { useState } from 'react'
import { Info, Pencil, ShieldAlert, ShieldCheck, Smartphone, Trash2, Wifi } from 'lucide-react'
import { del, put } from '../api'
import { t } from '../i18n'
import { date, relative, shortFp } from '../format'
import { Badge, Card, confirmDialog, CopyText, Empty, ErrorBox, Loading, Modal, toast, toastError, useData } from '../components/ui'

type Device = {
  fingerprint: string
  alias: string
  device_model?: string
  device_type?: string
  version?: string
  last_ip?: string
  trust: 'normal' | 'trusted' | 'ask' | 'blocked'
  allowed_destinations: string[] | null
  verified: boolean
  note?: string
  first_seen: string
  last_seen: string
  transfer_count: number
}
type Nearby = { fingerprint: string; alias: string; ip: string; port?: number; version?: string; device_model?: string; device_type?: string; last_seen: string }

const trustKind = { normal: 'neutral', trusted: 'ok', ask: 'warn', blocked: 'err' } as const

export default function Devices() {
  const { data, error, reload, setData } = useData<Device[]>('/devices')
  const { data: nearby } = useData<Nearby[]>('/devices/nearby')
  const [edit, setEdit] = useState<Device | null>(null)

  if (error) return <ErrorBox error={error} onRetry={reload} />
  if (!data) return <Loading />

  const remove = async (d: Device) => {
    if (!(await confirmDialog(t('c.delete'), t('dev.deleteConfirm'), { danger: true }))) return
    try {
      await del(`/devices/${encodeURIComponent(d.fingerprint)}`)
      setData(data.filter((x) => x.fingerprint !== d.fingerprint))
    } catch (e) {
      toastError(e)
    }
  }

  return (
    <div className="stack">
      <div className="alert alert-info">
        <Info size={18} />
        <span>{t('dev.identityHelp')}</span>
      </div>
      <Card title={t('dev.known')}>
        {data.length === 0 ? (
          <Empty icon={<Smartphone size={36} />}>{t('dev.empty')}</Empty>
        ) : (
          <div className="table-wrap">
            <table className="table">
              <thead>
                <tr>
                  <th>{t('c.name')}</th>
                  <th className="hide-sm">{t('dest.fingerprint')}</th>
                  <th className="hide-sm">{t('c.type')}</th>
                  <th className="hide-sm">{t('dev.first')}</th>
                  <th>{t('dev.lastSeen')}</th>
                  <th className="num">{t('dev.count')}</th>
                  <th>{t('dev.trust')}</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {data.map((d) => (
                  <tr key={d.fingerprint}>
                    <td>
                      <strong>{d.alias}</strong>
                      <div className="muted small-text">
                        {d.device_model} {d.last_ip}
                      </div>
                      {d.note && <div className="small-text">{d.note}</div>}
                    </td>
                    <td className="hide-sm">
                      <span className="mono small-text" title={d.fingerprint}>
                        {shortFp(d.fingerprint)}
                      </span>{' '}
                      {d.verified ? (
                        <Badge kind="ok">
                          <ShieldCheck size={12} /> {t('dev.verified')}
                        </Badge>
                      ) : (
                        <Badge>
                          <ShieldAlert size={12} /> {t('dev.declared')}
                        </Badge>
                      )}
                    </td>
                    <td className="hide-sm">{d.device_type ?? '—'}</td>
                    <td className="hide-sm" title={date(d.first_seen)}>
                      {date(d.first_seen, false)}
                    </td>
                    <td title={date(d.last_seen)}>{relative(d.last_seen)}</td>
                    <td className="num">{d.transfer_count}</td>
                    <td>
                      <Badge kind={trustKind[d.trust]}>{t('trust.' + d.trust)}</Badge>
                    </td>
                    <td className="row-actions">
                      <button className="icon-btn" onClick={() => setEdit(d)} title={t('c.edit')}>
                        <Pencil size={16} />
                      </button>
                      <button className="icon-btn" onClick={() => remove(d)} title={t('c.delete')}>
                        <Trash2 size={16} />
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </Card>

      <Card title={t('dev.nearby')}>
        {!nearby || nearby.length === 0 ? (
          <p className="muted">{t('c.empty')}</p>
        ) : (
          <ul className="nearby">
            {nearby.map((n) => (
              <li key={n.fingerprint}>
                <Wifi size={16} />
                <strong>{n.alias}</strong>
                <span className="muted small-text">
                  {n.device_model ?? n.device_type} · {n.ip}
                  {n.port ? `:${n.port}` : ''} · v{n.version ?? '?'}
                </span>
                <span className="spacer" />
                <span className="muted small-text">{relative(n.last_seen)}</span>
              </li>
            ))}
          </ul>
        )}
      </Card>
      {edit && (
        <DeviceEditor
          device={edit}
          onClose={() => setEdit(null)}
          onSaved={(d) => {
            setData(data.map((x) => (x.fingerprint === d.fingerprint ? d : x)))
            setEdit(null)
          }}
        />
      )}
    </div>
  )
}

function DeviceEditor({ device, onClose, onSaved }: { device: Device; onClose: () => void; onSaved: (d: Device) => void }) {
  const [trust, setTrust] = useState(device.trust)
  const [all, setAll] = useState(!device.allowed_destinations || device.allowed_destinations.length === 0)
  const [allowed, setAllowed] = useState<string[]>(device.allowed_destinations ?? [])
  const [note, setNote] = useState(device.note ?? '')
  const { data: dests } = useData<{ id: string; alias: string }[]>('/destinations')
  const save = async () => {
    try {
      const d = await put<Device>(`/devices/${encodeURIComponent(device.fingerprint)}`, { trust, allowed_destinations: all ? null : allowed, note: note || null })
      toast(t('c.saved'))
      onSaved(d)
    } catch (e) {
      toastError(e)
    }
  }
  return (
    <Modal
      title={device.alias}
      onClose={onClose}
      footer={
        <>
          <button onClick={onClose}>{t('c.cancel')}</button>
          <button className="primary" onClick={save}>
            {t('c.save')}
          </button>
        </>
      }
    >
      <div className="field">
        <span>{t('dest.fingerprint')}</span>
        <div className="mono-row">
          <code className="mono small-text">{device.fingerprint}</code>
          <CopyText text={device.fingerprint} />
        </div>
      </div>
      <label className="field">
        <span>{t('dev.trust')}</span>
        <select value={trust} onChange={(e) => setTrust(e.target.value as Device['trust'])}>
          {(['normal', 'trusted', 'ask', 'blocked'] as const).map((x) => (
            <option key={x} value={x}>
              {t('trust.' + x)}
            </option>
          ))}
        </select>
      </label>
      {trust === 'trusted' && (
        <div className="field">
          <span>{t('dev.allowedDest')}</span>
          <label className="check">
            <input type="checkbox" checked={all} onChange={(e) => setAll(e.target.checked)} /> {t('dev.allDest')}
          </label>
          {!all && (
            <div className="check-list">
              {dests?.map((d) => (
                <label key={d.id} className="check">
                  <input type="checkbox" checked={allowed.includes(d.id)} onChange={() => setAllowed(allowed.includes(d.id) ? allowed.filter((x) => x !== d.id) : [...allowed, d.id])} />
                  {d.alias}
                </label>
              ))}
            </div>
          )}
        </div>
      )}
      <label className="field">
        <span>{t('dev.note')}</span>
        <input value={note} maxLength={200} onChange={(e) => setNote(e.target.value)} />
      </label>
    </Modal>
  )
}
