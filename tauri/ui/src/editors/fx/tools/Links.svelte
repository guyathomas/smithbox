<!-- A list whose lines open something. High enough for ten of them. -->
<script lang="ts">
  import { Button, Rows, t } from '$lib/kit'

  interface Link {
    label: string
    /** Left out: it can't be opened, and `why` says why. */
    open?: (() => void) | undefined
    why?: string
  }
  let { links, label }: { links: Link[]; label: string } = $props()

  const HEIGHT = 1.6
</script>

{#snippet line(at: number)}
  {const link = $derived(links[at])}
  {#if link}
    <div class="line">
      <Button plain disabled={link.open ? false : (link.why ?? true)} onclick={link.open}>{link.label}</Button>
    </div>
  {/if}
{/snippet}

{#if links.length}
  <div class="links" style:height="{Math.min(links.length, 10) * HEIGHT + 0.3}rem">
    <Rows count={links.length} row={line} rowHeight={HEIGHT} aria-label={label} />
  </div>
{:else}
  <p class="muted">{t('FX_EffectList_None')}</p>
{/if}

<style>
  .links {
    display: grid;
    border: 1px solid var(--kit-line);
    overflow: hidden;
  }

  .line {
    height: 1.6rem;
    white-space: nowrap;
  }
</style>
