<!-- Objects of a model with a box each. -->
<script lang="ts">
  import { Button, Checkbox, t } from '$lib/kit'

  interface Props {
    label: string
    rows: readonly { place: number; text: string }[]
    ticked: (place: number) => boolean
    ontick: (place: number, on: boolean) => void
    onall: () => void
    onnone: () => void
    /** Texts of the two buttons, when they aren't those of Data Transfer. */
    all?: string
    none?: string
  }

  let { label, rows, ticked, ontick, onall, onnone, all, none }: Props = $props()
</script>

<div class="buttons">
  <Button onclick={onall} tip={all ? '' : t('MODEL_Transfer_Tick_All_TT')}>
    {all ?? t('MODEL_Transfer_Tick_All')}
  </Button>
  <Button onclick={onnone} tip={none ? '' : t('MODEL_Transfer_Tick_None_TT')}>
    {none ?? t('MODEL_Transfer_Tick_None')}
  </Button>
</div>
{#if rows.length}
  <div class="rows" role="group" aria-label={label}>
    {#each rows as { place, text } (place)}
      <div class="row">
        <Checkbox checked={ticked(place)} onchange={(on) => ontick(place, on)}>{text}</Checkbox>
      </div>
    {/each}
  </div>
{/if}

<style>
  .rows {
    max-height: 10rem;
    padding: 0.2rem 0.4rem;
    overflow: auto;
    border: 1px solid var(--kit-border);
  }

  /* Some models have hundreds of dummies */
  .row {
    content-visibility: auto;
    contain-intrinsic-height: 1.6rem;
  }
</style>
