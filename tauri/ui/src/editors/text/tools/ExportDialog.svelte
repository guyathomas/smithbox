<!-- Asks for the name of an export from a menu (`TextExporterModal.cs`). -->
<script lang="ts">
  import { resource, type ProjectApi } from '$lib/api'
  import { Dialog, t, TextField } from '$lib/kit'
  import { write, type What } from './actions'

  let { api, view, what, onclose }: { api: ProjectApi; view: number; what: What; onclose: () => void } = $props()

  let open = $state(true)
  $effect(() => {
    if (!open) onclose()
  })
  const auto = resource(() => api.call('text/export/name', { view, ...what }))
  let typed = $state<string>()
  const name = $derived(typed ?? auto.value?.name ?? '')
</script>

<Dialog
  bind:open
  title={t('TEXT_Exporter_Modal_Name')}
  apply={t('TEXT_Exporter_Modal_Action_Export')}
  cancel={t('TEXT_Exporter_Modal_Action_Close')}
  blocked={auto.value?.problem ?? (!name.trim() && t('TEXT_Exporter_Log_Filename_Empty'))}
  onapply={async () => (await write(api, view, what, name)) !== null}
>
  <label>
    <span>{t('TEXT_Exporter_Header_Filename')}</span>
    <TextField value={name} label={t('TEXT_Exporter_Header_Filename')} oncommit={(text) => void (typed = text)} />
  </label>
</Dialog>

<style>
  label {
    display: grid;
    grid-template-columns: auto 1fr;
    align-items: baseline;
    gap: 0.5rem;
  }
</style>
