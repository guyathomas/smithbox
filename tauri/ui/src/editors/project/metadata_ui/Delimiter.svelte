<!-- What is between the id and the name of a copied alias. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { Dialog, t, TextField } from '$lib/kit'

  interface Props {
    open: boolean
    value: string
    onapply: (text: string) => Promise<unknown>
  }

  let { open = $bindable(), value, onapply }: Props = $props()

  let draft = $state(untrack(() => value))
  const title = $derived(t('META_AliasMenu_Header_Export_Delimiter'))
</script>

<Dialog bind:open {title} width={24} onapply={() => onapply(draft)}>
  <p>{t('META_AliasMenu_Header_Export_Delimiter_TT')}</p>
  <TextField value={draft} label={title} maxlength={255} oncommit={(text) => void (draft = text)} />
</Dialog>

<style>
  p {
    margin: 0 0 0.6rem;
  }
</style>
