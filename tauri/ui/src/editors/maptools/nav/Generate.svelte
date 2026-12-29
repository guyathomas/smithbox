<script lang="ts">
  import { Button, Checkbox, ErrorPanel, Section } from '$lib/kit'
  import type { Model, SourcePart, GenerationEdit, GenerateOptions } from '../../../bindings/ed-maptools/nav'
  import { c, tip, useSources, type Panel } from './state.svelte'
  import Target from './Target.svelte'
  import Parameters from './Parameters.svelte'
  const { page, send, selected }: Pick<Panel, 'page' | 'send'> & { selected?: Model } = $props()
  const sources = useSources(() => page.version)
  const data = $derived(sources.value)
  const chosen = $derived(data?.selected ?? [])
  const assets = $derived(chosen.filter((row) => row.asset).length)
  const blockers = $derived(data?.blockers ?? [])
  const walkable = $derived(chosen.some((row) => !row.blocker))
  const settings = $derived(page.generation)
  let open = $state(true)
  let parts = $state(true)
  let tags = $state(true)
  const act = (edit: GenerationEdit) => send({ kind: 'Generate', edit })
  const patch = (change: Partial<GenerateOptions>) => act({ kind: 'Configure', options: { ...settings, ...change } })
  function cut(row: SourcePart) {
    const key = ['', 'Obstacle', 'Impassable', 'High_Cost'][row.flag]
    return c(
      'Generate_Runtime_Cut',
      key ? c('Generate_Runtime_Cut_' + key) : row.flag,
      ['-', 'n', 'o', 'n, o'][row.sets],
    )
  }
</script>

<Section title={c('Generate_Header')} tip={tip('Generate_Header')} bind:open>
  {#if open}
    {#if sources.error}<ErrorPanel error={sources.error} onretry={sources.refresh} />{/if}
    <p>{c('Generate_Collision_Count', chosen.length - assets, assets)}</p>
    {#if selected && page.items[selected.n]?.vertices}
      <Button tip={tip('Generate_Select_Under')} onclick={() => act({ kind: 'SelectUnder', n: selected!.n })}>
        {c('Generate_Select_Under', selected.id)}
      </Button>
    {/if}
    {#if chosen.length}
      <Section title={c('Generate_Collision_Header')} tip={tip('Generate_Collision_Header')} bind:open={parts}>
        {#if parts}
          <div class="items">
            {#each chosen as part (part.id)}
              <Checkbox
                checked={part.blocker}
                tip={tip('Generate_Blocker')}
                onchange={(blocker) => act({ kind: 'Tag', id: part.id, blocker })}
              >
                {c('Generate_Blocker')} · {c(
                  part.asset ? 'Generate_Source_Asset' : 'Generate_Source_Collision',
                  part.name,
                  part.model,
                  part.map,
                )}
              </Checkbox>
              {#if part.flag}
                <p class="warn" title={tip('Generate_Runtime_Cut')}>{cut(part)}</p>
              {/if}
            {/each}
          </div>
        {/if}
      </Section>
    {/if}
    {#if blockers.length || chosen.some((row) => row.flag)}
      <Checkbox
        checked={settings.bakeRuntimeCuts}
        tip={tip('Generate_Bake_Runtime_Cuts')}
        onchange={(bakeRuntimeCuts) => patch({ bakeRuntimeCuts })}
      >
        {c('Generate_Bake_Runtime_Cuts')}
      </Checkbox>
    {/if}
    {#if blockers.length}
      <Section title={c('Generate_Blockers_Header')} tip={tip('Generate_Blockers_Header')} bind:open={tags}>
        <div class="line">
          <span>{c('Generate_Blockers_Count', blockers.length)}</span>
          <Button tip={tip('Generate_Blockers_Clear')} onclick={() => act({ kind: 'Clear' })}>
            {c('Generate_Blockers_Clear')}
          </Button>
        </div>
        <Checkbox checked={settings.showBlockers} onchange={(showBlockers) => patch({ showBlockers })}>
          {c('Overlay_Show')}
        </Checkbox>
        {#if tags}
          <div class="items">
            {#each blockers as part (part.id)}
              <div class="line">
                <span>{part.map} · {part.name}</span>
                <Button plain onclick={() => act({ kind: 'Tag', id: part.id, blocker: false })}>
                  {c('Generate_Blockers_Untag')}
                </Button>
              </div>
            {/each}
          </div>
        {/if}
      </Section>
    {/if}
    <Target {page} from={data?.preferred ?? -1} replace={selected}>
      {#snippet children(target)}
        {#if target?.kind === 'Slot'}
          <Checkbox
            checked={settings.nameAfterCollision}
            tip={tip('Generate_Name_After')}
            onchange={(nameAfterCollision) => patch({ nameAfterCollision })}
          >
            {c('Generate_Name_After')}
          </Checkbox>
        {/if}
        <Parameters {page} {send} />
        {#if page.hasOSet}<Parameters {page} {send} set="o" />{/if}
        {#if !walkable}
          <p>{c('Generate_Pick_Collision')}</p>
        {:else if !page.pending.length && data}
          <Button
            primary
            disabled={!target || sources.loading}
            tip={tip('Generate')}
            onclick={() => act({ kind: 'Model', target: target!, selection: data!.selection })}
          >
            {c('Generate')}
          </Button>
        {/if}
      {/snippet}
    </Target>
  {/if}
</Section>
