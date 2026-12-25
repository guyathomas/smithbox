<!-- A frame of the clip, which can be typed or taken from the playhead. -->
<script lang="ts">
  import { Button, t } from '$lib/kit'
  import Field from './Field.svelte'

  interface Props {
    /** The keys of its texts. */
    label: string
    tip: string
    value: number
    last: number
    /** The playhead. */
    now: number
  }
  let { label, tip, value = $bindable(), last, now }: Props = $props()
</script>

<div class="frame">
  <Field {label} {tip} bind:value range={{ min: 0, max: last, step: 1, perUnit: 1 }} />
  <Button tip={t('ANIM_Ik_Here_TT', now)} onclick={() => (value = now)}>{t('ANIM_Ik_Here')}</Button>
</div>

<style>
  .frame {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: baseline;
    gap: 0.4rem;
  }
</style>
