<!-- Copies ticked dummies and materials from another model. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { ErrorPanel, Progress, Section, Select, t, TextField, tooltip } from '$lib/kit'
  import { useModels } from '../ui/shared.svelte'
  import CopyInto from './CopyInto.svelte'
  import FilePicker from './FilePicker.svelte'
  import Page from './Page.svelte'
  import { inOrder, type TransferForm } from './state.svelte'
  import TickList from './TickList.svelte'

  let { form }: { form: TransferForm } = $props()

  const { api, view } = useModels()
  const job = $derived(form.picking)
  const answer = resource(
    () => {
      void job.round
      return api.call('model/transfer/source', { view: view.view })
    },
    { outdated: (event) => event.kind === 'locale-changed' },
  )
  const source = $derived(answer.value)

  const pick = (file: number, name: string | null) =>
    void job.run((options) => api.startTask('model/transfer/pick', { view: view.view, file, name }, options))

  const matching = resource(async () => {
    const ids = form.filter
    return source && ids.trim() ? await api.call('model/transfer/find-dummies', { view: view.view, ids }) : null
  })
  const allDummies = $derived((source?.dummies ?? []).map(({ text }, place) => ({ place, text })))
  const shownDummies = $derived(
    matching.value ? matching.value.flatMap((place) => allDummies[place] ?? []) : allDummies,
  )
  const materials = $derived((source?.materials ?? []).map((text, place) => ({ place, text })))

  const from = $derived(
    source && {
      kind: 'Model' as const,
      id: source.id,
      dummies: inOrder(form.dummies.of(source.id)),
      materials: inOrder(form.materials.of(source.id)),
    },
  )
</script>

<Page>
  <Section title={t('MODEL_Transfer_Source_Header')} tip={t('MODEL_Transfer_Source_Header_TT')}>
    <FilePicker
      bind:search={form.search}
      label={t('MODEL_Transfer_Source_Header')}
      picked={source?.file}
      onpick={(file) => pick(file, null)}
    />
    {#if job.running}
      <Progress
        value={null}
        label={t('MODEL_Transfer_Source_Header')}
        message={job.info?.message ?? ''}
        oncancel={() => job.cancel()}
      />
    {/if}
    {#if job.error ?? answer.error}<ErrorPanel error={job.error ?? answer.error} compact />{/if}
    {#if source && source.models.length > 1}
      <Select
        value={source.name}
        options={source.models.map((name) => ({ value: name, label: name }))}
        onselect={(name) => pick(source.file, name)}
        label={t('MODEL_Transfer_Source_Header')}
        tip={t('MODEL_Transfer_Source_Model_TT')}
      />
    {:else if source}
      <p>{source.name}</p>
    {:else if source === null}
      <p>{t('MODEL_Transfer_Source_None')}</p>
    {/if}
  </Section>
  {#if source && from}
    {const id = $derived(source.id)}
    {const dummyTitle = $derived(t('MODEL_Transfer_Dummies_Header', from.dummies.length, allDummies.length))}
    <Section title={dummyTitle} tip={t('MODEL_Transfer_Dummies_Header_TT')}>
      <TextField
        value={form.filter}
        oncommit={(ids) => void (form.filter = ids)}
        label={t('MODEL_Transfer_Export_Dummies')}
        {@attach tooltip(t('MODEL_Transfer_Dummy_Filter_TT'))}
        placeholder="220, 200-299"
      />
      <TickList
        label={dummyTitle}
        rows={shownDummies}
        ticked={(place) => form.dummies.of(id).has(place)}
        ontick={(place, on) => form.dummies.toggle(id, place, on)}
        onall={() => form.dummies.set(id, [...form.dummies.of(id), ...shownDummies.map(({ place }) => place)])}
        onnone={() => form.dummies.set(id, [])}
      />
    </Section>
    {const materialTitle = $derived(t('MODEL_Transfer_Materials_Header', from.materials.length, materials.length))}
    <Section title={materialTitle} tip={t('MODEL_Transfer_Materials_Header_TT')}>
      <TickList
        label={materialTitle}
        rows={materials}
        ticked={(place) => form.materials.of(id).has(place)}
        ontick={(place, on) => form.materials.toggle(id, place, on)}
        onall={() => form.materials.set(id, materials.keys())}
        onnone={() => form.materials.set(id, [])}
      />
    </Section>
    <CopyInto
      {form}
      {from}
      dummies={from.dummies.length}
      materials={from.materials.length}
      text="MODEL_Transfer_Copy"
    />
  {/if}
</Page>
