<!-- The actors of the cut, and new ones: for a character of the map, for a new one in it, or for none
     (`CutsceneActorsTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { ErrorPanel, IconButton, Section, Select, t, Table, tooltip } from '$lib/kit'
  import type { CutActorRow } from '../../../bindings/ed-cutscene/ui'
  import { run, useCutscenes } from '../ui/shared.svelte'
  import AddActor from './AddActor.svelte'

  const cutscenes = useCutscenes()
  const { api, outdated, ofView } = cutscenes
  const answer = resource(() => api.call('cutscene/actors', ofView()), { outdated })
  const shown = $derived(answer.value)
  const actors = $derived(shown?.actors ?? [])

  const columns = [
    { id: 'remove', label: '', share: 0.25 },
    { id: 'name', label: t('CUTSCENE_Properties_Name') },
    { id: 'model', label: t('CUTSCENE_Properties_Model'), share: 0.6 },
    { id: 'part', label: t('CUTSCENE_ActorsTool_Part'), share: 1.3 },
  ]
</script>

{#snippet looks({ actor, name, looks }: CutActorRow)}
  {#if looks.kind === 'equip'}
    <Select
      value={looks.value === 2 ? '2' : '0'}
      target={actor}
      options={[
        { value: '0', label: t('CUTSCENE_ActorsTool_Equip_Player') },
        { value: '2', label: t('CUTSCENE_ActorsTool_Equip_None') },
      ]}
      label={t('CUTSCENE_ActorsTool_Equip_Header')}
      tip={t('CUTSCENE_ActorsTool_Equip_TT', looks.value)}
      onselect={(value, actor) => api.call('cutscene/actors/equip', { ...ofView(), actor, value: Number(value) })}
    />
  {:else if looks.kind === 'player'}
    {t('CUTSCENE_ActorsTool_Player')}
  {:else if looks.kind === 'part'}
    {looks.name}{looks.charaInit === null ? '' : `  ${t('CUTSCENE_ActorsTool_CharaInit_Short', looks.charaInit)}`}
  {:else if looks.kind === 'unresolved'}
    <span class="warning" {@attach tooltip(t('CUTSCENE_ActorsTool_Unresolved_TT', name))}>
      {t('CUTSCENE_ActorsTool_Unresolved')}
    </span>
  {:else}-{/if}
{/snippet}

{#snippet cell(index: number, column: { id: string })}
  {const row = $derived(actors[index])}
  {#if row}
    {#if column.id === 'remove'}
      <IconButton
        icon="Times"
        plain
        label={t('CUTSCENE_Actor_Remove_TT', row.name)}
        onclick={() => run(api.call('cutscene/actors/remove', { ...ofView(), actor: row.actor }))}
      />
    {:else if column.id === 'name'}{row.name}
    {:else if column.id === 'model'}{row.model ?? '-'}
    {:else}{@render looks(row)}{/if}
  {/if}
{/snippet}

<div class="tool">
  {#if answer.error && !shown}
    <ErrorPanel error={answer.error} onretry={answer.refresh} />
  {:else if shown && shown.cut === null}
    <p>{t('CUTSCENE_Tool_No_Cut')}</p>
  {:else if shown}
    <Section title={t('CUTSCENE_ActorsTool_In_Cut_Header')} tip={t('CUTSCENE_ActorsTool_In_Cut_Header_TT')}>
      {#if actors.length}
        <Table
          {columns}
          count={actors.length}
          key={(index) => actors[index]!.actor}
          {cell}
          label={t('CUTSCENE_ActorsTool_In_Cut_Header')}
        />
      {:else}
        <p>{t('CUTSCENE_ActorsTool_None')}</p>
      {/if}
    </Section>
    {#if shown.canAdd}
      <AddActor {cutscenes} {shown} />
    {:else}
      <p>{t('CUTSCENE_Actor_Add_No_Hkt')}</p>
    {/if}
  {/if}
</div>

<style>
  .tool {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
