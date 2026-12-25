<!-- Which frame of a timeline is shown, by its number or by its label. -->
<script lang="ts">
  import { Select, t, tooltip } from '$lib/kit'
  import type { MovieLabel } from '../../../bindings/ed-texture/movies'
  import { labelOptions } from './scene'

  interface Props {
    frame: number
    count: number
    labels: readonly MovieLabel[]
    tip: string
    onshow: (frame: number) => void
  }
  let { frame, count, labels, tip, onshow }: Props = $props()

  const shown = $derived(t('TEXVIEW_Movie_Label_Frame', frame))
</script>

<div class="frames">
  <input
    type="range"
    min="0"
    max={count - 1}
    value={frame}
    aria-label={tip}
    aria-valuetext={shown}
    oninput={(event) => onshow(event.currentTarget.valueAsNumber)}
    {@attach tooltip(tip)}
  />
  <span>{shown}</span>
  {#if labels.length}
    <Select
      value=""
      text={t('TEXVIEW_Movie_Go_To_Label')}
      label={t('TEXVIEW_Movie_Go_To_Label')}
      options={labelOptions(labels)}
      onselect={(tag) => onshow(labels.find((label) => `${label.tag}` === tag)!.frame)}
    />
  {/if}
</div>

<style>
  .frames {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }

  input {
    flex: 0 1 12rem;
    min-width: 5rem;
  }
</style>
