<!-- Makes the infusions of the selected weapons (`ParamWeaponGenerator.cs`). -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import {
    Button,
    Checkbox,
    Combo,
    confirm,
    ErrorPanel,
    finishEdits,
    NumberField,
    Select,
    t,
    TextField,
    tooltip,
  } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { ExistingRows, GeneratorOptions } from '../../../bindings/ed-param/weapon_generator'
  import Section from '../finders_compare/Section.svelte'
  import { panelOutdated } from '../ui_shell_lists/shared'
  import Infusion from './Infusion.svelte'
  import { keptOf } from './state.svelte'

  const api = useProject()
  const view = useView()
  const kept = keptOf(api)

  const answer = resource(
    () => {
      void kept.round
      return api.call('param/weapon-generator/panel', { view: view.view })
    },
    { outdated: panelOutdated(api.id, () => view.view) },
  )
  const panel = $derived(answer.value)

  // Another program may have changed the file since
  void kept.load().catch(() => {})

  const run = (work: Promise<unknown>) => void work.catch(() => {})
  /** The page shows the failure, and the field its old value. */
  const options = (options: GeneratorOptions) => kept.change({ kind: 'Options', ...options })
  const set = (key: keyof GeneratorOptions) => (checked: boolean) => options({ [key]: checked })

  const existing: { value: ExistingRows; label: string }[] = $derived([
    { value: 'Skip', label: t('PARAM_WeaponGenerator_Existing_Skip') },
    { value: 'Overwrite', label: t('PARAM_WeaponGenerator_Existing_Overwrite') },
  ])
  const params = () =>
    api.call('param/weapon-generator/params').then((names) => names.map((name) => ({ value: name, label: name })))

  async function learn() {
    // With the mouse the last field may not have been left yet
    finishEdits()
    const count = panel?.infusions.length
    const question = {
      title: t('PARAM_WeaponGenerator_Learn'),
      text: t('PARAM_WeaponGenerator_Learn_Confirm', count),
      accept: t('PARAM_WeaponGenerator_Learn_Replace'),
      danger: true,
    }
    if (!count || (await confirm(question))) run(kept.learn())
  }

  async function clear() {
    const title = t('PARAM_WeaponGenerator_Clear_Infusions')
    const text = t('PARAM_WeaponGenerator_Clear_Infusions_TT')
    if (await confirm({ title, text, accept: title, danger: true })) run(kept.change({ kind: 'ClearInfusions' }))
  }

  function generate() {
    finishEdits()
    run(kept.generate(view.view))
  }

  const plan = $derived(panel?.plan)
  const hasPlan = $derived(!!plan && plan.create + (panel?.existing === 'Overwrite' ? plan.existing : 0) > 0)
</script>

{#snippet option(
  key: 'upgrades' | 'texts' | 'otherTexts' | 'overwriteTexts' | 'learnStats',
  text: string,
  tip = `${text}_TT`,
  disabled: boolean | string = false,
)}
  <Checkbox checked={panel![key]} onchange={set(key)} tip={t(tip)} {disabled}>{t(text)}</Checkbox>
{/snippet}

