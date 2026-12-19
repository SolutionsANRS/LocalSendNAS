import { Ban, Check, CircleAlert, Clock, Download } from 'lucide-react'
import { bytes, relative } from '../format'
import { files, t } from '../i18n'
import { Row, statusKind } from './ui'

const ICONS = { ok: Check, info: Download, warn: Clock, err: CircleAlert, neutral: Ban }

export type TransferLine = { id: string; destination_alias: string; sender_alias: string; status: string; file_count: number; total_size: number; created_at: string; file_names?: string[] }

/** A transfer as one tappable line; the status is written out unless all went well. */
export function TransferRow({ r, onClick }: { r: TransferLine; onClick: () => void }) {
  const kind = statusKind(r.status)
  const Icon = ICONS[kind]
  return (
    <Row
      onClick={onClick}
      tone={kind}
      icon={<Icon size={18} aria-label={t('tr.status.' + r.status)} />}
      title={r.sender_alias}
      sub={
        <>
          {r.status !== 'completed' && `${t('tr.status.' + r.status)} · `}
          {r.file_count === 1 && r.file_names?.[0] ? r.file_names[0] : files(r.file_count)} · {bytes(r.total_size)}
        </>
      }
      value={<span className="small-text">{relative(r.created_at)}</span>}
    />
  )
}
