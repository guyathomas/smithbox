<!-- What an import, an export or an edit did. -->
<script lang="ts">
  import { t } from '$lib/kit'
  import type { TransferReport } from '../../../bindings/ed-param/data_transfer'

  let { report }: { report: TransferReport } = $props()
</script>

<div class="report kit-selectable">
  <p role="status">{report.message}</p>
  {#if report.notes.length}
    <ul>
      {#each report.notes as note, index (index)}<li>{note}</li>{/each}
    </ul>
  {/if}
  {#if report.files.length}
    <p class="warning">{t('PARAM_DataTransfer_Files_Left_Out', report.files.length)}</p>
    <ul>
      {#each report.files as { file, kind, message }, index (index)}
        <li>{kind === 'NoParam' ? message : `${file}: ${message}`}</li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .report {
    overflow-wrap: anywhere;
  }

  p {
    margin: 0 0 0.3rem;
  }

  ul {
    max-height: 14rem;
    margin: 0 0 0.3rem;
    padding-left: 0.8rem;
    overflow: auto;
    list-style: none;
  }

  /* A folder can have thousands of files */
  li {
    content-visibility: auto;
    contain-intrinsic-size: auto 1.3rem;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
