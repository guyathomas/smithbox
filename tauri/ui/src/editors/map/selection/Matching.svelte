<!-- The conditions of Select All: each is one line, as the search of Map Contents takes it. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, HelpButton, IconButton, Select, t, TextField } from '$lib/kit'
  import { problemText, searchHelp } from '../ui/search-texts'
  import { isOf, useMaps } from '../ui/shared.svelte'
  import { choicesOf } from './state.svelte'

  const { api, view } = useMaps()
  const choices = $derived(choicesOf(api.id, view.view))
  const { inputs, any } = $derived(choices)

  const problems = resource(() => api.call('map/selection/problems', { view: view.view, inputs, any }), {
    outdated: (event) => isOf(event, api.id, view.view),
  })
  const logic = $derived(t(any ? 'MAPSEL_Any' : 'MAPSEL_All'))
</script>

<div class="line">
  <HelpButton title={t('MAP_Contents_Search_Help')} texts={searchHelp()} />
  <IconButton
    icon="Plus"
    label={t('MAPSEL_Add_Input')}
    tip={t('MAPSEL_Add_Input_TT')}
    onclick={() => (choices.inputs = [...inputs, ''])}
  />
  <IconButton
    icon="Minus"
    label={t('MAPSEL_Remove_Input')}
    tip={t('MAPSEL_Remove_Input_TT')}
    disabled={inputs.length < 2}
    onclick={() => (choices.inputs = inputs.slice(0, -1))}
  />
  <Button tip={t('MAPSEL_Reset_Inputs_TT')} onclick={() => (choices.inputs = [''])}>{t('MAPSEL_Reset_Inputs')}</Button>
  <Select
    value={any ? 'any' : 'all'}
    options={[
      { value: 'all', label: t('MAPSEL_All') },
      { value: 'any', label: t('MAPSEL_Any') },
    ]}
    onselect={(value) => (choices.any = value === 'any')}
    label={logic}
    tip={t('MAPSEL_Logic_TT')}
  />
</div>
{#each inputs as input, at (at)}
  <TextField
    value={input}
    oncommit={(text) => (choices.inputs = inputs.map((old, other) => (other === at ? text : old)))}
    label={t('MAPSEL_Input', at + 1)}
  />
{/each}
{#each problems.value ?? [] as problem, at (at)}<p class="warning">{problemText(problem)}</p>{/each}

<style>
  .line {
    display: flex;
    gap: 0.3rem;
    align-items: center;
    min-width: 0;
  }

  p {
    margin: 0;
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
