<script lang="ts">
  import { Checkbox, Section, Select } from '$lib/kit'
  import Measure from '$lib/collision/Measure.svelte'
  import { c, tip } from './state.svelte'
  import { directions, type CreationSettings } from './create-settings.svelte'
  import type { WallDirection } from '../../../bindings/ed-maptools/collision'
  const { prefs, armored }: { prefs: CreationSettings; armored: boolean } = $props()
  const config = $derived(prefs.config)
  const fall = $derived(prefs.fall(armored))
  const choices = $derived(directions.map((value) => ({ value, label: c('Fall_Direction_' + value) })))
</script>

<Section
  title={c('Create_Fall_Header')}
  bind:open={
    () => config.MapEditor_CollisionEditor_Show_Create_Fall ?? true,
    (open) => prefs.set({ MapEditor_CollisionEditor_Show_Create_Fall: open })
  }
>
  {#if config.MapEditor_CollisionEditor_Show_Create_Fall ?? true}
    <div class="options">
      <div class="choice">
        {c('Fall_Direction_Header')}
        <Select
          label={c('Fall_Direction_Header')}
          tip={tip('Fall_Direction_Header')}
          options={choices}
          value={fall.direction}
          onselect={(value) =>
            prefs.set({ MapEditor_CollisionEditor_Fall_Direction: directions.indexOf(value as WallDirection) })}
        />
      </div>
      <Checkbox
        checked={fall.drop !== null}
        tip={tip('Fall_Drop_Only')}
        onchange={(on) => prefs.set({ MapEditor_CollisionEditor_Fall_Drop_Only: on })}
      >
        {c('Fall_Drop_Only')}
      </Checkbox>
      {#if fall.drop !== null}
        <Measure
          label={c('Fall_Min_Drop')}
          value={fall.drop}
          range={{ min: 0, step: 0.1 }}
          onchange={(drop) => prefs.set({ MapEditor_CollisionEditor_Fall_Min_Drop: drop })}
        />
      {/if}
      <Measure
        label={c('Fall_Height_Header')}
        value={fall.height}
        range={{ min: 0.01, step: 0.1 }}
        onchange={(height) =>
          prefs.set(
            armored
              ? { MapEditor_CollisionEditor_Fall_Height_AC6: height }
              : { MapEditor_CollisionEditor_Fall_Height: height },
          )}
      />
      <Measure
        label={c('Fall_Filter_Header')}
        value={fall.filter}
        range={{ min: 0, max: 2147483647, step: 1 }}
        onchange={(filter) => prefs.set({ MapEditor_CollisionEditor_Fall_Filter: Math.round(filter) })}
      />
    </div>
  {/if}
</Section>

<style>
  .options {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
  .choice {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }
</style>
