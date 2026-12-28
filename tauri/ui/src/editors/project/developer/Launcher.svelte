<script lang="ts">
  import { Button, Dialog, ErrorPanel, t } from '$lib/kit'
  let open = $state(false)
</script>

<Button onclick={() => (open = true)}>{t('DEV_Window_Developer_Panel')}</Button>
{#if open}
  <Dialog bind:open title={t('DEV_Window_Developer_Panel')} width={68}>
    {#await import('./Panel.svelte') then page}
      <page.default />
    {:catch error}
      <ErrorPanel {error} />
    {/await}
  </Dialog>
{/if}
