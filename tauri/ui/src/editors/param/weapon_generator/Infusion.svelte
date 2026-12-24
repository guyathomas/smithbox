<!-- One infusion: a line that opens to its names and rules. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, Checkbox, Icon, IconButton, NumberField, t, TextField, tooltip } from '$lib/kit'
  import type { GeneratorInfusion, InfusionChange } from '../../../bindings/ed-param/weapon_generator'
  import Rule from './Rule.svelte'
  import { keptOf } from './state.svelte'

  interface Props {
    infusion: GeneratorInfusion
    /** The param that the rules are for. */
    param: string
    isFirst: boolean
    isLast: boolean
  }

  let { infusion, param, isFirst, isLast }: Props = $props()

  const kept = keptOf(useProject())
  const isOpen = $derived(kept.opened.has(infusion.id))
  const label = $derived(
    t('PARAM_WeaponGenerator_Infusion_Label', infusion.name, infusion.offset, infusion.rules.length),
  )

  const run = (change: Parameters<typeof kept.change>[0]) => void kept.change(change).catch(() => {})
  const edit = (change: InfusionChange) => kept.change({ kind: 'Infusion', ...change })
</script>

{#snippet name(text: string, tip: string)}
  <span class="kit-cut" {@attach tooltip(t(tip))}>{t(text)}</span>
{/snippet}

<div class="infusion" role="group" aria-label={infusion.name}>
  <div class="top">
    <Checkbox
      checked={infusion.enabled}
      target={infusion.id}
      onchange={(enabled, infusion) => edit({ infusion, enabled })}
      label={t('PARAM_WeaponGenerator_Infusion_Enabled_TT')}
      tip={t('PARAM_WeaponGenerator_Infusion_Enabled_TT')}
    />
    <button
      type="button"
      class={['title', !infusion.enabled && 'off']}
      aria-expanded={isOpen}
      onclick={() => kept.toggle(infusion.id)}
    >
      <Icon name={isOpen ? 'CaretDown' : 'CaretRight'} />
      <span class="kit-cut">{label}</span>
    </button>
    <IconButton
      plain
      icon="ArrowUp"
      label={t('PARAM_WeaponGenerator_Move_Up_TT')}
      disabled={isFirst}
      onclick={() => run({ kind: 'MoveInfusion', infusion: infusion.id, up: true })}
    />
    <IconButton
      plain
      icon="ArrowDown"
      label={t('PARAM_WeaponGenerator_Move_Down_TT')}
      disabled={isLast}
      onclick={() => run({ kind: 'MoveInfusion', infusion: infusion.id, up: false })}
    />
    <IconButton
      plain
      icon="Trash"
      label={t('PARAM_WeaponGenerator_Infusion_Remove_TT')}
      onclick={() => run({ kind: 'RemoveInfusion', infusion: infusion.id })}
    />
  </div>
  {#if isOpen}
    <div class="fields">
      {@render name('PARAM_WeaponGenerator_Infusion_Name', 'PARAM_WeaponGenerator_Infusion_Name_TT')}
      <TextField
        value={infusion.name}
        target={infusion.id}
        oncommit={(name, infusion) => edit({ infusion, name })}
        label={t('PARAM_WeaponGenerator_Infusion_Name')}
      />
      {@render name('PARAM_WeaponGenerator_Infusion_Offset', 'PARAM_WeaponGenerator_Infusion_Offset_TT')}
      <NumberField
        value={`${infusion.offset}`}
        target={infusion.id}
        oncommit={(offset, infusion) => edit({ infusion, offset })}
        label={t('PARAM_WeaponGenerator_Infusion_Offset')}
      />
      {@render name('PARAM_WeaponGenerator_Infusion_Row_Name', 'PARAM_WeaponGenerator_Infusion_Template_TT')}
      <TextField
        value={infusion.rowName}
        target={infusion.id}
        oncommit={(rowName, infusion) => edit({ infusion, rowName })}
        label={t('PARAM_WeaponGenerator_Infusion_Row_Name')}
      />
      {@render name('PARAM_WeaponGenerator_Infusion_Fmg_Title', 'PARAM_WeaponGenerator_Infusion_Template_TT')}
      <TextField
        value={infusion.title}
        target={infusion.id}
        oncommit={(title, infusion) => edit({ infusion, title })}
        label={t('PARAM_WeaponGenerator_Infusion_Fmg_Title')}
      />
    </div>
    <span class="hint">
      <span {@attach tooltip(t('PARAM_WeaponGenerator_Rules_TT'))}>{t('PARAM_WeaponGenerator_Rules')}</span>
    </span>
    {#each infusion.rules as rule (rule.id)}
      <Rule {rule} {param} />
    {:else}
      <span class="hint">{t('PARAM_WeaponGenerator_No_Rules')}</span>
    {/each}
    <Button
      onclick={() => run({ kind: 'AddRule', infusion: infusion.id })}
      tip={t('PARAM_WeaponGenerator_Add_Rule_TT')}
    >
      {t('PARAM_WeaponGenerator_Add_Rule')}
    </Button>
  {/if}
</div>

<style>
  .infusion {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    padding: 0.2rem 0.3rem;
    border: 1px solid var(--kit-line);
  }

  .top {
    display: flex;
    align-items: center;
    gap: 0.2rem;
  }

  .title {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 0.3rem;
    min-width: 0;
    padding: 0.2rem;
    border: none;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    cursor: pointer;
  }

  .off,
  .hint {
    color: var(--kit-muted);
  }

  .fields {
    display: grid;
    grid-template-columns: fit-content(40%) minmax(0, 1fr);
    align-items: center;
    gap: 0.3rem 0.5rem;
  }
</style>
