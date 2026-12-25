<!-- How data goes into the model of the view, what is going to be left out, and the button. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, finishEdits, NumberField, Section, Select, t, tooltip } from '$lib/kit'
  import type { ModelCopyFrom } from '../../../bindings/ed-model/transfer_export'
  import { useModels } from '../ui/shared.svelte'
  import { someOf, wrongNumber, type TransferForm } from './state.svelte'
  import { useTarget } from './target.svelte'

  interface Props {
    form: TransferForm
    from: ModelCopyFrom
    dummies: number
    materials: number
    /** Of the button, which has the two counts and the name of the model in it. */
    text: 'MODEL_Transfer_Copy' | 'MODEL_Transfer_Import'
  }

  let { form, from, dummies, materials, text }: Props = $props()

  const { api, view } = useModels()
  const target = useTarget()
  const name = $derived(target.value?.name)

  const args = $derived({ view: view.view, from, options: form.options })
  const plan = resource(async () => (name === undefined ? null : await api.call('model/transfer/plan', args)), {
    outdated: (event) => event.kind === 'doc-changed' && event.project === api.id,
  })
  const planned = $derived(plan.value)
  const copied = $derived(form.copied?.from === from.id ? form.copied : undefined)
  const wrongOffset = $derived(wrongNumber(form.offset))

  let failure = $state.raw<unknown>()
  async function copy() {
    // With the mouse the offset may not have been left yet
    finishEdits()
    if (wrongNumber(form.offset)) return
    failure = undefined
    try {
      const into = name ?? ''
      const report = await api.call('model/transfer/copy', { view: view.view, from, options: form.options })
      if (!report) return
      const { dummies, materialsAdded, materialsReplaced, gxLists, skipped } = report
      const text = t('MODEL_Transfer_Done', dummies, materialsAdded, materialsReplaced, gxLists, into)
      form.copied = { from: from.id, text, skipped }
    } catch (error) {
      failure = error
    }
  }

  const missing = {
    Skip: ['MODEL_Transfer_Missing_Skip', 'MODEL_Transfer_Missing_Bones_Skip'],
    TopLevel: ['MODEL_Transfer_Missing_Top', 'MODEL_Transfer_Missing_Bones_Top'],
  } as const
  const modes = {
    AddRenamed: 'MODEL_Transfer_Material_Add',
    ReplaceSameName: 'MODEL_Transfer_Material_Replace',
  } as const
</script>

<Section title={t('MODEL_Transfer_Options_Header')} tip={t('MODEL_Transfer_Options_Header_TT')}>
  <div class="inputs">
    <span class="kit-cut">{t('MODEL_Transfer_Missing_Label')}</span>
    <Select
      value={form.missingBone}
      options={Object.entries(missing).map(([value, [key]]) => ({ value, label: t(key) }))}
      onselect={(value) => void (form.missingBone = value as 'Skip')}
      label={t('MODEL_Transfer_Missing_Label')}
      tip={t(`${missing[form.missingBone][0]}_TT`)}
    />
    <span class="kit-cut">{t('MODEL_Transfer_Ref_Offset_Label')}</span>
    <NumberField
      value={form.offset}
      oncommit={(typed) => void (form.offset = typed)}
      error={wrongOffset}
      label={t('MODEL_Transfer_Ref_Offset_Label')}
      {@attach tooltip(t('MODEL_Transfer_Ref_Offset_TT'))}
    />
    <span class="kit-cut">{t('MODEL_Transfer_Export_Materials')}</span>
    <Select
      value={form.materialMode}
      options={Object.entries(modes).map(([value, key]) => ({ value, label: t(key) }))}
      onselect={(value) => void (form.materialMode = value as 'AddRenamed')}
      label={t('MODEL_Transfer_Export_Materials')}
      tip={t(`${modes[form.materialMode]}_TT`)}
    />
  </div>
  <Checkbox checked={form.copyGx} onchange={(on) => void (form.copyGx = on)} tip={t('MODEL_Transfer_Copy_Gx_TT')}>
    {t('MODEL_Transfer_Copy_Gx')}
  </Checkbox>
</Section>

<Section title={t('MODEL_Transfer_Copy_Header')} tip={t('MODEL_Transfer_Copy_Header_TT')}>
  {#if target.value === null}
    <p>{t('MODEL_Transfer_No_Target')}</p>
  {:else if name !== undefined}
    {#if planned?.missingBones.length}
      <p class="warning">
        {t(missing[form.missingBone][1], planned.missingBones.length, someOf(planned.missingBones))}
      </p>
    {/if}
    {#if planned?.skipped.length}
      <p class="warning">{t('MODEL_Transfer_Will_Skip', planned.skipped.length, someOf(planned.skipped))}</p>
    {/if}
    <div>
      <Button
        primary
        onclick={copy}
        disabled={dummies + materials === 0 || (wrongOffset ?? false)}
        tip={t('MODEL_Transfer_Copy_TT')}
      >
        {t(text, dummies, materials, name)}
      </Button>
    </div>
    {#if copied}
      <p role="status">{copied.text}</p>
      {#if copied.skipped.length}
        <p class="warning">{t('MODEL_Transfer_Skipped', copied.skipped.length, copied.skipped.join(', '))}</p>
      {/if}
    {/if}
  {/if}
  {#if failure ?? plan.error ?? target.error}
    <ErrorPanel error={failure ?? plan.error ?? target.error} compact />
  {/if}
</Section>
