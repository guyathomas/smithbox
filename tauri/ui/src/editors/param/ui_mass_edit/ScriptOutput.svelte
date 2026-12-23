<!-- What the last script of the view did, or why it did nothing. -->
<script lang="ts">
  import { t } from '$lib/kit'
  import Section from './Section.svelte'
  import type { MassEditPage } from './state.svelte'

  let { page, tip }: { page: MassEditPage; tip: string } = $props()
</script>

<Section title={t('PARAM_MassEdit_Header_Output')} {tip}>
  <p class={['kit-selectable', { failed: page.output?.failed }]} role="status" aria-busy={page.running}>
    {page.output?.text ?? ''}
  </p>
</Section>

<style>
  p {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .failed {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
