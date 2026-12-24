<!-- Another name for an export and its file. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import type { ProjectApi } from '$lib/api'
  import { Dialog, t, TextField } from '$lib/kit'
  import type { StoredTexts } from '../../../bindings/ed-text/tools'

  interface Props {
    api: ProjectApi
    stored: StoredTexts
    onrenamed: (path: string) => void
    onclose: () => void
  }

  let { api, stored, onrenamed, onclose }: Props = $props()

  let open = $state(true)
  let name = $state(untrack(() => stored.name))
  $effect(() => {
    if (!open) onclose()
  })
</script>

<Dialog
  bind:open
  title={t('TEXT_DataTransfer_Rename_Popup')}
  apply={t('TEXT_DataTransfer_Rename_Apply')}
  cancel={t('TEXT_DataTransfer_Rename_Cancel')}
  blocked={!name.trim() && t('TEXT_DataTransfer_Rename_Empty')}
  onapply={async () => onrenamed(await api.startTask('text/exports/rename', { path: stored.path, name }).done)}
>
  <TextField value={name} label={t('TEXT_DataTransfer_Column_Name')} oncommit={(text) => void (name = text)} />
</Dialog>
