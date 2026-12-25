<!-- Writes a model as an OBJ file (`ModelExportTool.cs`). -->
<script lang="ts">
  import { platform, resource } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, finishEdits, Section, Select, t, TextField } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import { isOf, run, useModels } from '../ui/shared.svelte'
  import FilePicker from './FilePicker.svelte'
  import Page from './Page.svelte'
  import { inOrder, type TransferForm } from './state.svelte'
  import TickList from './TickList.svelte'

  let { form }: { form: TransferForm } = $props()

  const { api, view } = useModels()
  const settings = settingsOf([
    'ModelExport_Output_Directory',
    'ModelExport_FlipUVs',
    'ModelExport_MirrorX',
    'ModelExport_MirrorY',
    'ModelExport_MirrorZ',
    'ModelExport_ForwardAxis',
    'ModelExport_UpAxis',
  ])
  const folder = $derived(settings.values.ModelExport_Output_Directory ?? '')

  const picking = $derived(form.objPicking)
  let round = $state(0)
  const answer = resource(
    () => {
      void [round, picking.round]
      return api.call('model/obj/source', { view: view.view })
    },
    // The shown model can have other meshes now
    { outdated: (event) => event.kind === 'doc-changed' && event.project === api.id },
  )
  const source = $derived(answer.value)
  const isShown = resource(async () => !!(await api.call('model/transfer/target', { view: view.view })), {
    outdated: (event) => isOf(event, api.id, view.view),
  })

  async function takeShown() {
    await api.call('model/obj/use-shown', { view: view.view })
    form.isListOpen = false
    round++
  }
  const pick = (file: number) =>
    void picking.run((options) => api.startTask('model/obj/pick', { view: view.view, file }, options))

  const meshes = $derived(
    (source?.meshes ?? []).map(({ material, vertices }, place) => ({
      place,
      text: t('MODEL_ModelExport_Flver_Mesh_Entry', place, material, vertices),
    })),
  )

  async function pickFolder() {
    const title = t('MODEL_ModelExport_Select_Output_Destination')
    const chosen = await platform.pickFolder({ title, ...(folder ? { folder } : {}) })
    if (chosen !== null) settings.set({ ModelExport_Output_Directory: chosen })
  }

  const job = $derived(form.objExporting)
  async function write(id: number) {
    finishEdits()
    form.objExported = ''
    let message = Promise.resolve('')
    const args = { view: view.view, id, without: inOrder(form.without.of(id)) }
    const failure = await job.run((options) => {
      const task = api.startTask('model/obj/export', args, options)
      message = task.done
      return task
    })
    if (!failure && !job.running) form.objExported = await message.catch(() => '')
  }

  const axes = ['PosX', 'NegX', 'PosY', 'NegY', 'PosZ', 'NegZ']
  const axisOptions = $derived(
    axes.map((axis, value) => ({ value: String(value), label: t(`MODEL_ModelExport_Axis_${axis}`) })),
  )
  const mirrors = ['X', 'Y', 'Z'] as const
</script>

