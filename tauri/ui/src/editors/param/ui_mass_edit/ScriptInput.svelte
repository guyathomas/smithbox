<!-- Where a script is written, with the menu that writes commands (`MassEditUtils.MassEditHeader`). -->
<script lang="ts">
  import type { ProjectApi } from '$lib/api'
  import { t, TextArea } from '$lib/kit'
  import Autofill from './Autofill.svelte'
  import Section from './Section.svelte'
  import type { MassEditPage } from './state.svelte'

  let { api, page, title, tip }: { api: ProjectApi; page: MassEditPage; title: string; tip: string } = $props()

  let field = $state<ReturnType<typeof TextArea>>()
  let menu = $state<ReturnType<typeof Autofill>>()

  export function focus() {
    field?.focus()
  }

  /** Opens the menu that writes a command. One that was begun takes the place of what is written once it is complete. */
  export function autofill(begun: string) {
    void menu?.show(begun)
  }

  function fill(text: string, begun: string) {
    if (begun) page.input = text
    // In the line of a comment it would be a part of that
    else page.input += /(^|[;\n])\s*##[^;\n]*$/.test(page.input) ? `\n${text}` : text
  }
</script>

<Section {title} {tip}>
  {#snippet start()}
    <Autofill bind:this={menu} {api} part="Command" onfill={fill} />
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
