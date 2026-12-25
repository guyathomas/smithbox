<!-- Below the properties: what uses the selected object, event or variable (`HavokBehaviorView.DisplayUsedBy` and the tables of
     `HavokEventView.cs` and `HavokVariableView.cs`). A click shows it in the outline. -->
<script lang="ts">
  import { useProject, type ListRow } from '$lib/api'
  import { Button, Section, t, tooltip, VirtualList, type MenuItem } from '$lib/kit'
  import { Job, report } from '$lib/shell'
  import type { BehaviorSelected } from '../../../bindings/ed-havok/behavior_ui'

  import { item } from '../../hkx/ui/menus'

  interface Props {
    selected: BehaviorSelected
    view: number
    onshow: (object: number) => void
  }
  let { selected, view, onshow }: Props = $props()
  const api = useProject()
  let isOpen = $state(true)

  const kind = $derived(
    selected.contents === 'Events' ? 'events' : selected.contents === 'Variables' ? 'variables' : 'objects',
  )
  const headings = {
    events: ['HAVOK_EventView_Uses', 'HAVOK_EventView_Uses_TT'],
    variables: ['HAVOK_VariableView_Bindings', 'HAVOK_VariableView_Bindings_TT'],
    objects: ['HAVOK_UsedBy_Header', 'HAVOK_UsedBy_Header_TT'],
  } as const
  function menu(row: ListRow | undefined): MenuItem[] {
    if (!row?.cells.length) return []
    const unlink = async () => {
      const failure = await editing.run((more) =>
        api.startTask('behavior/do', { view, action: { kind: 'Unlink', row: row.id } }, more),
      )
      if (failure) report(failure)
    }
    if (kind === 'objects') {
      const others = selected.uses - 1
      const tip = others ? t('HAVOK_UsedBy_Unlink_TT', others) : t('HAVOK_UsedBy_Unlink_Last_TT')
      return [item('HAVOK_UsedBy_Unlink', unlink, { tip })]
    }
    if (kind === 'variables') {
      return [
        item('HAVOK_BehaviorActions_Remove_Binding', unlink, { tip: t('HAVOK_BehaviorActions_Remove_Binding_TT') }),
      ]
    }
    const key = row.cells[3] ? 'HAVOK_BehaviorActions_Delete_Transition' : 'HAVOK_EventView_Set_None'
    return [item(key, unlink, { tip: t(`${key}_TT`) })]
  }
  const editing = new Job()
  const title = $derived(t(headings[kind][0], selected.uses))
  /** So many rows are shown without scrolling, as in C#. */
  const MOST = 8
</script>

{#snippet use({ cells }: ListRow)}
  {const [first = '', second = '', third, isTransition] = $derived(cells)}
  {#if kind === 'events'}
    <span
      class="cells event"
      {@attach tooltip(t(isTransition ? 'HAVOK_BehaviorView_Use_Transition_TT' : 'HAVOK_BehaviorView_Use_TT'))}
    >
      <span class="kit-cut">{first && t(`HAVOK_EventView_Kind_${first}`)}</span>
      <span class="kit-cut">{second}</span>
      <span class="muted kit-cut">{third}</span>
    </span>
  {:else if kind === 'variables'}
    <span class="cells" {@attach tooltip(t('HAVOK_VariableView_Bindings_Row_TT'))}>
      <span class="kit-cut">{first}</span>
      <span class="muted kit-cut">{second}</span>
    </span>
  {:else}
    <!-- The outline shows nodes only, so one that is between them leads to the node above it -->
    <span class="cells" {@attach tooltip(third ? t('HAVOK_UsedBy_Entry_Via_TT', third) : undefined)}>
      <span class="kit-cut">{first}</span>
      <span class="muted kit-cut">.{second}</span>
    </span>
  {/if}
{/snippet}

<div class="uses">
  <Section {title} tip={t(headings[kind][1])} bind:open={isOpen}>
    {#if isOpen}
      {#if selected.uses}
        <div style:height="calc({Math.min(selected.uses, MOST)} * var(--kit-row))" class="list">
          <VirtualList
            source="behavior/uses"
            args={{ view }}
            label={title}
            row={use}
            multiple={false}
            {menu}
            menuSelects={false}
            outdated={(event) =>
              (event.kind === 'view-changed' && event.project === api.id && event.editor === 'behavior') ||
              (event.kind === 'doc-changed' && event.project === api.id)
                ? 'list'
                : undefined}
          />
        </div>
      {:else if kind === 'events'}
        <p class="unused">{t('HAVOK_EventView_Unused')}</p>
      {/if}
      {#if selected.object !== null && selected.contents !== 'Outline'}
        {const object = $derived(selected.object)}
        <Button tip={t('HAVOK_UsedBy_Show_In_Outline_TT')} onclick={() => onshow(object)}>
          {t('HAVOK_UsedBy_Show_In_Outline')}
        </Button>
      {/if}
    {/if}
  </Section>
</div>

<style>
  .uses {
    flex: none;
    padding: 0.3rem 0.5rem;
    border-top: 1px solid var(--kit-line);
  }

  .list {
    margin-bottom: 0.3rem;
  }

  .cells {
    display: grid;
    flex: 1;
    grid-template-columns: 3fr 2fr;
    gap: 0.6rem;
    min-width: 0;
  }

  .event {
    grid-template-columns: 5.5rem 3fr 1fr;
  }

  .muted {
    color: var(--kit-muted);
  }

  .unused {
    margin: 0;
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
