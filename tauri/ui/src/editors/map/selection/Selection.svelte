<!-- Selects objects by what they are like, and what belongs to a collision (`SelectionActionTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, finishEdits, Section, Select, t, Tabs } from '$lib/kit'
  import { isOf, run, useMaps } from '../ui/shared.svelte'
  import Matching from './Matching.svelte'
  import { choicesOf, type HowToSelect } from './state.svelte'

  const { api, view } = useMaps()
  const choices = $derived(choicesOf(api.id, view.view))

  const answer = resource(() => api.call('map/selection/about', { view: view.view }), {
    outdated: (event) => isOf(event, api.id, view.view) || (event.kind === 'doc-changed' && event.project === api.id),
  })
  const about = $derived(answer.value)
  const hows = ['Matching', 'Type', 'ModelName', 'Layer'] as const satisfies readonly HowToSelect[]

  const blocked = $derived.by(() => {
    if (choices.how === 'Matching') return false
    if (!about?.count) return t('MAP_Actions_Nothing_Selected')
    if (choices.how === 'ModelName' && !about.hasModel) return t('MAPSEL_No_Model')
    return choices.how === 'Layer' && !about.hasLayer && t('MAPSEL_No_Layer')
  })
  let found = $state<number>()
  async function select() {
    // With the mouse the last field may not have been left yet
    finishEdits()
    const { how, inputs, any } = choices
    found = undefined
    found =
      how === 'Matching'
        ? await api.call('map/selection/matching', { view: view.view, inputs, any })
        : await api.call('map/selection/like', { view: view.view, like: how })
  }
</script>

<Tabs
  label={t('MAP_ToolWindow_Selection')}
  tabs={[
    { id: 'mass', label: t('MAPSEL_Tab_Mass') },
    { id: 'collision', label: t('MAPSEL_Tab_Collision') },
  ]}
  bind:selected={() => choices.tab, (tab) => (choices.tab = tab as 'mass' | 'collision')}
>
  {#snippet children(tab)}
    <div class="page">
      {#if tab === 'mass'}
        <p>{t('MAPSEL_Mass_Hint')}</p>
        <Section title={t('MAPSEL_How')}>
          <Select
            value={choices.how}
            options={hows.map((how) => ({ value: how, label: t(`MAPSEL_By_${how}`) }))}
            onselect={(how) => (choices.how = how as HowToSelect)}
            label={t('MAPSEL_How')}
            tip={t(`MAPSEL_By_${choices.how}_TT`)}
          />
        </Section>
        {#if choices.how === 'Matching'}
          <Section title={t('MAPSEL_Conditions')} tip={t('MAPSEL_By_Matching_TT')}>
            <div class="inputs"><Matching /></div>
          </Section>
        {/if}
        <Button primary disabled={blocked} onclick={() => run(select())}>{t('MAPSEL_Select')}</Button>
        {#if found !== undefined}<p role="status">{t('MAPSEL_Found', found)}</p>{/if}
      {:else}
        <p>{t('MAPSEL_Collision_Hint')}</p>
        {#if about?.partner}
          <Button primary onclick={() => run(api.call('map/selection/add-partners', { view: view.view }))}>
            {t(`MAPSEL_Partner_${about.partner}`)}
          </Button>
        {:else}
          <p>{t('MAPSEL_Collision_None')}</p>
        {/if}
      {/if}
    </div>
  {/snippet}
</Tabs>

<style>
  .page,
  .inputs {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .page {
    padding: 0.4rem;
    gap: 0.7rem;
  }

  p {
    margin: 0;
  }
</style>
