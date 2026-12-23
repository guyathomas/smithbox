<!-- The name beside an id, as GUI.DisplaySectionAlias: cut short at the edge, wrapped, or in full. -->
<script lang="ts">
  import { look } from './backend.svelte'
  import { tooltip } from './tooltip'

  interface Props {
    text: string
    /** Left out: wrapped or in full, by the user's setting. Rows of a VirtualList need `cut`. */
    mode?: 'cut' | 'wrap' | 'full'
    /** Another variable of the theme, such as `--ImGui_ParamRef_Text`. */
    color?: string
  }

  let { text, mode, color = '--ImGui_AliasName_Text' }: Props = $props()

  let short = $state(false)
  const shown = $derived(mode ?? (look.Interface_Alias_Wordwrap_General ? 'wrap' : 'full'))

  const measure = (event: Event & { currentTarget: HTMLElement }) => {
    const { scrollWidth, clientWidth } = event.currentTarget
    short = scrollWidth > clientWidth
  }
</script>

{#if text}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <span
    class={shown}
    style:color="var({color})"
    onpointerenter={measure}
    {@attach tooltip(shown === 'cut' && short ? text : undefined)}
  >
    {text}
  </span>
{/if}

<style>
  .cut {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .wrap {
    overflow-wrap: anywhere;
  }

  .full {
    white-space: nowrap;
  }
</style>
