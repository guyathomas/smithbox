<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, t } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { GiveSpEffects } from '../../../bindings/ed-param/reloader'
  import Section from '../finders_compare/Section.svelte'
  import Outcome from './Outcome.svelte'
  import { keptOf } from './state.svelte'

  let { spEffects, unavailable }: { spEffects: GiveSpEffects; unavailable: string | null } = $props()

  const view = useView()
  const kept = keptOf(useProject())
</script>

<div class="page">
  <p>{t('PARAM_Tools_SpEffectGib_Hint')}</p>
  {#if !spEffects.hasParam}
    <p>{t('PARAM_Tools_SpEffectGib_Select_Param', spEffects.param)}</p>
  {:else if !spEffects.row}
    <p>{t('PARAM_Tools_SpEffectGib_No_Active_Row')}</p>
  {:else}
    <Section title={t('PARAM_Tools_SpEffectGib_SpEffect_Header')} tip={t('PARAM_Tools_SpEffectGib_SpEffect_Header_TT')}>
      <p class="kit-selectable">{spEffects.row.label}</p>
    </Section>
    <Section title={t('PARAM_Tools_SpEffectGib_Actions_Header')} tip={t('PARAM_Tools_SpEffectGib_Actions_Header_TT')}>
      <Button
        primary
        disabled={unavailable ?? kept.giving}
        onclick={() => void kept.giveSpEffect(view.view)}
        tip={t('PARAM_Tools_SpEffectGib_Action_Give_TT')}
      >
        {t('PARAM_Tools_SpEffectGib_Action_Give')}
      </Button>
      <Outcome page="spEffects" {unavailable} />
    </Section>
  {/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }

  p {
    margin: 0;
  }
</style>
