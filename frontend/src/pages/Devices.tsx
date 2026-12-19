import { useState } from 'react'
import { Laptop, Server, ShieldAlert, ShieldCheck, Smartphone, Wifi } from 'lucide-react'
import { del, put } from '../api'
import { t } from '../i18n'
import { date, relative, shortFp } from '../format'
import { Badge, confirmDialog, CopyText, Empty, ErrorBox, Loading, Modal, Row, toast, toastError, useData } from '../components/ui'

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
      setEdit(null)
      setData(data.filter((x) => x.fingerprint !== d.fingerprint))
    } catch (e) {
      toastError(e)
    }
  }

  return (
    <div className="stack">
      <section className="group">
        {data.length === 0 ? (
          <div className="card">
            <Empty icon={<Smartphone size={40} />}>{t('dev.empty')}</Empty>
          </div>
        ) : (
          <div className="list">
            {data.map((d) => (
              <Row
                key={d.fingerprint}
                chevron
                onClick={() => setEdit(d)}
                tone={trustKind[d.trust]}
                icon={deviceIcon(d.device_type)}
                title={d.alias}
                sub={[d.device_model, d.note, relative(d.last_seen)].filter(Boolean).join(' · ')}
                value={d.trust === 'normal' ? undefined : <span className="small-text">{t('trust.' + d.trust)}</span>}
              />
            ))}
          </div>
        )}
        <p className="note muted small-text">{t('dev.identityHelp')}</p>
      </section>

      {nearby && nearby.length > 0 && (
        <section className="group">
          <div className="group-head">
            <h3>{t('dev.nearby')}</h3>
          </div>
          <div className="list">
            {nearby.map((n) => (
              <Row
                key={n.fingerprint}
                icon={<Wifi size={18} />}
                title={n.alias}
                sub={[n.device_model ?? n.device_type, n.port ? `${n.ip}:${n.port}` : n.ip].filter(Boolean).join(' · ')}
                value={<span className="small-text">{relative(n.last_seen)}</span>}
              />
            ))}
          </div>
        </section>
      )}
      {edit && (
        <DeviceEditor
          device={edit}
          onClose={() => setEdit(null)}
          onDelete={() => remove(edit)}
          onSaved={(d) => {
            setData(data.map((x) => (x.fingerprint === d.fingerprint ? d : x)))
            setEdit(null)
          }}
        />
      )}
    </div>
  )
}

function deviceIcon(type?: string) {
  return type === 'mobile' ? <Smartphone size={18} /> : type === 'server' || type === 'headless' ? <Server size={18} /> : <Laptop size={18} />
}

function DeviceEditor({ device, onClose, onSaved, onDelete }: { device: Device; onDelete: () => void; onClose: () => void; onSaved: (d: Device) => void }) {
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
      <dl className="props">
        <dt>{t('dest.fingerprint')}</dt>
        <dd>
          <code>{shortFp(device.fingerprint)}</code>{' '}
          {device.verified ? (
            <Badge kind="ok">
              <ShieldCheck size={13} /> {t('dev.verified')}
            </Badge>
          ) : (
            <Badge>
              <ShieldAlert size={13} /> {t('dev.declared')}
            </Badge>
          )}
        </dd>
        {device.last_ip && (
          <>
            <dt>IP</dt>
            <dd>{device.last_ip}</dd>
          </>
        )}
        <dt>{t('dev.first')}</dt>
        <dd>{date(device.first_seen)}</dd>
        <dt>{t('dev.lastSeen')}</dt>
        <dd>{date(device.last_seen)}</dd>
        <dt>{t('dev.count')}</dt>
        <dd>{device.transfer_count}</dd>
      </dl>
      <div className="actions">
        <CopyText text={device.fingerprint} label={t('dev.copyFp')} />
        <button className="plain is-danger" onClick={onDelete}>
          {t('dev.forget')}
        </button>
      </div>
    </Modal>
  )
}
