<!-- Writes and runs scripts (`MassEditToolMenu.DisplayCommandPalette`). -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, ErrorPanel, t } from '$lib/kit'
  import { useView } from '$lib/shell'
  import QuickCommands from './QuickCommands.svelte'
  import ScriptInput from './ScriptInput.svelte'
  import ScriptOutput from './ScriptOutput.svelte'
  import Section from './Section.svelte'
  import type { MassEditPage } from './state.svelte'
  import TemplateChoice from './TemplateChoice.svelte'
  import { chosenOf, templatesOf } from './templates'

  let { page }: { page: MassEditPage } = $props()

  const api = useProject()
  const view = useView()
  const templates = templatesOf(api)
  const template = $derived(chosenOf(templates.value, page.template))
  const busy = $derived(page.running && t('PARAM_MassEdit_Running'))

  let commands = $state<ReturnType<typeof QuickCommands>>()
</script>

<p class="intro">{t('PARAM_MassEdit_Command_Palette_TT')}</p>
<ScriptInput {api} {page} title={t('PARAM_MassEdit_Header_Input')} tip={t('PARAM_MassEdit_Header_Input_TT')} />
<div class="buttons">
  <Button
    disabled={busy}
    tip={t('PARAM_MassEdit_Action_Apply_Script_TT')}
    onclick={() => page.run(api, view.view, 'apply')}
  >
    {t('PARAM_MassEdit_Action_Apply_Script')}
  </Button>
  <Button
    disabled={busy}
    tip={t('PARAM_MassEdit_Action_Preview_Script_TT')}
    onclick={() => page.run(api, view.view, 'preview')}
  >
    {t('PARAM_MassEdit_Action_Preview_Script')}
  </Button>
  <Button tip={t('PARAM_MassEdit_Action_Clear_Script_TT')} onclick={() => (page.input = '')}>
    {t('PARAM_MassEdit_Action_Clear_Script')}
  </Button>
  <Button
    tip={t('PARAM_MassEdit_Action_Add_Quick_Command_TT')}
    onclick={() => page.input.trim() && commands?.add(page.input)}
  >
    {t('PARAM_MassEdit_Action_Add_Quick_Command')}
  </Button>
</div>

<QuickCommands bind:this={commands} {page} {busy} run={(script) => page.run(api, view.view, 'apply', script)} />

<Section
  title={t('PARAM_MassEdit_Header_Templates')}
  tip={t('PARAM_MassEdit_Header_Templates_TT')}
  bind:open={page.showTemplates}
>
  {#if page.showTemplates}
    {#if templates.error}<ErrorPanel compact error={templates.error} onretry={templates.refresh} />{/if}
    <TemplateChoice scripts={templates.value} chosen={template} onchoose={(script) => (page.template = script)} />
    <div>
      <Button
        disabled={!template}
        tip={t('PARAM_MassEdit_Action_Load_Script_TT')}
        onclick={() => template && (page.input = template.text)}
      >
        {t('PARAM_MassEdit_Action_Load_Script')}
      </Button>
    </div>
  {/if}
</Section>

<ScriptOutput {page} tip={t('PARAM_MassEdit_Header_Output_Command_Palette')} />

<style>
  .intro {
    margin: 0.4rem 0.5rem 0.2rem;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
    padding: 0 0.5rem 0.4rem;
  }
</style>
