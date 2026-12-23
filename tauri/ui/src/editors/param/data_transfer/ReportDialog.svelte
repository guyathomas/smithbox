<!-- For an import or export that no page shows. -->
<script lang="ts">
  import { Dialog, t } from '$lib/kit'
  import type { TransferReport } from '../../../bindings/ed-param/data_transfer'
  import Report from './Report.svelte'

  let { report, onclose }: { report: TransferReport; onclose: () => void } = $props()

  let open = $state(true)
  $effect(() => {
    if (!open) onclose()
  })
</script>

<Dialog bind:open title={t('PARAM_DataTransfer_Header_Result')}><Report {report} /></Dialog>
