<!-- The clips that a template adds, by their animations. -->
<script lang="ts">
  import { Checkbox, Section, t, Table, tooltip } from '$lib/kit'
  import type { BehaviorTemplateClip } from '../../../bindings/ed-havok/behavior_tools'
  import type { formsOf } from './state.svelte'

  interface Props {
    form: ReturnType<typeof formsOf>['templates']
    rows: BehaviorTemplateClip[]
    /** How many are added. */
    clips: number
  }

  let { form, rows, clips }: Props = $props()

  const count = (status: BehaviorTemplateClip['status']) => rows.filter((row) => row.status === status).length
  const shown = $derived(
    rows.filter(
      ({ status }) => status === 'Add' || (status === 'Registered' ? form.showRegistered : form.showNoSelector),
    ),
  )

  const STATUS = {
    Add: { key: 'HAVOK_Templates_Status_Add', tone: 'good' },
    Registered: { key: 'HAVOK_Templates_Status_Registered', tone: 'hint' },
    NoSelector: { key: 'HAVOK_Templates_Status_No_Selector', tone: 'warning' },
  } as const

  const selectors = ({ targets }: BehaviorTemplateClip) =>
    targets.map(({ selector, hasClip }) => `${hasClip ? '=' : '+'}${selector}`).join('  ')
  const about = ({ targets }: BehaviorTemplateClip) =>
    [
      t('HAVOK_Templates_Selectors_TT'),
      ...targets.map(({ selector, offsetType, hasClip, copyOf }) => {
        const what = hasClip
          ? t('HAVOK_Register_Target_Has')
          : copyOf
            ? t('HAVOK_Templates_Target_Copy', copyOf)
            : t('HAVOK_Register_Target_Add')
        return `${selector} (${offsetType}): ${what}`
      }),
    ].join('\n')

  const columns = $derived([
    { id: 'include', label: '', share: 0.3 },
    { id: 'animation', label: t('HAVOK_Templates_Column_Animation'), share: 1.4 },
    { id: 'status', label: t('HAVOK_Templates_Column_Status'), share: 1 },
    { id: 'selectors', label: t('HAVOK_Templates_Column_Selectors'), share: 2.6 },
  ])
</script>

<Section title={t('HAVOK_Templates_Preview_Header')} tip={t('HAVOK_Templates_Preview_Header_TT')}>
  <p role="status">
    {t('HAVOK_Templates_Summary', rows.length, count('Add'), count('Registered'), count('NoSelector'), clips)}
  </p>
  <div class="choices">
    <Checkbox checked={form.showRegistered} onchange={(on) => void (form.showRegistered = on)}>
      {t('HAVOK_Templates_Show_Registered')}
    </Checkbox>
    <Checkbox
      checked={form.showNoSelector}
      onchange={(on) => void (form.showNoSelector = on)}
      tip={t('HAVOK_Templates_Show_No_Selector_TT')}
    >
      {t('HAVOK_Templates_Show_No_Selector')}
    </Checkbox>
  </div>
  {#if shown.length}
    <div class="table" style:--rows={shown.length}>
      <Table
        {columns}
        label={t('HAVOK_Templates_Preview_Header')}
        count={shown.length}
        key={(index) => shown[index]?.animation ?? -1}
        rowHeight={1.7}
      >
        {#snippet cell(index, { id })}
          {const row = $derived(shown[index])}
          {#if !row}
            <!-- Fewer are left than were there a moment ago -->
          {:else if id === 'include'}
            {#if row.status === 'Add'}
              <Checkbox checked={row.isIncluded} label={row.name} onchange={(on) => form.include(row.animation, on)} />
            {/if}
          {:else if id === 'animation'}
            <span class="kit-cut" {@attach tooltip(row.group)}>{row.name}</span>
            {#if row.isMissing}
              <span
                class="warning"
                {@attach tooltip({ text: t('HAVOK_Register_No_Animation_File_TT', row.name), wide: true })}
              >
                !
              </span>
            {/if}
          {:else if id === 'status'}
            {const { key, tone } = $derived(STATUS[row.status])}
            <span class={['kit-cut', tone]} {@attach tooltip({ text: t(`${key}_TT`), wide: true })}>{t(key)}</span>
          {:else}
            <span class="kit-cut" {@attach tooltip(row.targets.length ? { text: about(row), wide: true } : undefined)}>
              {selectors(row) || '-'}
            </span>
          {/if}
        {/snippet}
      </Table>
    </div>
  {/if}
</Section>

<style>
  .table {
    display: flex;
    flex-direction: column;
    height: calc((min(var(--rows), 13) + 1) * 1.7rem + 1rem);
  }
</style>
