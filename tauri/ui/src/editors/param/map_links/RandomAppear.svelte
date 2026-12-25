<!-- The slots of `RandomAppearParam` (`RandomAppearPanel`): for which of the hundred numbers that a session draws the map
     objects with this row are there. -->
<script lang="ts">
  import { resource, useProject, type Event } from '$lib/api'
  import { Button, Icon, NumberField, Section, t, tooltip } from '$lib/kit'
  import { navigate, report } from '$lib/shell'
  import type { SlotChange } from '../../../bindings/ed-map/param-links'
  import { open } from './sections.svelte'
  import Users from './Users.svelte'

  const COLUMNS = 10

  let { view }: { view: number } = $props()

  const api = useProject()

  const answer = resource(() => api.call('map/random-appear', { view }), {
    outdated: (event: Event, value) =>
      (event.kind === 'view-changed' && event.project === api.id && event.editor === 'param' && event.view === view) ||
      (event.kind === 'doc-changed' &&
        event.project === api.id &&
        (!value || event.docs.some((doc) => value.docs.includes(doc)))),
  })
  const shown = $derived(answer.value)
  const row = $derived(shown?.row)
  const count = $derived(shown?.slots.filter(Boolean).length ?? 0)

  const change = (of: number, change: SlotChange) =>
    void api.call('map/random-appear/change', { row: of, change }).catch(report)

  /** The ID that the user typed for the other half, and the row it was for. */
  let typed = $state<{ row: number; id: number }>()
  const id = $derived(typed?.row === row ? typed!.id : (shown?.freeId ?? 0))
  const taken = resource(() => {
    void shown
    return row === undefined ? Promise.resolve(false) : api.call('map/random-appear/is-taken', { row, id })
  })
  const isWrong = $derived(taken.value === true || id < 0)

  /** The arrows move in the grid of slots. */
  function key(event: KeyboardEvent & { currentTarget: HTMLInputElement }) {
    const boxes = [...event.currentTarget.parentElement!.querySelectorAll('input')]
    const at = boxes.indexOf(event.currentTarget)
    const by = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -COLUMNS, ArrowDown: COLUMNS }[event.key]
    const next = by === undefined || at < 0 ? undefined : boxes[at + by]
    if (!next) return
    event.preventDefault()
    next.focus()
  }

  let last = $state(0)
</script>

{#if shown}
  <Section title={t('PARAM_RandomAppear_Header')} tip={t('PARAM_RandomAppear_Header_TT')} bind:open={open.slots}>
    {#if open.slots}
      <p {@attach tooltip(t('PARAM_RandomAppear_Count_TT'))}>
        {t('PARAM_RandomAppear_Count', count, shown.slots.length, count)}
      </p>
      <div class="slots" role="group" aria-label={t('PARAM_RandomAppear_Header')}>
        <span></span>
        {#each { length: COLUMNS } as _, column (column)}<span class="head" aria-hidden="true">+{column}</span>{/each}
        {#each shown.slots as on, slot (slot)}
          {#if slot % COLUMNS === 0}<span class="head" aria-hidden="true">{slot}</span>{/if}
          <input
            type="checkbox"
            checked={on}
            tabindex={slot === last ? 0 : -1}
            aria-label={t('PARAM_RandomAppear_Slot_TT', slot)}
            onfocus={() => (last = slot)}
            onkeydown={key}
            onchange={(event) => change(shown.row, { One: { slot, on: event.currentTarget.checked } })}
            {@attach tooltip(t('PARAM_RandomAppear_Slot_TT', slot))}
          />
        {/each}
      </div>
      <div class="line">
        <Button tip={t('PARAM_RandomAppear_All_TT')} onclick={() => change(shown.row, 'All')}>
          {t('PARAM_RandomAppear_All')}
        </Button>
        <Button tip={t('PARAM_RandomAppear_None_TT')} onclick={() => change(shown.row, 'None')}>
          {t('PARAM_RandomAppear_None')}
        </Button>
        <Button tip={t('PARAM_RandomAppear_Invert_TT')} onclick={() => change(shown.row, 'Invert')}>
          {t('PARAM_RandomAppear_Invert')}
        </Button>
      </div>
      {#if shown.sameId > 1}
        <p class="warning">
          <Icon name="ExclamationTriangle" />
          {t('PARAM_RandomAppear_Duplicate_ID', shown.sameId, shown.id)}
        </p>
      {/if}
      {#if shown.otherHalf}
        {const half = $derived(shown.otherHalf)}
        <div class="line">
          <span>{t('PARAM_RandomAppear_Complement')}</span>
          <Button
            tip={t('PARAM_RandomAppear_Complement_TT')}
            onclick={() => void navigate(`param/select/-1/${shown.param}/${half.id}`, api.id).catch(report)}
          >
            {`${half.id} ${half.name}`.trim()}
          </Button>
        </div>
      {:else}
        <p class="muted">{t('PARAM_RandomAppear_No_Complement')}</p>
        <div class="line">
          <span class="id" {@attach tooltip(t('PARAM_RandomAppear_Complement_ID_TT'))}>
            <NumberField
              value={String(id)}
              target={shown.row}
              label={t('PARAM_RandomAppear_Complement_ID')}
              error={taken.value ? t('PARAM_RandomAppear_Make_Complement_Taken_TT', id) : undefined}
              oncommit={(text, of) => {
                const next = Number(text)
                if (text.trim() && Number.isInteger(next)) typed = { row: of as number, id: next }
              }}
            />
          </span>
          <Button
            tip={taken.value
              ? t('PARAM_RandomAppear_Make_Complement_Taken_TT', id)
              : t('PARAM_RandomAppear_Make_Complement_TT')}
            disabled={isWrong}
            onclick={() =>
              void api.call('map/random-appear/add-other-half', { view, row: shown.row, id }).catch(report)}
          >
            {t('PARAM_RandomAppear_Make_Complement')}
          </Button>
        </div>
      {/if}
      <Users of={{ randomAppear: shown.id }} tip={t('PARAM_RandomAppear_Used_By_TT')} />
    {/if}
  </Section>
{/if}

<style>
  .slots {
    display: grid;
    grid-template-columns: 2rem repeat(10, 1.5rem);
    align-items: center;
    justify-items: center;
    row-gap: 0.1rem;
  }

  .slots input {
    margin: 0;
    accent-color: var(--ImGui_Input_CheckMark);
  }

  .head,
  .muted {
    color: var(--kit-muted);
  }

  .head {
    font-size: var(--kit-small);
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }

  .id {
    width: 8rem;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
