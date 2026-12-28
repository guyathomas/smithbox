<script lang="ts">
  import { Checkbox, NumberField, Section, TextField, t } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import { run } from '../../map/ui/shared.svelte'

  let { settings, game }: { settings: LiveSettings; game: number } = $props()
  const l = (key: string) => t('MAP_Prefab_' + key)
  const config = $derived(settings.value)
  const instance = $derived([8, 9, 15].includes(game))
  const groups = $derived([5, 7, 8, 9, 15].includes(game))
  function groupID(text: string) {
    const id = Number(text)
    if (!text.trim() || !Number.isInteger(id) || id < -2147483648 || id > 2147483647) throw new Error(l('BadID'))
    return settings.change({ Prefab_SpecificEntityGroupID: id })
  }
</script>

{#if config}
  <Section title={l('Options')}>
    <div>
      <Checkbox
        checked={config.Prefab_PlaceAtPlacementOrb}
        onchange={(v) => run(settings.change({ Prefab_PlaceAtPlacementOrb: v }))}
      >
        {l('Orb')}
      </Checkbox>
      <Checkbox
        checked={config.Prefab_ApplyUniqueEntityID}
        onchange={(v) => run(settings.change({ Prefab_ApplyUniqueEntityID: v }))}
      >
        {l('Unique')}
      </Checkbox>
      {#if instance}
        <Checkbox
          checked={config.Prefab_ApplyUniqueInstanceID}
          onchange={(v) => run(settings.change({ Prefab_ApplyUniqueInstanceID: v }))}
        >
          {l('Instance')}
        </Checkbox>
      {/if}
      <Checkbox
        checked={config.Prefab_ApplyOverrideName}
        onchange={(v) => run(settings.change({ Prefab_ApplyOverrideName: v }))}
      >
        {l('Override')}
      </Checkbox>
      {#if config.Prefab_ApplyOverrideName}
        <TextField
          label={l('Prefix')}
          placeholder={l('Prefix')}
          value={config.Prefab_OverrideName}
          oncommit={(v) => settings.change({ Prefab_OverrideName: v })}
        />
      {/if}
      {#if groups}
        <Checkbox
          checked={config.Prefab_ApplySpecificEntityGroupID}
          onchange={(v) => run(settings.change({ Prefab_ApplySpecificEntityGroupID: v }))}
        >
          {l('Group')}
        </Checkbox>
        {#if config.Prefab_ApplySpecificEntityGroupID}
          <NumberField label={l('GroupID')} value={String(config.Prefab_SpecificEntityGroupID)} oncommit={groupID} />
        {/if}
      {/if}
    </div>
  </Section>
{/if}

<style>
  div {
    display: grid;
    gap: 0.35rem;
  }
</style>
