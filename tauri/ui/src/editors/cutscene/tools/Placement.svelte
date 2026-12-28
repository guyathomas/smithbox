<!-- Moves the whole cut so that its player stands somewhere (`CutscenePlacementTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Combo, ErrorPanel, RangeField, Section, t } from '$lib/kit'
  import { run, short, useCutscenes, vector } from '../ui/shared.svelte'
  import Vector from '../ui/Vector.svelte'
  import Pick from '../viewport/Pick.svelte'
  import { useMapObjects } from './objects.svelte'

  const cutscenes = useCutscenes()
  const { api, outdated, ofView } = cutscenes
  const answer = resource(() => api.call('cutscene/placement', ofView()), { outdated })
  const shown = $derived(answer.value)
  const player = $derived(shown?.player ?? undefined)
  const map = $derived(cutscenes.panel?.cutscene?.map ?? null)
  const places = useMapObjects(
    api,
    () => map,
    () => shown?.docs ?? [],
  )

  // The fields are filled with where the player is, again whenever that changes
  let position = $state.raw<[number, number, number]>([0, 0, 0])
  let facing = $state(0)
  const reset = () => {
    if (player) [position, facing] = [player.position, player.facing]
  }
  let filled: { cut: number | null; position: number[]; facing: number } | undefined
  $effect(() => {
    if (!shown || !player) return
    const isSame =
      filled?.cut === shown.cut &&
      Math.hypot(...player.position.map((value, at) => value - filled!.position[at]!)) <= 0.001 &&
      Math.abs(filled.facing - player.facing) <= 0.01
    if (isSame) return
    filled = { cut: shown.cut, position: player.position, facing: player.facing }
    reset()
  })

  function apply() {
    if (shown?.cut != null) run(api.call('cutscene/placement/move', { ...ofView(), cut: shown.cut, position, facing }))
  }
  const choices = $derived(
    (places.objects?.places ?? []).map(({ name, kind, position, facing }, index) => ({
      value: String(index),
      label: `${name}  (${kind})`,
      tip: t('CUTSCENE_Place_From_Map_Item_TT', vector(position), short(facing, 1)),
    })),
  )
  function take(index: string) {
    const place = places.objects?.places[Number(index)]
    if (place) [position, facing] = [place.position, place.facing]
  }
</script>

{#snippet addOffsets()}
  <div>
    <Button tip={t('CUTSCENE_Offset_Add_TT')} onclick={() => run(api.call('cutscene/placement/add-offsets', ofView()))}>
      {t('CUTSCENE_Offset_Add')}
    </Button>
  </div>
{/snippet}

<div class="tool">
  {#if answer.error && !shown}
    <ErrorPanel error={answer.error} onretry={answer.refresh} />
  {:else if shown && shown.cut === null}
    <p>{t('CUTSCENE_Tool_No_Cut')}</p>
  {:else if shown && !player}
    <p>{t('CUTSCENE_Place_No_Player')}</p>
  {:else if shown && !shown.canMove}
    <p>{t('CUTSCENE_Place_Not_Movable')}</p>
    {@render addOffsets()}
  {:else if shown && player}
    <Section title={t('CUTSCENE_Place_Player_Header')} tip={t('CUTSCENE_Place_Player_Header_TT')}>
      <p>
        {t('CUTSCENE_Place_Now', player.name, vector(player.position), short(player.facing, 1), player.frame)}
      </p>
      {#if shown.hasFixed}
        <p class="warning">{t('CUTSCENE_Place_Fixed_Warning')}</p>
        {@render addOffsets()}
      {/if}
    </Section>
    <Section title={t('CUTSCENE_Place_Position')} tip={t('CUTSCENE_Place_Position_TT')}>
      <Vector value={position} label={t('CUTSCENE_Place_Position')} onchange={(value) => (position = value)} />
    </Section>
    <Section title={t('CUTSCENE_Place_Facing')} tip={t('CUTSCENE_Place_Facing_TT')}>
      <RangeField
        value={Number(facing.toFixed(1))}
        range={{ step: 1, perUnit: 10 }}
        label={t('CUTSCENE_Place_Facing')}
        onchange={(value) => void (facing = value)}
        bare
      />
    </Section>
    <Section title={t('CUTSCENE_Place_From_Map')} tip={t('CUTSCENE_Place_From_Map_TT')}>
      {#if map === null}
        <p>{t('CUTSCENE_Place_From_Map_None')}</p>
      {:else if places.job.error}
        <p class="warning" role="alert">{places.job.error.message}</p>
      {:else}
        <Combo
          value=""
          options={choices}
          text={places.objects ? t('CUTSCENE_Place_From_Map_Hint', map) : t('CUTSCENE_List_Map_Loading', map)}
          label={t('CUTSCENE_Place_From_Map')}
          disabled={!places.objects}
          onselect={take}
        />
      {/if}
    </Section>
    <Section title={t('CUTSCENE_Place_Actions_Header')} tip={t('CUTSCENE_Place_Actions_Header_TT')}>
      <div class="buttons">
        <Pick
          tool="Place"
          cut={shown.cut}
          onpick={(point) => {
            position = point
            apply()
          }}
        />
        <Button
          disabled={shown.placement === null}
          tip={t('CUTSCENE_Place_Gizmo_TT')}
          onclick={() =>
            shown && run(api.call('cutscene/view/select-placement', { ...ofView(), animation: shown.placement }))}
        >
          {t('CUTSCENE_Place_Gizmo')}
        </Button>
        <Button primary tip={t('CUTSCENE_Place_Apply_TT')} onclick={apply}>{t('CUTSCENE_Place_Apply')}</Button>
        <Button tip={t('CUTSCENE_Place_Reset_TT')} onclick={reset}>{t('CUTSCENE_Place_Reset')}</Button>
      </div>
    </Section>
  {/if}
</div>

<style>
  .tool {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
