<!-- The states that a template adds. -->
<script lang="ts">
  import { Checkbox, Section, t, Table, tooltip } from '$lib/kit'
  import type { BehaviorTemplateNewState } from '../../../bindings/ed-havok/behavior_tools'
  import type { formsOf } from './state.svelte'

  interface Props {
    form: ReturnType<typeof formsOf>['templates']
    rows: BehaviorTemplateNewState[]
  }

  let { form, rows }: Props = $props()

  const exist = $derived(rows.filter(({ exists }) => exists).length)
  const columns = $derived([
    { id: 'include', label: '', share: 0.3 },
    { id: 'state', label: t('HAVOK_Templates_Column_State'), share: 1.2 },
    { id: 'animation', label: t('HAVOK_Templates_Column_Animation'), share: 1.2 },
    { id: 'events', label: t('HAVOK_Templates_Column_Events'), share: 2 },
  ])
</script>

{#snippet mark(text: string)}
  <span class="warning" {@attach tooltip({ text, wide: true })}>!</span>
{/snippet}

<Section title={t('HAVOK_Templates_Preview_Header')} tip={t('HAVOK_Templates_State_Preview_Header_TT')}>
  <p role="status">{t('HAVOK_Templates_State_Summary', rows.length, rows.length - exist, exist)}</p>
  {#if rows.length}
    <div class="table">
      <Table
        {columns}
        label={t('HAVOK_Templates_Preview_Header')}
        count={rows.length}
        key={(index) => `${rows[index]?.animation}/${index}`}
      >
        {#snippet cell(index, { id })}
          {const row = $derived(rows[index])}
          {#if !row}
            <!-- Fewer are left than were there a moment ago -->
          {:else if id === 'include'}
            {#if !row.exists}
              <Checkbox checked={row.isIncluded} label={row.name} onchange={(on) => form.include(row.animation, on)} />
            {/if}
          {:else if id === 'state'}
            <span
              class={['kit-cut', row.exists && 'hint']}
              {@attach tooltip(row.exists ? t('HAVOK_Templates_State_Exists_TT', row.name) : undefined)}
            >
              {row.name}
            </span>
            {#if !row.exists && row.users}
              {@render mark(t('HAVOK_Templates_Id_In_Use_TT', row.animation, row.users))}
            {/if}
          {:else if id === 'animation'}
            <span class="kit-cut">{row.animationName}</span>
            {#if row.isMissing}{@render mark(t('HAVOK_Register_No_Animation_File_TT', row.animationName))}{/if}
          {:else}
            <span class="events" {@attach tooltip({ text: t('HAVOK_Templates_Events_TT'), wide: true })}>
              {row.events}
            </span>
          {/if}
        {/snippet}
      </Table>
    </div>
  {/if}
</Section>

<style>
  .table {
    max-height: 22rem;
    overflow: auto;
  }

  .events {
    overflow-wrap: anywhere;
  }
</style>
