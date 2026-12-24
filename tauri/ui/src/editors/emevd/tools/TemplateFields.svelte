<!-- The fields of the chosen template, what they make, and the buttons that insert it. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, finishEdits, Section, Select, t, TextField, tooltip } from '$lib/kit'
  import { navigate } from '$lib/shell'
  import type { EmevdFill, EmevdTemplateInfo, FillEmevdTemplate } from '../../../bindings/ed-emevd/tools'
  import { wholeOf } from '../ui/format'
  import { panelOutdated, run, type useEmevd } from '../ui/shared.svelte'
  import type { Forms } from './state.svelte'

  interface Props {
    template: EmevdTemplateInfo
    emevd: ReturnType<typeof useEmevd>
    forms: Forms
  }

  let { template, emevd, forms }: Props = $props()

  // The component is made anew for another template, and the view stays the same
  const { api, view } = (() => emevd)()
  const outdated = panelOutdated(api.id, () => view.view)
  const form = $derived(forms.templates)
  const fields = $derived(template.fields)
  const defaults = () => fields.map(({ fill }) => ({ ...fill }))
  const fills = $derived(forms.fills.get(template.id) ?? defaults())
  const isPlain = $derived(fills.every(({ mode }) => mode === 'Value'))

  function change(at: number, what: Partial<EmevdFill>) {
    forms.fills.set(
      template.id,
      fills.map((fill, index) => (index === at ? { ...fill, ...what } : fill)),
    )
  }

  const modes = $derived(
    (['Value', 'Range', 'List', 'Counter'] as const).map((value) => ({
      value,
      label: t(`EMEVD_TemplatesTool_Fill_Mode_${value}`),
      tip: t(`EMEVD_TemplatesTool_Fill_Mode_${value}_TT`),
    })),
  )
  type Part = [key: 'value' | 'from' | 'to' | 'step' | 'list', name: string, tip: string]
  const from: Part = ['from', 'Fill_From', 'Fill_From_TT']
  const parts: Record<EmevdFill['mode'], Part[]> = {
    Value: [['value', 'Fill_Mode_Value', '']],
    Range: [from, ['to', 'Fill_To', 'Fill_To_TT'], ['step', 'Fill_Step', 'Fill_Step_TT']],
    List: [['list', 'Fill_List_Hint', 'Fill_List_TT']],
    Counter: [
      ['from', 'Fill_Start', 'Fill_Start_TT'],
      ['step', 'Fill_Step', 'Fill_Counter_Step_TT'],
    ],
  }

  const asked = $derived<FillEmevdTemplate>({
    view: view.view,
    template: template.id,
    fills,
    only: form.onlyEntities ? form.only : null,
  })
  const answer = resource(() => api.call('emevd/templates/filled', asked), { outdated })
  const filled = $derived(answer.value)
  const filter = $derived(filled?.filter)
  const kinds = $derived([
    { value: 'All', label: t('EMEVD_TemplatesTool_Fill_Kind_All') },
    { value: 'Enemies', label: t('EMEVD_TemplatesTool_Fill_Kind_Enemies') },
    ...(filter?.kinds ?? []).map((kind) => ({ value: `:${kind}`, label: kind })),
  ])
  $effect(() => {
    // Another map may have nothing of the kind
    const { only } = form
    if (typeof only === 'object' && filter?.kinds && !filter.kinds.includes(only.Kind)) form.only = 'All'
  })

  // The ID of a new event: the next one that is free, until the user writes another
  const file = $derived(emevd.panel?.file?.read ? emevd.panel.file.file : undefined)
  const event = $derived(emevd.panel?.event ?? null)
  const place = $derived(`${file}/${event}`)
  let typed = $state.raw({ text: '', place: '' })
  const suggested = resource(
    async () => (file === undefined ? undefined : api.call('emevd/event/suggest-id', { file, after: event })),
    { outdated },
  )
  const idText = $derived(typed.place === place ? typed.text : String(suggested.value?.id ?? ''))
  const id = $derived.by(() => {
    const whole = wholeOf(idText)
    return whole === undefined || whole < 0 || whole > 0xffffffff ? undefined : whole
  })
  const idProblem = resource(
    async () =>
      file === undefined || !idText
        ? null
        : id === undefined
          ? t('EMEVD_Event_Id_Invalid')
          : api.call('emevd/event/check-id', { file, event: null, id }),
    { outdated },
  )

  // Several copies: they may only work in an event each
  const copies = $derived(filled?.problem ? 0 : (filled?.copies ?? 0))
  const hazards = $derived(filled?.hazards ?? [])
  const isForced = $derived(hazards.length > 0)
  const perCopy = $derived(copies > 1 && (isForced || form.perCopy))
  const isFree = $derived(id !== undefined && idProblem.value === null)
  const last = resource(
    async () =>
      perCopy && isFree && file !== undefined
        ? api.call('emevd/templates/last-id', { file, first: id!, count: copies })
        : undefined,
    { outdated },
  )

  function insertLines() {
    finishEdits()
    run(api.call('emevd/templates/insert-lines', asked))
  }
  function insertEvents() {
    finishEdits()
    if (id !== undefined) run(api.call('emevd/templates/insert-events', { ...asked, id, perCopy }))
  }
