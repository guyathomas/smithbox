<!-- Writes the unsaved files of a kind, or drops the changes. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, t } from '$lib/kit'
  import { saveWith } from '$lib/shell'
  import type { MapListFileKind } from '../../../bindings/ed-maptools/list_files'
  import { run } from '../ui/shared.svelte'

  interface Props {
    kind: MapListFileKind
    /** The one whose changes are dropped. Left out: all. */
    path?: string
    unsaved: boolean
    /** Drops what is unsaved, and reads what couldn't be read again. */
    onrevert?: () => Promise<unknown>
  }

  let { kind, path, unsaved, onrevert }: Props = $props()

  const api = useProject()
  const nothing = $derived(!unsaved && t('MAPLST_Nothing_Unsaved'))

  const save = () => saveWith(api.id, () => api.startTask('map/list-files/save', { kind }).done)
  async function revert() {
    await api.call('map/list-files/revert', { kind, path: path ?? null })
    await onrevert?.()
  }
</script>

<div class="actions">
  <Button disabled={nothing} tip={t('MAPLST_Save_TT')} onclick={() => run(save())}>{t('MAPLST_Save')}</Button>
  <Button
    disabled={nothing}
    tip={t(path === undefined ? 'MAPLST_Revert_All_TT' : 'MAPLST_Revert_TT')}
    onclick={() => run(revert())}
  >
    {t('MAPLST_Revert')}
  </Button>
</div>

<style>
  .actions {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    gap: 0.3rem;
  }
</style>