{#snippet axis(key: 'ForwardAxis' | 'UpAxis')}
  {const text = $derived(`MODEL_ModelExport_${key}_Header`)}
  <span class="kit-cut">{t(text)}</span>
  <Select
    value={String(settings.values[`ModelExport_${key}`] ?? '')}
    options={axisOptions}
    onselect={(value) => settings.set({ [`ModelExport_${key}`]: Number(value) })}
    label={t(text)}
    tip={t(`${text}_TT`)}
  />
{/snippet}

<Page hint={t('MODEL_ModelExport_Hint')}>
  <Section title={t('MODEL_Transfer_Source_Header')}>
    <div class="buttons">
      <Button
        disabled={!isShown.value}
        onclick={() => run(takeShown())}
        tip={t('MODEL_ModelExport_Select_Current_Flver_Action_TT')}
      >
        {t('MODEL_ModelExport_Select_Current_Flver_Action')}
      </Button>
      <Button
        aria-expanded={form.isListOpen}
        onclick={() => void (form.isListOpen = !form.isListOpen)}
        tip={t('MODEL_ModelExport_Select_Flver_Action_TT')}
      >
        {t('MODEL_ModelExport_Select_Flver_Action')}
      </Button>
    </div>
    {#if form.isListOpen}
      <FilePicker
        bind:search={form.objSearch}
        label={t('MODEL_ModelExport_Select_Flver_Action')}
        picked={undefined}
        onpick={pick}
      />
    {/if}
    {#if picking.error ?? answer.error}<ErrorPanel error={picking.error ?? answer.error} compact />{/if}
    {#if source}
      <p>{t('MODEL_ModelExport_Flver_Current_Source_FLVER', source.name)}</p>
    {:else if source === null}
      <p>{t('MODEL_ModelExport_Flver_Current_Source_FLVER_None')}</p>
    {/if}
  </Section>
  {#if source}
    {const id = $derived(source.id)}
    <Section title={t('MODEL_ModelExport_Flver_Meshes_Header')}>
      <TickList
        label={t('MODEL_ModelExport_Flver_Meshes_Header')}
        rows={meshes}
        ticked={(place) => !form.without.of(id).has(place)}
        ontick={(place, on) => form.without.toggle(id, place, !on)}
        onall={() => form.without.set(id, [])}
        onnone={() => form.without.set(id, meshes.keys())}
        all={t('MODEL_ModelExport_Select_All_Meshes')}
        none={t('MODEL_ModelExport_Select_No_Meshes')}
      />
    </Section>
  {/if}
  <Section title={t('MODEL_ModelExport_Output_Directory_Name')}>
    <TextField
      value={folder}
      oncommit={(typed) => settings.set({ ModelExport_Output_Directory: typed })}
      label={t('MODEL_ModelExport_Output_Directory_Name')}
      placeholder={t('MODEL_Output_Dir_Hint')}
    />
    <div class="buttons">
      <Button onclick={() => run(pickFolder())}>{t('MODEL_ModelExport_SetOutputDirectory')}</Button>
      <Button disabled={!folder} onclick={() => run(platform.openFolder(folder))}>
        {t('MODEL_ModelExport_OpenOutputDirectory')}
      </Button>
    </div>
  </Section>
  <Section title={t('MODEL_ModelExport_Options_Header')}>
    <Checkbox
      checked={settings.values.ModelExport_FlipUVs ?? false}
      onchange={(on) => settings.set({ ModelExport_FlipUVs: on })}
    >
      {t('MODEL_ModelExport_FlipOBJUVs')}
    </Checkbox>
    <div class="inputs">
      {@render axis('ForwardAxis')}
      {@render axis('UpAxis')}
      <span class="kit-cut">{t('MODEL_ModelExport_Mirror_Header')}</span>
      <div class="mirrors" role="group" aria-label={t('MODEL_ModelExport_Mirror_Header')}>
        {#each mirrors as at (at)}
          <Checkbox
            checked={settings.values[`ModelExport_Mirror${at}`] ?? false}
            onchange={(on) => settings.set({ [`ModelExport_Mirror${at}`]: on })}
            tip={t('MODEL_ModelExport_Mirror_Header_TT')}
          >
            {t(`MODEL_ModelExport_Mirror_${at}`)}
          </Checkbox>
        {/each}
      </div>
    </div>
  </Section>
  <Section title={t('MODEL_ModelExport_Action_Header')}>
    <div>
      <Button primary disabled={!source || job.running} onclick={() => source && run(write(source.id))}>
        {t('MODEL_ModelExport_GenerateOBJ_Action')}
      </Button>
    </div>
    {#if job.error}<ErrorPanel error={job.error} compact />{/if}
    {#if form.objExported}<p role="status">{form.objExported}</p>{/if}
  </Section>
</Page>

<style>
  .mirrors {
    display: flex;
    gap: 1rem;
  }
</style>
