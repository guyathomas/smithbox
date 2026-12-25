<!-- Which parts of the maps have a model (`ModelInstanceFinder.cs`). -->
<script lang="ts">
  import { resource, type ListRow } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, finishEdits, Progress, Section, t, TextField, tooltip, Tree } from '$lib/kit'
  import { navigate } from '$lib/shell'
  import { isOf, run, useModels } from '../ui/shared.svelte'
  import Page from './Page.svelte'
  import { formsOf } from './state.svelte'

  const { api, view } = useModels()
  const form = $derived(formsOf(api.id, view.view).usedBy)
  const job = $derived(form.job)

  /** What the parts of a map call the shown model. */
  const loaded = resource(() => api.call('model/used-by/name', { view: view.view }), {
    outdated: (event) => isOf(event, api.id, view.view),
  })
  // Another view may have read them
  const index = resource(() => {
    void job.round
    return api.call('model/used-by/index', { vanilla: !form.ofProject })
  })
  const found = resource(async () => {
    void job.round
    return form.asked ? await api.call('model/used-by/found', form.asked) : undefined
  })

  async function search(again = false) {
    // With the mouse the name may not have been left yet
    finishEdits()
    const { model, ofProject, loose } = form
    if (!model.trim() || job.running) return
    const vanilla = !ofProject
    if (again || !(await api.call('model/used-by/index', { vanilla }))) {
      const failure = await job.run((options) => api.startTask('model/used-by/read', { vanilla }, options))
      // Nothing is there after a search that was cancelled either
      if (failure || !(await api.call('model/used-by/index', { vanilla }))) return
    }
    form.open = []
    form.asked = { vanilla, model, loose }
  }

  function key(event: KeyboardEvent) {
    if (event.key !== 'Enter' || event.isComposing || event.keyCode === 229) return
    event.preventDefault()
    run(search())
  }

  function takeLoaded(name: string) {
    form.model = name
    run(search())
  }

  function toggle({ id }: ListRow, open: boolean) {
    const others = form.open.filter((other) => other !== id)
    form.open = open ? [...others, id] : others
  }
  const go = (link: string | undefined) => void (link && run(navigate(link, api.id)))
</script>

{#snippet line(row: ListRow)}
  {#if row.depth}
    {const [name = '', kind = '', link] = $derived(row.cells)}
    <button class="kit-cut" onclick={() => go(link)} {@attach tooltip(t('MODEL_InstanceFinder_Part_TT', kind))}>
      {name}
    </button>
  {:else}
    {const [name = '', alias = '', count = ''] = $derived(row.cells)}
    <span class="kit-cut" {@attach tooltip(t('MODEL_InstanceFinder_Map_TT'))}>
      {name}{#if alias}<span class="alias">{alias}</span>{/if} ({count})
    </span>
  {/if}
{/snippet}

<Page hint={t('MODEL_InstanceFinder_Hint')}>
  <Section title={t('MODEL_InstanceFinder_Model_Name_Header')} tip={t('MODEL_InstanceFinder_Model_Name_Header_TT')}>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div onkeydowncapture={key}>
      <TextField
        value={form.model}
        oncommit={(name) => void (form.model = name)}
        label={t('MODEL_InstanceFinder_Model_Name_Header')}
      />
    </div>
    <div>
      <Button
        disabled={!loaded.value}
        onclick={() => loaded.value && takeLoaded(loaded.value)}
        tip={t('MODEL_InstanceFinder_Use_Loaded_TT', loaded.value ?? '-')}
      >
        {t('MODEL_InstanceFinder_Use_Loaded')}
      </Button>
    </div>
  </Section>
  <Section title={t('MODEL_InstanceFinder_Options_Header')} tip={t('MODEL_InstanceFinder_Options_Header_TT')}>
    <Checkbox
      checked={form.ofProject}
      onchange={(on) => void (form.ofProject = on)}
      tip={t('MODEL_InstanceFinder_Checkbox_Target_Project_TT')}
    >
      {t('MODEL_InstanceFinder_Checkbox_Target_Project')}
    </Checkbox>
    <Checkbox
      checked={form.loose}
      onchange={(on) => void (form.loose = on)}
      tip={t('MODEL_InstanceFinder_Checkbox_Loose_Name_Match_TT')}
    >
      {t('MODEL_InstanceFinder_Checkbox_Loose_Name_Match')}
    </Checkbox>
  </Section>
  <Section title={t('MODEL_InstanceFinder_Actions_Header')} tip={t('MODEL_InstanceFinder_Actions_Header_TT')}>
    <div class="buttons">
      <Button
        primary
        disabled={job.running}
        onclick={() => run(search())}
        tip={t('MODEL_InstanceFinder_Search_Action_TT')}
      >
        {t('MODEL_InstanceFinder_Search_Action')}
      </Button>
      <Button
        disabled={job.running}
        onclick={() => run(search(true))}
        tip={t('MODEL_InstanceFinder_Refresh_Action_TT')}
      >
        {t('MODEL_InstanceFinder_Refresh_Action')}
      </Button>
    </div>
    {#if job.running}
      <Progress
        value={job.info?.progress ?? null}
        label={t('MODEL_InstanceFinder_Header')}
        message={job.info?.message ?? ''}
        oncancel={() => job.cancel()}
      />
    {/if}
    {#if index.value}
      {const { parts, maps, models } = $derived(index.value)}
      {const files = $derived(t(`MODEL_InstanceFinder_Index_${form.ofProject ? 'Project' : 'Vanilla'}`))}
      <p>{t('MODEL_InstanceFinder_Index_Summary', parts, maps, models, files)}</p>
    {/if}
    {#if job.error ?? found.error}<ErrorPanel error={job.error ?? found.error} compact />{/if}
  </Section>
  {const title = $derived(t('MODEL_InstanceFinder_Results_Header'))}
  <Section {title} tip={t('MODEL_InstanceFinder_Results_Header_TT')} fill={!!found.value?.parts}>
    {#if !form.asked || !found.value}
      <p>{t('MODEL_InstanceFinder_Not_Searched')}</p>
    {:else if !found.value.parts}
      <p role="status">{t('MODEL_InstanceFinder_No_Results')}</p>
    {:else}
      {const { id, parts, maps, models } = $derived(found.value)}
      <p role="status">{t('MODEL_InstanceFinder_Result_Summary', parts, maps, models)}</p>
      <div class="list">
        <Tree
          source="model/used-by"
          args={{ id, ...form.asked, open: form.open }}
          label={title}
          row={line}
          multiple={false}
          ontoggle={toggle}
          onactivate={(row) => go(row.cells.at(-1))}
          outdated={() => undefined}
        />
      </div>
    {/if}
  </Section>
</Page>

<style>
  .alias {
    margin-inline-start: 0.6em;
    color: var(--kit-muted);
  }

  .list {
    display: flex;
    flex: 1 0 14rem;
    flex-direction: column;
    min-height: 0;
  }

  button {
    max-width: 100%;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    cursor: pointer;
  }

  button:hover {
    text-decoration: underline;
  }
</style>
