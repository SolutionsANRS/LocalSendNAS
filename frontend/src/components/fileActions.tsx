import { downloadPost, get, post, q } from '../api'
import { t } from '../i18n'
import { confirmDialog, toastError } from './ui'

const parentOf = (p: string) => p.replace(/[\\/][^\\/]*$/, '') || '/'

/** Asks, saying truthfully whether a recycle bin will keep the files, then deletes. */
export async function deletePaths(paths: string[]): Promise<boolean> {
  let recycle = false
  try {
    const parents = [...new Set(paths.map(parentOf))]
    const r = await Promise.all(parents.slice(0, 20).map((path) => get<{ recycle_bin: boolean }>('/fs/list' + q({ path, limit: 1 }))))
    recycle = parents.length <= 20 && r.every((x) => x.recycle_bin)
  } catch {
    /* unknown: announce the deletion as permanent */
  }
  const ok = await confirmDialog(t('ex.deleteConfirm', { n: paths.length }), <p className={recycle ? '' : 'err-text'}>{recycle ? t('ex.deleteRecycle') : t('ex.deletePermanent')}</p>, { danger: true, ok: t('c.delete') })
  if (!ok) return false
  try {
    await post('/fs/delete', { paths, recycle: true })
    return true
  } catch (e) {
    toastError(e)
    return false
  }
}

export async function downloadPaths(items: { path: string; is_dir?: boolean }[]) {
  if (items.length === 1 && !items[0].is_dir) {
    window.location.href = '/api/fs/download' + q({ path: items[0].path })
    return
  }
  try {
    await downloadPost('/fs/zip', { paths: items.map((e) => e.path) }, 'localsendnas.zip')
  } catch (e) {
    toastError(e)
  }
}
