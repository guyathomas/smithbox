<!-- Which bone of the source each bone follows (`AnimationRetargetMapTable.cs`). -->
<script lang="ts">
  import { Button, Checkbox, Combo, Section, t, Table, TextField, type TableColumn } from '$lib/kit'
  import type { RetargetMap, RetargetMatch } from '../../../bindings/ed-animation/retarget'

  interface Props {
    map: RetargetMap
    /** The bones of the source. */
    source: string[]
    /** Those that were set by hand. */
    picks: Record<string, string>
    filter: string
    unmatched: boolean
    /** An empty name for a bone without a pair. */
    onpick: (bone: string, source: string) => void
    onclear: () => void
    onselect: (bone: number) => void
  }
  let { map, source, picks, filter = $bindable(), unmatched = $bindable(), onpick, onclear, onselect }: Props = $props()

  const has = (text: string | undefined) => !!text?.toLowerCase().includes(filter.toLowerCase())
  const rows = $derived(
    map.bones
      .map((bone, index) => ({ ...bone, index, from: bone.source === null ? undefined : source[bone.source] }))
      .filter(({ name, from }) => (!unmatched || from === undefined) && (!filter || has(name) || has(from))),
  )
  const count = (kind: RetargetMatch) => map.bones.filter((bone) => bone.kind === kind).length
  const mapped = $derived(map.bones.filter((bone) => bone.source !== null).length)
  const picked = $derived(Object.keys(picks).length)
  const none = $derived(t('ANIM_Retarget_No_Bone'))
  const options = $derived([
    { value: '', label: none },
    ...source.map((name, at) => ({ value: String(at), label: name })),
  ])
  const columns = $derived<TableColumn[]>([
    { id: 'bone', label: t('ANIM_Retarget_Target_Bone'), share: 5 },
    { id: 'source', label: t('ANIM_Retarget_Source_Bone'), share: 5 },
    { id: 'match', label: t('ANIM_Retarget_Match'), share: 2 },
  ])
</script>

<Section title={t('ANIM_Retarget_Map')} tip={t('ANIM_Retarget_Map_TT')}>
  <p class="muted">
    {t(
      'ANIM_Retarget_Map_Summary',
      mapped,
      map.bones.length,
      count('Exact'),
      count('Name'),
      count('Mirror'),
      count('Manual'),
    )}
  </p>
  <div class="line">
    <TextField
      value={filter}
      label={`${t('ANIM_Retarget_Map')} ${t('ANIM_Filter_Hint')}`}
      placeholder={t('ANIM_Filter_Hint')}
      oncommit={(text) => void (filter = text)}
    />
    <Checkbox checked={unmatched} onchange={(on) => void (unmatched = on)}>
      {t('ANIM_Retarget_Unmatched_Only')}
    </Checkbox>
    <Button tip={t('ANIM_Retarget_Clear_Picks_TT')} disabled={!picked} onclick={onclear}>
      {t('ANIM_Retarget_Clear_Picks', picked)}
    </Button>
  </div>
  <div class="bones">
    <Table {columns} label={t('ANIM_Retarget_Map')} count={rows.length} key={(at) => rows[at]!.index} rowHeight={1.8}>
      {#snippet cell(at: number, { id: column }: TableColumn)}
        {const row = $derived(rows[at])}
        {#if !row}{:else if column === 'bone'}
          <button
            type="button"
            style:padding-left="{Math.min(row.depth, 20) * 0.35}rem"
            onclick={() => onselect(row.index)}
          >
            {row.name}
          </button>
        {:else if column === 'source'}
          <Combo
            value={row.source === null ? '' : String(row.source)}
            target={row.name}
            {options}
            label={`${t('ANIM_Retarget_Source_Bone')} ${row.name}`}
            onselect={(value, bone) => onpick(bone, value === '' ? '' : source[Number(value)]!)}
          />
        {:else}
          <span class="muted">{t(`ANIM_Retarget_Match_${row.kind}`)}</span>
        {/if}
      {/snippet}
    </Table>
  </div>
</Section>

<style>
  .bones {
    display: flex;
    flex-direction: column;
    height: 17rem;
  }

  button {
    overflow: hidden;
    width: 100%;
    border: none;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }

  button:hover {
    background: var(--ImGui_Selection_Hover);
  }
</style>
