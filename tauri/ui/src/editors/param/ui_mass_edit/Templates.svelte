<!-- Writes scripts to use again (`MassEditToolMenu.DisplayTemplateMenu`). They are files of the project. -->
<script lang="ts">
  import { platform, useProject } from '$lib/api'
  import { Button, ErrorPanel, t, TextArea, TextField, tooltip } from '$lib/kit'
  import { report } from '$lib/shell'
  import Section from './Section.svelte'
  import type { MassEditPage } from './state.svelte'
  import TemplateChoice from './TemplateChoice.svelte'
  import { chosenOf, templatesOf } from './templates'

  let { page }: { page: MassEditPage } = $props()

  const api = useProject()
  const templates = templatesOf(api)
  const template = $derived(chosenOf(templates.value, page.template))

  let error = $state.raw<unknown>()
  let saving = $state(false)

  async function save() {
    if (saving) return
    saving = true
    error = undefined
    try {
      await api.startTask('param/scripts/save', $state.snapshot(page.draft)).done
      templates.refresh()
    } catch (reason) {
      error = reason
    } finally {
      saving = false
    }
  }

  function clear() {
    page.draft = { name: '', text: '' }
    error = undefined
  }

  const openFolder = () => void api.startTask('param/scripts/folder').done.then(platform.openFolder).catch(report)
</script>

<p class="intro">{t('PARAM_MassEdit_Template_Hint')}</p>
<Section title={t('PARAM_MassEdit_Template_Header_Existing')} tip={t('PARAM_MassEdit_Template_Header_Existing_TT')}>
  {#if templates.error}<ErrorPanel compact error={templates.error} onretry={templates.refresh} />{/if}
  <TemplateChoice scripts={templates.value} chosen={template} onchoose={(script) => (page.template = script)} />
  <div class="buttons">
    <Button
      disabled={!template}
      tip={t('PARAM_MassEdit_Action_Edit_Template_Script_TT')}
      onclick={() => template && (page.draft = { name: template.file, text: template.text })}
    >
      {t('PARAM_MassEdit_Action_Edit_Template_Script')}
    </Button>
    <Button tip={t('PARAM_MassEdit_Action_Update_Template_List_TT')} onclick={templates.refresh}>
      {t('PARAM_MassEdit_Action_Update_Template_List')}
    </Button>
    <Button tip={t('PARAM_MassEdit_Action_Open_Template_Folder_TT')} onclick={openFolder}>
      {t('PARAM_MassEdit_Action_Open_Template_Folder')}
    </Button>
  </div>
</Section>

<Section title={t('PARAM_MassEdit_Header_Template_Contents')} tip={t('PARAM_MassEdit_Header_Template_Contents_TT')}>
  <TextArea
    value={page.draft.text}
    oncommit={(text) => void (page.draft.text = text)}
    label={t('PARAM_MassEdit_Header_Template_Contents')}
    rows={10}
  />
</Section>

<Section title={t('PARAM_MassEdit_Header_New_Template')} tip={t('PARAM_MassEdit_Header_New_Template_TT')}>
  <TextField
    value={page.draft.name}
    oncommit={(name) => void (page.draft.name = name)}
    label={t('PARAM_MassEdit_Input_New_Template')}
    placeholder={t('PARAM_MassEdit_Input_New_Template')}
    {@attach tooltip(t('PARAM_MassEdit_Input_New_Template_TT'))}
  />
  {#if error}<ErrorPanel compact {error} />{/if}
  <div class="buttons">
    <Button disabled={saving} tip={t('PARAM_MassEdit_Action_Save_Script_TT')} onclick={save}>
      {t('PARAM_MassEdit_Action_Save_Script')}
    </Button>
    <Button tip={t('PARAM_MassEdit_Action_Clear_Script_TT')} onclick={clear}>
      {t('PARAM_MassEdit_Action_Clear_Script')}
    </Button>
  </div>
</Section>

<style>
  .intro {
    margin: 0.4rem 0.5rem 0.2rem;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }
</style>
