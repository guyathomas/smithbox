<!-- What is wrong with the effects that the project has changed (`DisplayProjectCheckPopup`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource } from '$lib/api'
  import { Button, Dialog, ErrorPanel, Progress, Table, t, type TableColumn } from '$lib/kit'
  import type { FxProblem } from '../../../bindings/ed-fx/edits'
  import { nameOf, run, type Effects } from './shared.svelte'

  let { effects, onclose }: { effects: Effects; onclose: () => void } = $props()

  const { api, view, shared } = untrack(() => effects)
  const job = shared.check
  let open = $state(true)
  const answer = resource(async () => {
    void job.round
    const result = await api.call('fx/check/result')
    if (!result) return undefined
    const ids = [...new Set(result.problems.map(({ effect }) => effect))]
    const names = ids.length ? await api.call('fx/effects/names', { ids }) : []
    return { ...result, names: new Map(ids.map((id, at) => [id, names[at]!])) }
  })
  const columns = $derived<TableColumn[]>([
    { id: 'effect', label: t('FX_EffectList_Project_Check_Effect') },
    { id: 'place', label: t('FX_EffectList_Compare_Where'), share: 0.5 },
    { id: 'text', label: t('FX_EffectList_Project_Check_Problem'), share: 2 },
  ])
  const check = () => void job.run((options) => api.startTask('fx/check/run', undefined, options))
  $effect(() => {
    if (!open) onclose()
  })

  function show({ effect, place }: FxProblem) {
    open = false
    const node = place ? { kind: 'node' as const, path: place, config: null, action: null } : null
    run(api.call('fx/view/go', { view: view.view, id: effect, place: node }))
  }
  function filter() {
    shared.change(view.view, { filter: 'Problems' })
    open = false
  }
</script>

{#snippet cell(at: number, { id }: TableColumn)}
  {const problem = $derived(answer.value?.problems[at])}
  {#if problem}
    {#if id === 'effect'}
      {const names = $derived(answer.value?.names.get(problem.effect))}
      <Button plain onclick={() => show(problem)}>{names ? nameOf(names) : problem.effect}</Button>
    {:else if id === 'place'}
      {problem.place || '-'}
    {:else}
      {problem.text}
    {/if}
  {/if}
{/snippet}

<Dialog bind:open title={t('FX_EffectList_Project_Check')} cancel={t('FX_EffectList_Close')} width={62}>
  <div class="page">
    {#if job.running}
      <Progress
        value={job.info?.progress ?? null}
        label={t('FX_EffectList_Project_Check')}
        message={job.info?.message}
        oncancel={() => job.cancel()}
      />
    {:else}
      {const result = $derived(answer.value)}
      <div class="top">
        {#if result}
          <span>
            {t('FX_EffectList_Project_Check_Summary', result.checked, result.problems.length, result.names.size)}
          </span>
        {/if}
        <Button onclick={check}>{t('FX_EffectList_Project_Check_Run')}</Button>
        <Button tip={t('FX_EffectList_Filter_Problems_TT')} onclick={filter}>
          {t('FX_EffectList_Filter_Problems')}
        </Button>
      </div>
      {#if job.error ?? answer.error}<ErrorPanel error={job.error ?? answer.error} compact />{/if}
      <p class="muted">{t('FX_EffectList_Project_Check_Explain')}</p>
      {#if result?.problems.length}
        <div class="table">
          <Table {columns} label={t('FX_EffectList_Project_Check')} count={result.problems.length} {cell} />
        </div>
      {:else if result}
        <p class="clean">{t('FX_EffectList_Project_Check_Clean')}</p>
      {/if}
    {/if}
  </div>
</Dialog>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .top {
    display: flex;
    align-items: center;
    gap: 0.6rem;
  }

  .table {
    max-height: 28rem;
    overflow: auto;
  }

  p {
    margin: 0;
  }

  .muted {
    color: var(--kit-muted);
  }

  .clean {
    color: var(--ImGui_Benefit_Text_Color);
  }
</style>
