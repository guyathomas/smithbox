<!-- The CSV to import. One that is too long for a text area stays out of it. -->
<script lang="ts">
  import { platform } from '$lib/api'
  import { Button, t, TextArea } from '$lib/kit'
  import { report } from '$lib/shell'
  import { SHOWN_BYTES, sizeText, type CsvDraft } from './state.svelte'

  let { draft }: { draft: CsvDraft } = $props()

  async function paste() {
    draft.text = (await platform.readClipboard()) ?? ''
  }
</script>

{#if draft.text.length > SHOWN_BYTES}
  <p>{t('PARAM_DataTransfer_Input_Too_Long', sizeText(draft.text.length))}</p>
{:else}
  <TextArea
    value={draft.text}
    rows={12}
    wrap="off"
    label={t('PARAM_DataTransfer_Header_CSV_Input')}
    oncommit={(text) => void (draft.text = text)}
  />
{/if}
<div class="buttons">
  <Button tip={t('PARAM_MassEdit_Action_Paste_Clipboard_TT')} onclick={() => void paste().catch(report)}>
    {t('PARAM_MassEdit_Action_Paste_Clipboard')}
  </Button>
  <Button disabled={!draft.text} onclick={() => (draft.text = '')}>{t('PARAM_DataTransfer_Clear_Input')}</Button>
</div>

<style>
  p {
    margin: 0;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
</style>