{#snippet name(text: string)}
  <span class="kit-cut" {@attach tooltip(t(`${text}_TT`))}>{t(text)}</span>
{/snippet}

<div class="generator">
  <p class="hint">{t('PARAM_WeaponGenerator_Hint')}</p>
  {#if kept.failed}<ErrorPanel error={kept.failed} compact />{/if}
  {#if answer.error}
    <ErrorPanel error={answer.error} onretry={answer.refresh} />
  {:else if panel?.isLoaded}
    {#if panel.problem && panel.problem !== kept.failed?.message}<ErrorPanel error={panel.problem} compact />{/if}
    <Section title={t('PARAM_WeaponGenerator_Header_Target')} tip={t('PARAM_WeaponGenerator_Header_Target_TT')}>
      <Combo
        value={panel.param}
        text={panel.param}
        options={params}
        onselect={(param) => options({ param })}
        label={t('PARAM_WeaponGenerator_Header_Target')}
        placeholder={t('PARAM_WeaponGenerator_Filter_Hint')}
        tip={t('PARAM_WeaponGenerator_Param_TT')}
        error={panel.hasParam ? undefined : t('PARAM_WeaponGenerator_Param_Missing', panel.param)}
      />
    </Section>
    <Section title={t('PARAM_WeaponGenerator_Header_Options')}>
      <div class="fields">
        {@render name('PARAM_WeaponGenerator_Id_Block')}
        <NumberField
          value={`${panel.idBlock}`}
          oncommit={(idBlock) => options({ idBlock })}
          label={t('PARAM_WeaponGenerator_Id_Block')}
        />
        {@render name('PARAM_WeaponGenerator_Existing')}
        <Select
          value={panel.existing}
          options={existing}
          onselect={(existing) => options({ existing: existing as ExistingRows })}
          label={t('PARAM_WeaponGenerator_Existing')}
          tip={t('PARAM_WeaponGenerator_Existing_TT')}
        />
      </div>
      {@render option('upgrades', 'PARAM_WeaponGenerator_Upgrade_Rows')}
      {@render option(
        'texts',
        'PARAM_WeaponGenerator_Generate_Fmg',
        'PARAM_WeaponGenerator_Texts_TT',
        !panel.hasTexts && t('PARAM_WeaponGenerator_No_Titles'),
      )}
      <div class="inner">
        {@render option('otherTexts', 'PARAM_WeaponGenerator_Copy_Slots', undefined, !panel.hasTexts || !panel.texts)}
        {@render option(
          'overwriteTexts',
          'PARAM_WeaponGenerator_Overwrite_Fmg',
          undefined,
          !panel.hasTexts || !panel.texts,
        )}
      </div>
    </Section>
    <Section title={t('PARAM_WeaponGenerator_Header_Infusions')} tip={t('PARAM_WeaponGenerator_Header_Infusions_TT')}>
      <div class="buttons">
        <Button
          disabled={kept.busy || !panel.hasParam}
          onclick={() => void learn()}
          tip={t('PARAM_WeaponGenerator_Learn_TT')}
        >
          {t('PARAM_WeaponGenerator_Learn')}
        </Button>
        <Button
          onclick={() => run(kept.change({ kind: 'AddInfusion' }))}
          tip={t('PARAM_WeaponGenerator_Add_Infusion_TT')}
        >
          {t('PARAM_WeaponGenerator_Add_Infusion')}
        </Button>
        <Button
          disabled={!panel.infusions.length}
          onclick={() => void clear()}
          tip={t('PARAM_WeaponGenerator_Clear_Infusions_TT')}
        >
          {t('PARAM_WeaponGenerator_Clear_Infusions')}
        </Button>
      </div>
      {@render option('learnStats', 'PARAM_WeaponGenerator_Learn_Stats')}
      <div class="fields inner">
        {#if panel.learnStats}
          {@render name('PARAM_WeaponGenerator_Stat_Fields')}
          <TextField
            value={panel.statFields}
            oncommit={(statFields) => options({ statFields })}
            label={t('PARAM_WeaponGenerator_Stat_Fields')}
          />
        {/if}
        {@render name('PARAM_WeaponGenerator_Group_Fields')}
        <TextField
          value={panel.groupFields}
          oncommit={(groupFields) => options({ groupFields })}
          label={t('PARAM_WeaponGenerator_Group_Fields')}
        />
      </div>
      {#if kept.learned}
        {const { infusions, bases, idBlock, rules, ignored } = $derived(kept.learned)}
        <div role="status">
          <p>
            {infusions
              ? t('PARAM_WeaponGenerator_Learn_Result', infusions, bases, idBlock, rules)
              : t('PARAM_WeaponGenerator_Learn_None', panel.param)}
          </p>
          {#if ignored.length}
            <p class="hint">{t('PARAM_WeaponGenerator_Learn_Ignored', ignored.join(', '))}</p>
          {/if}
        </div>
      {/if}
      {#each panel.infusions as infusion, index (infusion.id)}
        <Infusion {infusion} param={panel.param} isFirst={index === 0} isLast={index === panel.infusions.length - 1} />
      {:else}
        <p>{t('PARAM_WeaponGenerator_No_Infusions')}</p>
      {/each}
    </Section>
    <Section title={t('PARAM_WeaponGenerator_Header_Generate')} tip={t('PARAM_WeaponGenerator_Header_Generate_TT')}>
      {#if !plan}
        <p>{t('PARAM_WeaponGenerator_Select_Param', panel.param)}</p>
      {:else if !plan.bases && !plan.ignored}
        <p>{t('PARAM_WeaponGenerator_Select_Rows')}</p>
      {:else}
        <p>
          {t(
            'PARAM_WeaponGenerator_Plan',
            plan.create,
            plan.bases,
            panel.infusions.filter((infusion) => infusion.enabled).length,
          )}
        </p>
        {#if plan.existing}
          <p class="warning">
            {t(
              panel.existing === 'Skip' ? 'PARAM_WeaponGenerator_Plan_Skip' : 'PARAM_WeaponGenerator_Plan_Overwrite',
              plan.existing,
            )}
          </p>
        {/if}
        {#if plan.ignored}
          <p class="hint">{t('PARAM_WeaponGenerator_Plan_Not_Base', plan.ignored, panel.idBlock)}</p>
        {/if}
      {/if}
      <div class="buttons">
        <Button
          primary
          disabled={kept.busy || !hasPlan}
          onclick={generate}
          tip={t('PARAM_WeaponGenerator_Generate_Rows_TT')}
        >
          {t('PARAM_WeaponGenerator_Generate')}
        </Button>
        {#if kept.made}
          <Button onclick={() => (kept.made = undefined)}>{t('PARAM_WeaponGenerator_Clear_Result')}</Button>
        {/if}
      </div>
      {#if kept.made}
        {const { added, overwritten, bases, texts, failures } = $derived(kept.made)}
        <div role="status">
          <p>{t('PARAM_WeaponGenerator_Result_Rows', added, overwritten, bases)}</p>
          {#if texts}
            <p>
              {texts.hasTitles
                ? t('PARAM_WeaponGenerator_Result_Text', texts.added, texts.changed)
                : t('PARAM_WeaponGenerator_Result_Text_Unavailable')}
            </p>
          {/if}
          {#if failures.length}
            <p class="warning">{t('PARAM_WeaponGenerator_Failures')}</p>
            <ul class="warning kit-selectable">
              <!-- Nothing here has an ID, and the list never changes -->
              {#each failures as { infusion, field, reason, rows }, index (index)}
                <li>{t('PARAM_WeaponGenerator_Failure', infusion, field, reason, rows)}</li>
              {/each}
            </ul>
          {/if}
        </div>
      {/if}
    </Section>
  {/if}
</div>

<style>
  .generator {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }

  .hint {
    margin: 0;
    color: var(--kit-muted);
  }

  .fields {
    display: grid;
    grid-template-columns: fit-content(40%) minmax(0, 1fr);
    align-items: center;
    gap: 0.3rem 0.5rem;
  }

  .inner {
    margin-inline-start: 1.4rem;
  }

  .inner:not(.fields) {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  .buttons > :global(*) {
    flex: 1 0 auto;
  }

  .warning {
    color: var(--kit-warning);
  }

  ul {
    margin: 0;
    padding-inline-start: 1.2rem;
  }
</style>
