<script lang="ts">
  import { platform, resource, type ProjectApi } from '$lib/api'
  import { Button, Checkbox, Combo, ErrorPanel, Select, t } from '$lib/kit'
  import { report, shell } from '$lib/shell'
  import type { DeveloperValidator } from '../../../bindings/ed-tools/developer'
  import type { Worker } from './worker.svelte'

  let { api, job, wiki }: { api: ProjectApi; job: Worker; wiki: boolean } = $props()
  const validators = [
    { value: 'Param', label: 'PARAM' },
    { value: 'Msb', label: 'MSB' },
    { value: 'Nva', label: 'NVA' },
    { value: 'Gparam', label: 'GPARAM' },
    { value: 'Btl', label: 'BTL' },
  ]
  let selected = $state('Param')
  let copies = $state(false)
  let copied = $state('')
  let target = $state('')
  const loaded = $derived(shell.stateOf('param')?.kind === 'Loaded')
  const params = resource(async () => (loaded ? await api.call('developer/params') : null), { outdated: () => false })
  const options = $derived(params.value?.names.map((value) => ({ value, label: value })) ?? [])
  const name = $derived(target || params.value?.selected || '')
  const active = $derived(job.running)
  function validate(kind: DeveloperValidator) {
    void job.run((options) => api.startTask('developer/validate', { kind, copies }, options))
  }
  async function copy(param: string | null) {
    copied = ''
    const text = await api.call('developer/wiki', { param })
    await platform.writeClipboard(text)
    copied = param ?? t('DEV_All_Params')
  }
</script>

{#if !wiki}
  <Select
    label={t('DEV_PNL_Header_Validator_Type')}
    options={validators}
    value={selected}
    disabled={active}
    onselect={(next) => {
      selected = next
      job.result = undefined
    }}
  />
{/if}

{#if !wiki && selected !== 'Param'}
  <Checkbox checked={copies} disabled={active} onchange={(next) => (copies = next)}>
    {t('DEV_Write_Comparisons')}
  </Checkbox>
  <div>
    <Button disabled={active} onclick={() => validate(selected as DeveloperValidator)}>
      {t('DEV_Tool_Validate_For_BP')}
    </Button>
  </div>
{:else if !loaded}
  <span>{t('DEV_Tool_Enable_Param_Editor_Hint')}</span>
{:else if params.error}
  <ErrorPanel error={params.error} />
{:else if wiki}
  <div>
    <Button onclick={() => void copy(null).catch(report)}>{t('DEV_Tool_Action_Export_Table_Information')}</Button>
  </div>
  <strong>{t('DEV_Tool_Header_Specific_Param_Info')}</strong>
  <div class="copy">
    <Combo
      label={t('DEV_Tool_Header_Specific_Param_Info')}
      {options}
      value={name}
      onselect={(value) => {
        target = value
        copied = ''
      }}
    />
    <Button disabled={!name} onclick={() => void copy(name).catch(report)}>{t('DEV_Copy_Page')}</Button>
  </div>
  {#if copied}<span role="status">{t('DEV_Copied', copied)}</span>{/if}
{:else}
  <div class="actions">
    <Button disabled={active} onclick={() => validate('Definitions')}>{t('DEV_Tool_Validate_Paramdef')}</Button>
    <Button disabled={active} onclick={() => validate('AllPadding')}>{t('DEV_Tool_Validate_Padding_All')}</Button>
    <Button disabled={active || !params.value?.selected} onclick={() => validate('SelectedPadding')}>
      {t('DEV_Tool_Validate_Padding_Selected')}
    </Button>
  </div>
  {#if params.value?.selected}<code>{params.value.selected}</code>{/if}
{/if}

<style>
  .actions,
  .copy {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--kit-gap);
  }
  .copy {
    display: grid;
    grid-template-columns: minmax(8rem, 1fr) auto;
  }
</style>
