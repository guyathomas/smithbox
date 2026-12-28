<!-- What the cut was built from: its problems, cameras, actors and placements (`DisplayScene` of
     `CutscenePropertiesView.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, ErrorPanel, Section, t, Table } from '$lib/kit'
  import type { ShownCut } from '../../../bindings/ed-cutscene/ui'
  import { useScene } from '../viewport/live.svelte'
  import { status, bones } from '../viewport/status'
  import LengthDialog from './LengthDialog.svelte'
  import { run, short, vector, type Cutscenes } from './shared.svelte'

  interface Props {
    cutscenes: Cutscenes
    cutscene: number
    cut: ShownCut
  }
  let { cutscenes, cutscene, cut }: Props = $props()

  // svelte-ignore state_referenced_locally
  const { api, view, clock, outdated, ofView } = cutscenes
  const frame = $derived(Math.floor(clock.at))
  const answer = resource(() => api.call('cutscene/overview', { ...ofView(), frame }), { outdated })
  const shown = $derived(answer.value)
  let resizing = $state(false)
  const live = useScene()
  const picture = $derived(live.active?.picture)
  const current = $derived(picture?.cut === cut.id && picture.doc === cutscene ? picture : undefined)
  const problems = $derived([...new Set([...(shown?.problems ?? []), ...(current?.problems ?? [])])])

  const columns = [
    { id: 'name', label: t('CUTSCENE_Properties_Name'), share: 1.7 },
    { id: 'model', label: t('CUTSCENE_Properties_Model') },
    { id: 'bones', label: t('CUTSCENE_Properties_Bones'), share: 0.8 },
    { id: 'state', label: t('CUTSCENE_Properties_State') },
  ]
  const actors = $derived(shown?.actors ?? [])
  const select = (event: number) => run(api.call('cutscene/view/select-event', { ...ofView(), event }))
</script>

{#snippet cell(index: number, column: { id: string })}
  {const actor = $derived(actors[index])}
  {#if actor}
    {const state = $derived(current?.actors.find((row) => row.event === actor.event && row.name === actor.name)?.state)}
    {#if column.id === 'name'}
      {#if actor.event !== null}
        <Button plain tip={actor.name} onclick={() => select(actor.event!)}>{actor.name}</Button>
      {:else}{actor.name}{/if}
    {:else if column.id === 'state'}
      <span class={{ warning: !!state && typeof state === 'object' && 'Failed' in state }}>{status(state)}</span>
    {:else if column.id === 'bones'}{bones(actor.bones, state)}
    {:else}{actor.model ?? '-'}{/if}
  {/if}
{/snippet}

{#if answer.error && !shown}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if shown}
  <div class="page">
    <p class="muted">{t('CUTSCENE_Properties_Hint')}</p>
    <Section title={t('CUTSCENE_Properties_Cut', cut.name, cut.frames)}>
      <div class="line">
        <span class="muted">
          {t(
            'CUTSCENE_Length_Current_Short',
            cut.frames,
            cut.frames - 1,
            ((cut.frames - 1) / cut.framerate).toFixed(2),
          )}
        </span>
        <Button tip={t('CUTSCENE_Length_Change_TT')} onclick={() => (resizing = true)}>
          {t('CUTSCENE_Length_Change')}
        </Button>
      </div>
      {#each problems as problem, index (index)}<p class="warning">{problem}</p>{/each}
    </Section>
    <Section title={t('CUTSCENE_Properties_Cameras', shown.cameraCount)}>
      {#each shown.cameras as { name, event, frames, fov, near, far }, index (index)}
        <div class="line">
          {#if event !== null}<Button plain onclick={() => select(event)}>{name}</Button>{:else}{name}{/if}
          <span>
            f{frames ? frames.join('-') : '-'} · fov {fov === null ? '-' : `${fov.toFixed(1)}°`} · near {short(near, 3)}
            far {short(far, 0)}
          </span>
        </div>
      {/each}
    </Section>
    <Section title={t('CUTSCENE_Properties_Actors', shown.actorCount)}>
      <div class="actors">
        <Table {columns} count={actors.length} {cell} label={t('CUTSCENE_Properties_Actors', shown.actorCount)} />
      </div>
    </Section>
    <Section title={t('CUTSCENE_Properties_Placements', shown.placementCount)}>
      {#each shown.placements as { animation, name, position, canMove, isUnplaced, atOrigin } (animation)}
        <div class="line">
          {#if canMove}
            <Button
              tip={t('CUTSCENE_Properties_Move_TT')}
              onclick={() => run(api.call('cutscene/view/select-placement', { ...ofView(), animation }))}
            >
              {t('CUTSCENE_Properties_Move')}
            </Button>
          {:else if isUnplaced}
            <Button
              tip={t('CUTSCENE_Offset_Add_TT')}
              onclick={() => run(api.call('cutscene/placement/add-offsets', ofView()))}
            >
              {t('CUTSCENE_Offset_Add')}
            </Button>
          {/if}
          <span>{name}: {vector(position)}{atOrigin ? `  (${t('CUTSCENE_Properties_Origin')})` : ''}</span>
        </div>
      {/each}
    </Section>
  </div>
{/if}
{#if resizing}
  <LengthDialog {api} view={view.view} {cutscene} {cut} onclose={() => (resizing = false)} />
{/if}

<style>
  .page {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.6rem;
    min-height: 0;
    padding: 0.3rem;
    overflow: auto;
  }

  .actors {
    overflow-wrap: anywhere;
  }

  .actors :global([role='cell'] button) {
    max-width: 100%;
    padding-inline: 0.15rem;
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }

  p {
    margin: 0;
  }

  .muted {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
