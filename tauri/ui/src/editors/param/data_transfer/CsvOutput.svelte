<!-- An export to read and copy. One that is too long for a text area can only be copied or saved, as it was made. -->
<script lang="ts">
  import { platform, type ProjectApi } from '$lib/api'
  import { Button, ErrorPanel, Progress, t, TextArea } from '$lib/kit'
  import { report } from '$lib/shell'
  import { saveKept } from './actions'
  import { sizeText, type Output } from './state.svelte'

  let { api, output }: { api: ProjectApi; output: Output } = $props()

  const csv = $derived(output.result)
  const kept = $derived(csv?.kept ?? null)

  async function copy() {
    if (csv?.text != null) await platform.writeClipboard(csv.text)
    else if (kept !== null) await api.startTask('param/csv/copy-kept', { kept }).done
  }
</script>

{#if output.running}
  <Progress
    value={output.at?.progress ?? null}
    label={t('PARAM_DataTransfer_Header_Export_CSV')}
    oncancel={() => output.cancel()}
  />
{:else if output.error}
  <ErrorPanel error={output.error} />
{:else if csv}
  <p role="status">{t('PARAM_DataTransfer_Output_Size', output.name, csv.rows, sizeText(csv.bytes))}</p>
  {#each csv.notes as note, index (index)}<p>{note}</p>{/each}
  {#if csv.text === null}
    <p class="warning">{t('PARAM_DataTransfer_Output_Too_Long')}</p>
  {:else}
    <TextArea value={csv.text} readonly rows={14} wrap="off" label={t('PARAM_DataTransfer_Header_Export_Output')} />
  {/if}
{/if}
<div class="buttons">
  <Button
    tip={t('PARAM_DataTransfer_Action_Copy_to_Clipboard_TT')}
    disabled={!csv}
    onclick={() => void copy().catch(report)}
  >
    {t('PARAM_DataTransfer_Action_Copy_to_Clipboard')}
  </Button>
  {#if kept !== null}
    <Button
      tip={t('PARAM_DataTransfer_Action_Export_to_File_TT')}
      onclick={() => void saveKept(api, kept).catch(report)}
    >
      {t('PARAM_DataTransfer_Action_Export_to_File')}
    </Button>
  {/if}
</div>

<style>
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
</style>
