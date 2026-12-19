import { useEffect, useState } from 'react'
import { get, post, put } from '../api'
import { t } from '../i18n'
import { confirmDialog, CopyText, FolderPicker, Modal, Spinner, Switch, toast, toastError } from './ui'

export type DestConfig = {
  accept_mode: 'auto' | 'manual'
  pin: string
  has_pin?: boolean
  allowed_devices: string[]
  allowed_types: string[]
  max_file_size: number
  quota_bytes: number
  sort_rule: string
  duplicate_strategy: string | null
  hash_files: boolean
  device_model: string
  device_type: string
}

export type Destination = {
  id: string
  alias: string
  path: string
  enabled: boolean
  port: number
  fingerprint: string
  config: DestConfig
  status: { running: boolean; error?: string }
  stats: { files: number; bytes: number; last_transfer?: string; transfers: number }
  folder_exists: boolean
}

const TYPES = ['image', 'video', 'audio', 'document', 'archive', 'other']
const SORTS = ['flat', 'year', 'year_month', 'taken_date', 'received_date', 'sender', 'file_type']
const MB = 1024 * 1024
const GB = 1024 * MB

export function DestinationForm({ initial, presetPath, onClose, onSaved }: { initial?: Destination; presetPath?: string; onClose: () => void; onSaved: (d: Destination) => void }) {
  const [alias, setAlias] = useState(initial?.alias ?? '')
  const [path, setPath] = useState(initial?.path ?? presetPath ?? '')
  const [enabled, setEnabled] = useState(initial?.enabled ?? true)
  const [port, setPort] = useState<string>(initial ? String(initial.port) : '')
  const [cfg, setCfg] = useState<DestConfig>(
    initial?.config ?? {
      accept_mode: 'auto',
      pin: '',
      allowed_devices: [],
      allowed_types: [],
      max_file_size: 0,
      quota_bytes: 0,
      sort_rule: 'flat',
      duplicate_strategy: null,
      hash_files: true,
      device_model: 'Synology',
      device_type: 'server',
    },
  )
  const [pin, setPin] = useState('')
  const [clearPin, setClearPin] = useState(false)
  const [createFolder, setCreateFolder] = useState(!initial)
  const [devices, setDevices] = useState<{ fingerprint: string; alias: string; device_model?: string }[]>([])
  const [busy, setBusy] = useState(false)
  const [tab, setTab] = useState(0)

  useEffect(() => {
    get('/devices').then(setDevices).catch(() => {})
    if (!initial && !alias && presetPath) {
      get('/settings')
        .then((s) => setAlias(`${s.settings.device_name} - ${presetPath.split(/[\\/]/).filter(Boolean).pop()}`))
        .catch(() => {})
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  const c = (k: keyof DestConfig, v: any) => setCfg({ ...cfg, [k]: v })
  const toggle = (k: 'allowed_types' | 'allowed_devices', v: string) => c(k, cfg[k].includes(v) ? cfg[k].filter((x) => x !== v) : [...cfg[k], v])

  const save = async () => {
    setBusy(true)
    try {
      const config = { ...cfg, pin: clearPin ? '' : pin ? pin : initial?.config.has_pin ? '********' : '' }
      const body = { alias, path, enabled, port: port ? Number(port) : null, config, create_folder: createFolder }
      const d = initial ? await put<Destination>(`/destinations/${initial.id}`, body) : await post<Destination>('/destinations', body)
      toast(t('c.saved'))
      onSaved(d)
      onClose()
    } catch (e) {
      toastError(e)
    } finally {
      setBusy(false)
    }
  }

  const regenerate = async () => {
    if (!initial || !(await confirmDialog(t('dest.regenerate'), t('dest.regenerateConfirm'), { danger: true }))) return
    try {
      const d = await post<Destination>(`/destinations/${initial.id}/regenerate`)
      onSaved(d)
      toast(t('c.saved'))
    } catch (e) {
      toastError(e)
    }
  }

  const tabs = [t('set.general'), t('dest.security'), t('dest.rules'), ...(initial ? [t('dest.identity')] : [])]

  return (
    <Modal
      wide
      title={initial ? t('ex.editLs') : t('ex.enableLs')}
      onClose={onClose}
      footer={
        <>
          <button onClick={onClose}>{t('c.cancel')}</button>
          <button className="primary" disabled={busy || !alias.trim() || !path.trim()} onClick={save}>
            {busy && <Spinner />} {t('c.save')}
          </button>
        </>
      }
    >
      <div className="tabs">
        {tabs.map((x, i) => (
          <button key={x} className={tab === i ? 'on' : ''} onClick={() => setTab(i)}>
            {x}
          </button>
        ))}
      </div>
      {tab === 0 && (
        <div className="form-grid">
          <label className="field full">
            <span>{t('dest.alias')}</span>
            <input value={alias} onChange={(e) => setAlias(e.target.value)} maxLength={64} placeholder="NAS - Photos" />
          </label>
          <div className="field full">
            <span>{t('dest.folder')}</span>
            <FolderPicker value={path} onChange={setPath} />
            {!initial && <Switch checked={createFolder} onChange={setCreateFolder} label={t('dest.createFolder')} />}
          </div>
          <label className="field">
            <span>{t('dest.mode')}</span>
            <select value={cfg.accept_mode} onChange={(e) => c('accept_mode', e.target.value)}>
              <option value="auto">{t('dest.mode.auto')}</option>
              <option value="manual">{t('dest.mode.manual')}</option>
            </select>
          </label>
          <label className="field">
            <span>{t('c.port')}</span>
            <input type="number" min={1024} max={65535} value={port} placeholder={t('dest.portAuto')} onChange={(e) => setPort(e.target.value)} />
          </label>
          <div className="field">
            <Switch checked={enabled} onChange={setEnabled} label={enabled ? t('c.enabled') : t('c.disabled')} />
          </div>
        </div>
      )}
      {tab === 1 && (
        <div className="form-grid">
          <label className="field">
            <span>
              {t('dest.pin')} ({t('c.optional')})
            </span>
            <input value={pin} onChange={(e) => setPin(e.target.value.trim())} maxLength={32} placeholder={initial?.config.has_pin ? '••••••' : ''} disabled={clearPin} />
            {initial?.config.has_pin && <small className="muted">{t('dest.pin.keep')}</small>}
          </label>
          {initial?.config.has_pin && (
            <div className="field">
              <Switch checked={clearPin} onChange={setClearPin} label={t('dest.pin.remove')} />
            </div>
          )}
          <div className="field full">
            <span>{t('dest.allowedDevices')}</span>
            <small className="muted">{t('dest.allowedDevices.help')}</small>
            <div className="check-list">
              {devices.length === 0 && <span className="muted small-text">{t('dev.empty')}</span>}
              {devices.map((d) => (
                <label key={d.fingerprint} className="check">
                  <input type="checkbox" checked={cfg.allowed_devices.includes(d.fingerprint)} onChange={() => toggle('allowed_devices', d.fingerprint)} />
                  {d.alias} <span className="muted small-text">{d.device_model}</span>
                </label>
              ))}
            </div>
          </div>
        </div>
      )}
      {tab === 2 && (
        <div className="form-grid">
          <div className="field full">
            <span>{t('dest.allowedTypes')}</span>
            <small className="muted">{t('dest.allowedTypes.help')}</small>
            <div className="check-list inline">
              {TYPES.map((x) => (
                <label key={x} className="check">
                  <input type="checkbox" checked={cfg.allowed_types.includes(x)} onChange={() => toggle('allowed_types', x)} />
                  {t('type.' + x)}
                </label>
              ))}
            </div>
          </div>
          <label className="field">
            <span>{t('dest.maxSize')}</span>
            <input type="number" min={0} value={Math.round(cfg.max_file_size / MB)} onChange={(e) => c('max_file_size', Math.max(0, Number(e.target.value)) * MB)} />
            <small className="muted">{t('dest.zeroNone')}</small>
          </label>
          <label className="field">
            <span>{t('dest.quota')}</span>
            <input type="number" min={0} step="0.1" value={Math.round((cfg.quota_bytes / GB) * 10) / 10} onChange={(e) => c('quota_bytes', Math.round(Math.max(0, Number(e.target.value)) * GB))} />
            <small className="muted">{t('dest.zeroNone')}</small>
          </label>
          <label className="field">
            <span>{t('dest.sort')}</span>
            <select value={cfg.sort_rule} onChange={(e) => c('sort_rule', e.target.value)}>
              {SORTS.map((s) => (
                <option key={s} value={s}>
                  {t('dest.sort.' + s)}
                </option>
              ))}
            </select>
          </label>
          <label className="field">
            <span>{t('dest.duplicates')}</span>
            <select value={cfg.duplicate_strategy ?? ''} onChange={(e) => c('duplicate_strategy', e.target.value || null)}>
              <option value="">{t('dest.dup.global')}</option>
              {['rename', 'skip_identical', 'ask', 'overwrite'].map((s) => (
                <option key={s} value={s}>
                  {t('dup.' + s)}
                </option>
              ))}
            </select>
          </label>
          <div className="field full">
            <Switch checked={cfg.hash_files} onChange={(v) => c('hash_files', v)} label={t('dest.hash')} />
          </div>
        </div>
      )}
      {tab === 3 && initial && (
        <div className="form-grid">
          <div className="field full">
            <span>{t('dest.fingerprint')}</span>
            <div className="mono-row">
              <code className="mono">{initial.fingerprint}</code>
              <CopyText text={initial.fingerprint} />
            </div>
          </div>
          <label className="field">
            <span>{t('dest.deviceType')}</span>
            <select value={cfg.device_type} onChange={(e) => c('device_type', e.target.value)}>
              {['server', 'desktop', 'headless', 'mobile', 'web'].map((x) => (
                <option key={x}>{x}</option>
              ))}
            </select>
          </label>
          <label className="field">
            <span>{t('dest.deviceModel')}</span>
            <input value={cfg.device_model} maxLength={40} onChange={(e) => c('device_model', e.target.value)} />
          </label>
          <div className="field full">
            <button className="danger" onClick={regenerate}>
              {t('dest.regenerate')}
            </button>
          </div>
        </div>
      )}
    </Modal>
  )
}
