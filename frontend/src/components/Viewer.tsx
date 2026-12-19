import { useEffect, useState } from 'react'
import { ChevronLeft, ChevronRight, Download, Info, X } from 'lucide-react'
import { get, q } from '../api'
import { t } from '../i18n'
import { bytes, date } from '../format'

export type ViewItem = { path: string; name: string; kind: string; size: number; received_at?: string; taken_at?: string | null; sender?: string | null }

// Formats browsers can display natively.
const IMG_OK = /\.(jpe?g|png|gif|webp|bmp|avif|svg)$/i
const VIDEO_OK = /\.(mp4|m4v|webm|mov|ogv)$/i

export function Viewer({ items, index, onIndex, onClose }: { items: ViewItem[]; index: number; onIndex: (i: number) => void; onClose: () => void }) {
  const item = items[index]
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
      if (e.key === 'Escape') onClose()
      if (e.key === 'ArrowRight' && index < items.length - 1) onIndex(index + 1)
      if (e.key === 'ArrowLeft' && index > 0) onIndex(index - 1)
    }
    window.addEventListener('keydown', k)
    return () => window.removeEventListener('keydown', k)
  }, [index, items.length, onClose, onIndex])

  // Swipe on touch screens.
  const [touchX, setTouchX] = useState<number | null>(null)

  const raw = '/api/fs/raw' + q({ path: item.path })
  const isVideo = item.kind === 'video'
  const native = isVideo ? VIDEO_OK.test(item.name) : IMG_OK.test(item.name)

  return (
    <div
      className="viewer"
      onTouchStart={(e) => setTouchX(e.touches[0].clientX)}
      onTouchEnd={(e) => {
        if (touchX === null) return
        const dx = e.changedTouches[0].clientX - touchX
        if (dx < -60 && index < items.length - 1) onIndex(index + 1)
        if (dx > 60 && index > 0) onIndex(index - 1)
        setTouchX(null)
      }}
    >
      <div className="viewer-top">
        <span className="viewer-title">
          {item.name} <span className="muted">· {bytes(item.size)} · {index + 1}/{items.length}</span>
        </span>
        <a className="icon-btn" href={'/api/fs/download' + q({ path: item.path })} title={t('c.download')}>
          <Download size={20} />
        </a>
        <button className="icon-btn" onClick={() => setInfo(!info)} title={t('media.exif')}>
          <Info size={20} />
        </button>
        <button className="icon-btn" onClick={onClose} title={t('c.close')}>
          <X size={22} />
        </button>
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
          <aside className="viewer-info">
            <h4>{t('media.exif')}</h4>
            <dl>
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
          </aside>
        )}
      </div>
    </div>
  )
}
