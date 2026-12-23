<!-- The texts to replace, and by what. -->
<script lang="ts">
  import { Button, IconButton, t, TextField } from '$lib/kit'
  import Section from './Section.svelte'
  import type { NamesDraft } from './state.svelte'

  let { draft }: { draft: NamesDraft } = $props()

  const target = $derived(t('PARAM_RowNameManip_Target_Strings_Header'))
</script>

<Section title={target} tip={t('PARAM_RowNameManip_Target_Strings_Header_TT')}>
  {#each draft.texts as text, index (index)}
    <TextField
      value={text}
      target={index}
      label={`${target} ${index + 1}`}
      placeholder={t('PARAM_RowNameManip_Target_String_Entry_TT')}
      oncommit={(text, index) => void (draft.texts[index] = text)}
    />
  {/each}
  <div class="buttons">
    <IconButton
      icon="Plus"
      label={t('PARAM_RowNameManip_Target_String_Add_TT')}
      onclick={() => void draft.texts.push('')}
    />
    <IconButton
      icon="Minus"
      label={t('PARAM_RowNameManip_Target_String_Remove_TT')}
      disabled={draft.texts.length < 2}
      onclick={() => void draft.texts.pop()}
    />
    <Button tip={t('PARAM_RowNameManip_Target_String_Reset_TT')} onclick={() => (draft.texts = [''])}>
      {t('PARAM_RowNameManip_Target_String_Reset')}
    </Button>
  </div>
</Section>
<Section
  title={t('PARAM_RowNameManip_Replacement_String_Header')}
  tip={t('PARAM_RowNameManip_Replacement_String_Header_TT')}
>
  <TextField
    value={draft.by}
    label={t('PARAM_RowNameManip_Replacement_String_Header')}
    oncommit={(text) => void (draft.by = text)}
  />
</Section>

<style>
  .buttons {
    display: flex;
    gap: 0.4rem;
  }
</style>
