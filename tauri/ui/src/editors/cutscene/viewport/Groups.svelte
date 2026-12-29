<script lang="ts">
  import { Checkbox, Rows, SearchField, t, tooltip } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import type { Scenery, CutsceneChoice } from '../../../bindings/ed-cutscene/viewport'
  import { run } from '../ui/shared.svelte'

  let { map, choose }: { map: Scenery; choose: (c: CutsceneChoice) => Promise<unknown> } = $props()
  const cfg = settingsOf(['CutsceneEditor_Map_Use_Draw_Groups'])
  const active = $derived(cfg.values.CutsceneEditor_Map_Use_Draw_Groups ?? false)
  const standing = $derived(map.standing)
  const count = $derived(map.collisions.find((c) => c.name === standing.on)?.groups ?? 0)
  let filter = $state({ text: '', exact: false })
  const found = $derived.by(() => {
    const wanted = filter.text.trim().toLowerCase()
    return wanted
      ? map.collisions.filter(({ name }) =>
          filter.exact ? name.toLowerCase() === wanted : name.toLowerCase().includes(wanted),
        )
      : map.collisions
  })
  const stand = (collision: string | null) => run(choose({ kind: 'Stand', collision }))
</script>

{#snippet row(index: number)}
  {const item = $derived(found[index - 1])}
  {const selected = $derived((item?.name ?? null) === map.chosen)}
  <button
    class={{ selected }}
    type="button"
    aria-pressed={selected}
    onclick={() => stand(item?.name ?? null)}
    {@attach tooltip(t(item ? 'CUTSCENE_FiltersTool_Collision_List_TT' : 'CUTSCENE_FiltersTool_Collision_Auto_TT'))}
  >
    {#if item}
      {t(
        item.name === standing.under
          ? 'CUTSCENE_FiltersTool_Collision_Row_Under'
          : 'CUTSCENE_FiltersTool_Collision_Row',
        item.name,
        item.groups,
      )}
    {:else}
      {standing.under
        ? t('CUTSCENE_FiltersTool_Collision_Auto_Named', standing.under)
        : t('CUTSCENE_FiltersTool_Collision_Auto_None')}
    {/if}
  </button>
{/snippet}

<Checkbox
  checked={active}
  onchange={(on) => cfg.set({ CutsceneEditor_Map_Use_Draw_Groups: on })}
  tip={t('CUTSCENE_FiltersTool_Draw_Groups_TT')}
>
  {t('CUTSCENE_FiltersTool_Draw_Groups')}
</Checkbox>
<p>
  {#if !active}{t('CUTSCENE_FiltersTool_Groups_Off', standing.visible, map.parts)}
  {:else if !map.collisions.length}{t('CUTSCENE_FiltersTool_Groups_No_Collision', map.parts)}
  {:else if !standing.on}{t('CUTSCENE_FiltersTool_Groups_No_Hit', map.parts)}
  {:else}{t(
      standing.chosen ? 'CUTSCENE_FiltersTool_Groups_Chosen' : 'CUTSCENE_FiltersTool_Groups_Standing',
      standing.on,
      count,
      standing.visible,
      map.parts,
    )}{/if}
</p>
{#if active && map.collisions.length}
  <SearchField
    value={filter.text}
    exact={filter.exact}
    onfilter={(text, exact) => void (filter = { text, exact })}
    label={t('CUTSCENE_FiltersTool_Draw_Groups_Header')}
  />
  <div class="choices" style:height={Math.min(10, map.collisions.length + 1) * 1.6 + 'rem'}>
    <Rows count={found.length + 1} {row} />
  </div>
{/if}

<style>
  p {
    margin: 0;
  }
  .choices {
    border: 1px solid var(--ImGui_Border_Color);
  }
  button {
    width: 100%;
    height: 100%;
    border: 0;
    background: none;
    text-align: start;
    color: inherit;
    font: inherit;
    white-space: nowrap;
    text-overflow: ellipsis;
    overflow: hidden;
  }
  .selected {
    background: var(--ImGui_Header_Color);
  }
  button:hover {
    background: var(--ImGui_Header_Hovered_Color);
  }
</style>
