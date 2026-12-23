<!-- Where a script is written, with the menu that writes commands (`MassEditUtils.MassEditHeader`). -->
<script lang="ts">
  import type { ProjectApi } from '$lib/api'
  import { t, TextArea } from '$lib/kit'
  import Autofill from './Autofill.svelte'
  import Section from './Section.svelte'
  import type { MassEditPage } from './state.svelte'

  let { api, page, title, tip }: { api: ProjectApi; page: MassEditPage; title: string; tip: string } = $props()

  let field = $state<ReturnType<typeof TextArea>>()

  export function focus() {
    field?.focus()
  }
</script>

<Section {title} {tip}>
  {#snippet start()}
    <Autofill {api} part="Command" onfill={(text) => void (page.input += text)} />
  {/snippet}
  <TextArea
    bind:this={field}
    value={page.input}
    oncommit={(text) => void (page.input = text)}
    label={title}
    placeholder={t('PARAM_MassEdit_Menu_Hint')}
    rows={6}
  />
</Section>
