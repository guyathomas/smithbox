<script lang="ts">
  import { Section, t } from '$lib/kit'
  import type { FullModSummary } from '../../../bindings/ed-tools/full_mod'
  let { summary }: { summary: FullModSummary } = $props()
</script>

<Section title={t('PARAM_ProjectMerge_Summary_Header')} tip={t('PARAM_ProjectMerge_Summary_Header_TT')}>
  <p role="status">
    {t(
      'PARAM_AutoMerge_Summary_Conflicts_Resolved_Unresolved',
      summary.conflicts,
      summary.conflicts - summary.unresolved,
      summary.unresolved,
    )}
  </p>
  <div class="summary">
    <span>{t('PARAM_ProjectMerge_Files_Scanned', summary.scanned)}</span>
    <span>{t('PARAM_ProjectMerge_Unique_Files_to_Copy', summary.copy)}</span>
    <span>{t('PARAM_ProjectMerge_Identical_Duplicate_Files', summary.identical)}</span>
    <span>{t('PARAM_ProjectMerge_Binder_Files_to_Merge', summary.binder)}</span>
    <span>{t('PARAM_ProjectMerge_Gparam_Files_to_Merge', summary.gparam)}</span>
    <span>{t('PARAM_ProjectMerge_Emevd_Files_to_Merge', summary.emevd)}</span>
    <span>{t('PARAM_ProjectMerge_Esd_Files_to_Merge', summary.esd)}</span>
    <span>{t('PARAM_ProjectMerge_Regulation_Merges', summary.regulation)}</span>
    <span>{t('PARAM_ProjectMerge_Ignored_Metadata_Files', summary.ignored)}</span>
    <span>{summary.conflict} whole-file conflicts</span>
  </div>
  {#if summary.warnings}
    <p class="hint">{t('PARAM_ProjectMerge_Warnings_Header_TT', summary.warnings)} · See Output files and warnings.</p>
  {/if}
</Section>

<style>
  p {
    margin: 0;
  }
  .summary {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(12rem, 1fr));
    gap: 0.2rem;
  }
  .hint {
    color: var(--kit-muted);
  }
</style>
