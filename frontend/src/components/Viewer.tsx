import { useEffect, useState } from 'react'
import { createPortal } from 'react-dom'
import { ChevronLeft, ChevronRight, Download, Info, Trash2, X } from 'lucide-react'
import { get, q } from '../api'
import { t } from '../i18n'
import { bytes, date } from '../format'
import { useOverlay } from '../hooks'
import { deletePaths } from './fileActions'
import { Modal } from './ui'

export type ViewItem = { path: string; name: string; kind: string; size: number; received_at?: string; taken_at?: string | null; sender?: string | null }

// Formats browsers can display natively.
const IMG_OK = /\.(jpe?g|png|gif|webp|bmp|avif|svg)$/i
const VIDEO_OK = /\.(mp4|m4v|webm|mov|ogv)$/i

export function Viewer({ items, index, onIndex, onClose, onDeleted }: { items: ViewItem[]; index: number; onIndex: (i: number) => void; onClose: () => void; onDeleted?: (path: string) => void }) {
  const item = items[index]
  useOverlay(onClose)
  const [info, setInfo] = useState(false)
  const [props, setProps] = useState<any>(null)
  const [imgFailed, setImgFailed] = useState(false)

  useEffect(() => {
    setImgFailed(false)
    setProps(null)
    if (info) get('/fs/props' + q({ path: item.path })).then(setProps).catch(() => {})
  }, [item.path, info])

  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      if (info) return
      if (e.key === 'ArrowRight' && index < items.length - 1) onIndex(index + 1)
      if (e.key === 'ArrowLeft' && index > 0) onIndex(index - 1)
    }
    window.addEventListener('keydown', k)
    return () => window.removeEventListener('keydown', k)
  }, [index, items.length, info, onIndex])

  // Swipe sideways to browse, down to close. Two fingers are left to the zoom.
  const [touch, setTouch] = useState<{ x: number; y: number } | null>(null)

  const raw = '/api/fs/raw' + q({ path: item.path })
  const isVideo = item.kind === 'video'
  const native = isVideo ? VIDEO_OK.test(item.name) : IMG_OK.test(item.name)

  const remove = async () => {
    if (await deletePaths([item.path])) {
      onClose()
      onDeleted?.(item.path)
    }
  }

  return createPortal(
    <div
      className="viewer"
      role="dialog"
      aria-modal="true"
      aria-label={item.name}
      onTouchStart={(e) => setTouch(e.touches.length === 1 && (window.visualViewport?.scale ?? 1) < 1.05 ? { x: e.touches[0].clientX, y: e.touches[0].clientY } : null)}
      onTouchEnd={(e) => {
        if (!touch || info) return
        const dx = e.changedTouches[0].clientX - touch.x
        const dy = e.changedTouches[0].clientY - touch.y
        if (dy > 110 && Math.abs(dx) < dy / 2) onClose()
        else if (dx < -60 && index < items.length - 1) onIndex(index + 1)
        else if (dx > 60 && index > 0) onIndex(index - 1)
        setTouch(null)
      }}
    >
      <div className="viewer-bar">
        <button onClick={onClose} aria-label={t('c.close')}>
          <X size={24} />
        </button>
        <div className="viewer-title">
          <div>{item.name}</div>
          <div className="muted">
            {index + 1} / {items.length} · {bytes(item.size)}
          </div>
        </div>
        <span style={{ width: 44 }} />
      </div>
      <div className="viewer-stage">
        {index > 0 && (
          <button className="viewer-nav left" onClick={() => onIndex(index - 1)} aria-label={t('c.previous')}>
            <ChevronLeft size={32} />
          </button>
        )}
        {isVideo && native ? (
          <video key={item.path} src={raw} controls autoPlay playsInline preload="metadata" />
        ) : !isVideo && native && !imgFailed ? (
          <img key={item.path} src={raw} alt={item.name} onError={() => setImgFailed(true)} />
        ) : (
          <div className="viewer-fallback">
            <img src={'/api/fs/thumb' + q({ path: item.path, size: 'l' })} alt="" onError={(e) => ((e.target as HTMLImageElement).style.display = 'none')} />
            <p>{t('media.noPreview')}</p>
          </div>
        )}
        {index < items.length - 1 && (
          <button className="viewer-nav right" onClick={() => onIndex(index + 1)} aria-label={t('c.next')}>
            <ChevronRight size={32} />
          </button>
        )}
        {info && (
          <Modal title={t('media.exif')} onClose={() => setInfo(false)}>
            <dl className="props">
              {item.taken_at && (
                <>
                  <dt>{t('media.taken')}</dt>
                  <dd>{date(item.taken_at)}</dd>
                </>
              )}
              {item.received_at && (
                <>
                  <dt>{t('media.received')}</dt>
                  <dd>
                    {date(item.received_at)} {item.sender ? `— ${item.sender}` : ''}
                  </dd>
                </>
              )}
              {props?.media &&
                Object.entries(props.media).map(([k, v]) => (
                  <span key={k} className="contents">
                    <dt>{k === 'taken_at' ? t('media.taken') : k}</dt>
                    <dd>{k === 'gps' ? `${(v as any).lat}, ${(v as any).lon}` : k === 'taken_at' ? date(v as string) : String(v)}</dd>
                  </span>
                ))}
              {props && (
                <>
                  <dt>{t('ex.modified')}</dt>
                  <dd>{date(props.modified)}</dd>
                  <dt>{t('c.path')}</dt>
                  <dd className="mono small-text">{props.path}</dd>
                </>
              )}
            </dl>
          </Modal>
        )}
      </div>
      <div className="viewer-bar bottom">
        <a className="button" href={'/api/fs/download' + q({ path: item.path })}>
          <Download size={20} /> {t('c.download')}
        </a>
        <button onClick={() => setInfo(true)}>
          <Info size={20} /> {t('c.details')}
        </button>
        {onDeleted && (
          <button onClick={remove}>
            <Trash2 size={20} /> {t('c.delete')}
          </button>
        )}
      </div>
    </div>,
    document.body,
  )
}