</script>

<Section title={t('EMEVD_TemplatesTool_Fields_Header')} tip={t('EMEVD_TemplatesTool_Fields_Header_TT')}>
  {#if !fields.length}<p>{t('EMEVD_TemplatesTool_No_Fields')}</p>{/if}
  {#each fields as { name, role, roleType, fill, uses, lines }, at (at)}
    {const { mode } = $derived(fills[at]!)}
    <div class="field" role="group" aria-label={name}>
      <span class="note">
        {name}
        {#if role !== 'None'}({t(`EMEVD_MassEditTool_Role_${role}`)}{roleType ? `: ${roleType}` : ''}){/if}
      </span>
      <div class="inputs">
        <div class="mode">
          <Select
            value={mode}
            options={modes}
            onselect={(mode) => change(at, { mode: mode as EmevdFill['mode'] })}
            label={name}
            tip={t('EMEVD_TemplatesTool_Fill_Mode_TT')}
          />
        </div>
        {#each parts[mode] as [key, part, tip] (key)}
          <!-- Written as it is typed: nothing is changed before Insert, and the preview follows -->
          <div class="part" oninput={(event) => change(at, { [key]: (event.target as HTMLInputElement).value })}>
            <TextField
              value={fills[at]![key]}
              label={t(`EMEVD_TemplatesTool_${part}`)}
              placeholder={key === 'value' ? undefined : t(`EMEVD_TemplatesTool_${part}`)}
              oncommit={(text) => change(at, { [key]: text })}
              {@attach tooltip(
                tip
                  ? t(`EMEVD_TemplatesTool_${tip}`)
                  : t('EMEVD_TemplatesTool_Field_TT', fill.value, uses, lines.join(', ')),
              )}
            />
          </div>
        {/each}
      </div>
    </div>
  {/each}
  {#if filter}
    {const { map, field } = $derived(filter)}
    {#if filter.kinds}
      <Checkbox
        checked={form.onlyEntities}
        onchange={(on) => void (form.onlyEntities = on)}
        tip={t('EMEVD_TemplatesTool_Fill_Only_Entities_TT', field)}
      >
        {t('EMEVD_TemplatesTool_Fill_Only_Entities', map)}
      </Checkbox>
      {#if form.onlyEntities}
        <Select
          value={typeof form.only === 'object' ? `:${form.only.Kind}` : form.only}
          options={kinds}
          onselect={(kind) =>
            void (form.only = kind === 'All' || kind === 'Enemies' ? kind : { Kind: String(kind).slice(1) })}
          label={t('EMEVD_TemplatesTool_Fill_Only_Entities', map)}
          tip={t('EMEVD_TemplatesTool_Fill_Kind_TT')}
        />
      {/if}
    {:else}
      <p>{t('EMEVD_TemplatesTool_Fill_Map_Not_Loaded', map)}</p>
      <div class="buttons">
        <Button tip={t('EMEVD_Picker_Load_Map_TT')} onclick={() => run(navigate(`map/load/${map}`, api.id))}>
          {t('EMEVD_Picker_Load_Map', map)}
        </Button>
      </div>
    {/if}
  {/if}
  {#if filled && copies && !isPlain}
    <div role="status">
      <p>{t('EMEVD_TemplatesTool_Fill_Preview', copies, filled.lines)}</p>
      {#if filled.skipped && filter}
        <p class="note">{t('EMEVD_TemplatesTool_Fill_Skipped', filled.skipped, filter.map)}</p>
      {/if}
      {#each filled.values as { name, text }, at (at)}
        <p class="note">{t('EMEVD_TemplatesTool_Fill_Values', name, text)}</p>
      {/each}
    </div>
  {/if}
  {#if fields.length}
    <div class="buttons">
      <Button tip={t('EMEVD_TemplatesTool_Defaults_TT')} onclick={() => void forms.fills.delete(template.id)}>
        {t('EMEVD_TemplatesTool_Defaults')}
      </Button>
    </div>
  {/if}
</Section>

<Section title={t('EMEVD_TemplatesTool_Insert_Header')} tip={t('EMEVD_TemplatesTool_Insert_Header_TT')}>
  {#if answer.error}<ErrorPanel error={answer.error} compact />{/if}
  {#if filled?.problem}<p class="warning" role="status">{filled.problem}</p>{/if}
  {#if file !== undefined}
    <div oninput={(event) => void (typed = { text: (event.target as HTMLInputElement).value, place })}>
      <TextField
        value={idText}
        label={t('EMEVD_TemplatesTool_New_Id_Hint')}
        placeholder={t('EMEVD_TemplatesTool_New_Id_Hint')}
        error={idProblem.value ?? undefined}
        oncommit={(text) => void (typed = { text, place })}
        {@attach tooltip(t('EMEVD_TemplatesTool_New_Id_TT'))}
      />
    </div>
  {/if}
  {#if copies > 1}
    {#if isForced}
      {const reasons = $derived(hazards.map((hazard) => t(`EMEVD_TemplatesTool_Hazard_${hazard}`)))}
      <p class="warning">{t('EMEVD_TemplatesTool_Hazard', reasons.join(' '))}</p>
    {/if}
    <Checkbox
      checked={perCopy}
      onchange={(on) => void (form.perCopy = on)}
      disabled={isForced && t('EMEVD_TemplatesTool_Per_Copy_Forced_TT')}
      tip={isForced ? undefined : t('EMEVD_TemplatesTool_Per_Copy_TT')}
    >
      {t('EMEVD_TemplatesTool_Per_Copy', copies)}
    </Checkbox>
    {#if perCopy && isFree && last.value}
      <p class="note">{t('EMEVD_TemplatesTool_Per_Copy_Ids', id!, last.value.id)}</p>
    {/if}
  {/if}
  <div class="buttons">
    <Button
      tip={t('EMEVD_TemplatesTool_Insert_Lines_TT')}
      disabled={!copies || (event === null && t('EMEVD_TemplatesTool_Need_Event'))}
      onclick={insertLines}
    >
      {t('EMEVD_TemplatesTool_Insert_Lines')}
    </Button>
    <Button
      tip={t('EMEVD_TemplatesTool_Insert_Event_TT')}
      disabled={!copies || file === undefined || !isFree}
      onclick={insertEvents}
    >
      {t(`EMEVD_TemplatesTool_Insert_Event${perCopy ? 's' : ''}`)}
    </Button>
  </div>
  {#if event === null}<p>{t('EMEVD_TemplatesTool_Need_Event')}</p>{/if}
</Section>

<style>
  .field {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .inputs,
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  .mode {
    flex: 0 0 6.5rem;
  }

  .part {
    flex: 1 1 4rem;
    min-width: 0;
  }

  .note {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
