<script lang="ts">
  import { Button, t } from '$lib/kit'
  let { start = $bindable(), count, size }: { start: number; count: number; size: number } = $props()
</script>

{#if count > size}
  <div>
    <Button plain disabled={start === 0} onclick={() => (start = Math.max(0, start - size))}>
      {t('MAP_Query_Previous')}
    </Button>
    <span>{t('MAP_Query_Counter', start + 1, Math.min(count, start + size), count)}</span>
    <Button plain disabled={start + size >= count} onclick={() => (start += size)}>{t('MAP_Query_More')}</Button>
  </div>
{/if}

<style>
  div {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 0.3rem;
  }
</style>
