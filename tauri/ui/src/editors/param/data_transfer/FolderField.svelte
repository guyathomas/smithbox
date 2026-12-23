<!-- The folder of an import or export of many params. -->
<script lang="ts">
  import { platform } from '$lib/api'
  import { Button, t, TextField } from '$lib/kit'
  import { report } from '$lib/shell'
  import { pickFolder } from './actions'
  import Section from './Section.svelte'

  interface Props {
    kind: 'Import' | 'Export'
    value: string
    onchange: (folder: string) => void
  }

  let { kind, value, onchange }: Props = $props()

  const title = $derived(t(`PARAM_DataTransfer_Header_${kind}_Directory`))

  async function pick() {
    const title = kind === 'Import' ? 'Dialog_Select_Import_Destination' : 'Dialog_Select_Export_Destination'
    const folder = await pickFolder(`param-csv-${kind.toLowerCase()}`, `PARAM_DataTransfer_${title}`, value)
    if (folder !== null) onchange(folder)
  }
</script>

<Section {title} tip={t(`PARAM_DataTransfer_Header_${kind}_Directory_TT`)}>
  <!-- Explorer copies a path with quotation marks around it -->
  <TextField
    {value}
    label={title}
    placeholder={t(`PARAM_DataTransfer_${kind}_Dir_Hint`)}
    oncommit={(text) => onchange(text.trim().replace(/^"(.*)"$/, '$1'))}
  />
  <div class="buttons">
    <Button tip={t(`PARAM_DataTransfer_Action_Set_${kind}_Directory_TT`)} onclick={() => void pick().catch(report)}>
      {t(`PARAM_DataTransfer_Action_Set_${kind}_Directory`)}
    </Button>
    <Button
      tip={t(`PARAM_DataTransfer_Action_Open_${kind}_Directory_TT`)}
      disabled={!value}
      onclick={() => void platform.openFolder(value).catch(report)}
    >
      {t(`PARAM_DataTransfer_Action_Open_${kind}_Directory`)}
    </Button>
  </div>
</Section>

<style>
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
</style>
