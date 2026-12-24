<!-- Puts the layout of its type on an event that it doesn't fit, after saying what is lost by that. -->
<script lang="ts">
  import { Button, t, Table } from '$lib/kit'
  import type { ForcedChange, ForcedLayout } from '../../../bindings/ed-tae/ui'

  const { forced, onapply }: { forced: ForcedLayout; onapply: () => void } = $props()

  const texts = 'TAE_PropertiesWindow_Force_Template'
  const columns = [
    { id: 'offset', label: t(`${texts}_Column_Offset`) },
    { id: 'field', label: t(`${texts}_Column_Field`), share: 3 },
    { id: 'old', label: t(`${texts}_Column_File`) },
    { id: 'new', label: t(`${texts}_Column_Template`) },
  ]
  const title = $derived(t(`${texts}_Header`, forced.name))
</script>

<details>
  <summary>{title}</summary>
  {#if forced.error !== null}
    <p>{t(`${texts}_Unreadable`, forced.error)}</p>
  {:else}
    <p>{t(`${texts}_Summary`, forced.count, forced.fixed, forced.dropped)}</p>
    {#if forced.changes.length}
      <div class="changes">
        <Table {columns} count={forced.changes.length} label={title}>
          {#snippet cell(index, { id })}{forced.changes[index]?.[id as keyof ForcedChange]}{/snippet}
        </Table>
      </div>
    {/if}
    {#if forced.count > forced.changes.length}
      <p>{t(`${texts}_More`, forced.count - forced.changes.length)}</p>
    {/if}
    <p>{t(`${texts}_Warning`)}</p>
    <Button onclick={onapply}>{t(`${texts}_Apply`)}</Button>
  {/if}
</details>

<style>
  details {
    margin: 0.3rem;
  }

  p {
    margin: 0.3rem 0;
  }

  .changes {
    max-height: 14rem;
    overflow: auto;
  }
</style>
