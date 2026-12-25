<!-- Adds a category of animations, or states, by a pattern (`HavokBehaviorTemplatesTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, finishEdits, IconButton, Section, Select, t, tooltip } from '$lib/kit'
  import type { BehaviorTemplateInfo, BehaviorTemplateInputs } from '../../../bindings/ed-havok/behavior_tools'
  import { copyText, useBehavior } from '../ui/shared.svelte'
  import Choice from './Choice.svelte'
  import IntField from './IntField.svelte'
  import Page from './Page.svelte'
  import { formsOf } from './state.svelte'
  import TemplateClips from './TemplateClips.svelte'
  import TemplateStates from './TemplateStates.svelte'

  const { api, of, info, havok } = useBehavior()
  const form = formsOf(api.id, of.view).templates
  const { loading, applying } = form

  function load() {
    void loading.run((options) => {
      const task = api.startTask('behavior/templates/load', of, options)
      void task.done.then((loaded) => form.load(loaded)).catch(() => undefined)
      return task
    })
  }
  if (!form.loaded && !loading.running) load()

  const { template, inputs, loaded } = $derived(form)
  const answer = resource(
    () => {
      const { template, inputs, index } = form
      if (!template || !inputs) return Promise.resolve(null)
      return api.call('behavior/template/plan', { ...of, template: index, inputs })
    },
    {
      outdated: (event) => havok.isMine(event) || (event.kind === 'doc-changed' && event.project === api.id),
    },
  )
  const plan = $derived(answer.value)
  const what = $derived(plan?.what)

  function apply() {
    // With the mouse the last field may not have been left yet
    finishEdits()
    const args = { ...of, template: form.index, inputs: form.inputs! }
    void applying.run((options) => {
      const task = api.startTask('behavior/template/apply', args, options)
      void task.done.then((text) => (form.result = text)).catch(() => undefined)
      return task
    })
  }

  const NUMBERS = {
    category: 'HAVOK_Templates_Category',
    first: 'HAVOK_Templates_First_Id',
    count: 'HAVOK_Templates_Count',
    step: 'HAVOK_Templates_Step',
    reference: 'HAVOK_Templates_Reference',
  } as const
  type Name = keyof typeof NUMBERS
</script>

{#snippet number(
  name: Name,
  template: BehaviorTemplateInfo,
  inputs: BehaviorTemplateInputs,
  key: string = NUMBERS[name],
  tip = `${key}_TT`,
)}
  {const { min, max } = $derived(template[name])}
  <span class="kit-cut" aria-hidden="true">{t(key)}</span>
  <IntField
    value={inputs[name]}
    {min}
    {max}
    label={t(key)}
    tip={t(tip, min, max)}
    onchange={(value) => form.set({ [name]: value })}
  />
{/snippet}

<Page hint={t('HAVOK_Templates_Hint')}>
  {#if loading.error ?? applying.error ?? answer.error}
    <ErrorPanel error={loading.error ?? applying.error ?? answer.error} compact />
  {/if}
  {#if loaded}
    <Section
      title={t('HAVOK_Templates_Template_Header')}
      tip={t('HAVOK_Templates_Template_Header_TT', loaded.appFolder, loaded.projectFolder)}
    >
      <div class="line">
        {#if template}
          <Select
            value={String(form.index)}
            options={loaded.templates.map(({ name, description, isFromProject }, index) => ({
              value: String(index),
              label: isFromProject ? `${name}  ${t('HAVOK_Templates_Project_Mark')}` : name,
              tip: description,
            }))}
            label={t('HAVOK_Templates_Template_Header')}
            onselect={(index) => form.pick(Number(index))}
          />
        {:else}
          <p>{t('HAVOK_Templates_None')}</p>
        {/if}
        <IconButton
          icon="Refresh"
          label={t('HAVOK_Templates_Reload')}
          tip={t('HAVOK_Templates_Reload_TT')}
          disabled={!!loading.running}
          onclick={load}
        />
      </div>
      {#each loaded.errors as error (error)}<p class="warning">{error}</p>{/each}
      {#if template?.description}<p>{template.description}</p>{/if}
      {#if info.value === null}<p>{t('HAVOK_Templates_Needs_File')}</p>{/if}
      {#if plan?.otherFile}
        <p class="warning">{t('HAVOK_Templates_Other_File', plan.otherFile.wanted, plan.otherFile.shown)}</p>
      {/if}
    </Section>
  {/if}

  {#if template && inputs && plan && what}
    {#if what.kind === 'NoMachine'}
      <p class="invalid">{t('HAVOK_Templates_No_Machine', what.machine)}</p>
    {:else if what.kind === 'NoState'}
      <p class="invalid">{t('HAVOK_Templates_No_Template_State', what.machine, what.pattern)}</p>
    {:else}
      {#if what.kind === 'Clips'}
        <Section title={t('HAVOK_Templates_Inputs_Header')} tip={t('HAVOK_Templates_Inputs_Header_TT')}>
          <div class="fields">
            {@render number('category', template, inputs)}
            {#if what.inUse}
              <p class="warning wide">{t('HAVOK_Templates_Category_In_Use', what.category, what.inUse)}</p>
            {/if}
            {@render number(
              'reference',
              template,
              inputs,
              NUMBERS.reference,
              template.needsReference ? 'HAVOK_Templates_Reference_Required_TT' : 'HAVOK_Templates_Reference_TT',
            )}
            {#if inputs.reference >= 0 && !what.referenceInUse}
              <p class="warning wide">{t('HAVOK_Templates_Reference_Unused', what.reference)}</p>
            {:else if inputs.reference >= 0 && inputs.reference === inputs.category}
              <p class="warning wide">{t('HAVOK_Templates_Reference_Same')}</p>
            {/if}
          </div>
          {#if !template.needsReference && template.groups.length}
            <Choice
              value={inputs.fromReference && inputs.reference >= 0 ? 'Reference' : 'Groups'}
              options={(['Groups', 'Reference'] as const).map((source) => ({
                value: source,
                label: t(`HAVOK_Templates_Source_${source}`),
                tip: t(`HAVOK_Templates_Source_${source}_TT`),
                disabled: source === 'Reference' && inputs.reference < 0,
              }))}
              label={t('HAVOK_Templates_Source')}
              onselect={(source) => form.set({ fromReference: source === 'Reference' })}
            />
          {/if}
        </Section>
        {#if template.groups.length && !(inputs.fromReference && inputs.reference >= 0)}
          <Section title={t('HAVOK_Templates_Groups_Header')} tip={t('HAVOK_Templates_Groups_Header_TT')}>
            {#each template.groups as { name, description, ids, count }, index (index)}
              <Checkbox
                checked={inputs.groups.includes(index)}
                tip={[description, ids].filter(Boolean).join('\n\n')}
                onchange={(on) =>
                  form.set({
                    groups: on
                      ? [...inputs.groups, index].sort((a, b) => a - b)
                      : inputs.groups.filter((other) => other !== index),
                  })}
              >
                {name} ({count})
              </Checkbox>
            {/each}
          </Section>
        {/if}
        <TemplateClips {form} rows={what.rows} clips={plan.adds} />
      {:else}
        {const state = $derived(what.states[what.state])}
        <Section title={t('HAVOK_Templates_Inputs_Header')} tip={t('HAVOK_Templates_State_Inputs_Header_TT')}>
          <div class="fields">
            {@render number('first', template, inputs)}
            {@render number('count', template, inputs)}
            {#if inputs.count > 1}{@render number('step', template, inputs)}{/if}
            {@render number('category', template, inputs, 'HAVOK_Templates_Clip_Category')}
          </div>
          {#if state}
            <Select
              value={state.name}
              options={what.states.map(({ name, categories }) => ({ value: name, label: `${name}  (${categories})` }))}
              text={t('HAVOK_Templates_Template_State', state.name)}
              label={t('HAVOK_Templates_Template_State', '').trim()}
              tip={t('HAVOK_Templates_Template_State_TT', state.events)}
              onselect={(name) => form.set({ state: name })}
            />
            {#if !state.hasCategory}
              <p class="warning">{t('HAVOK_Templates_Category_Moved', what.category, state.name)}</p>
            {/if}
          {/if}
        </Section>
        <TemplateStates {form} rows={what.rows} />
      {/if}

      {#if plan.notes.length}
        <Section title={t('HAVOK_Templates_Notes_Header')} tip={t('HAVOK_Templates_Notes_Header_TT')}>
          <ul>
            {#each plan.notes as note, index (index)}<li>{note}</li>{/each}
          </ul>
        </Section>
      {/if}
      {#if plan.snippet}
        <Section title={t('HAVOK_Templates_Snippet_Header')} tip={t('HAVOK_Templates_Snippet_Header_TT')}>
          <div>
            <Button tip={t('HAVOK_Templates_Copy_Snippet_TT')} onclick={() => copyText(plan.snippet)}>
              {t('HAVOK_Templates_Copy_Snippet')}
            </Button>
          </div>
          <pre>{plan.snippet}</pre>
        </Section>
      {/if}
      <Section title={t('HAVOK_Templates_Actions_Header')} tip={t('HAVOK_Templates_Actions_Header_TT')}>
        {const key = $derived(what.kind === 'Clips' ? 'HAVOK_Templates_Apply' : 'HAVOK_Templates_Apply_States')}
        <div>
          <Button primary disabled={!plan.adds || !!applying.running} tip={t(`${key}_TT`)} onclick={apply}>
            {t(key, plan.adds)}
          </Button>
        </div>
        {#if form.result}<p role="status">{form.result}</p>{/if}
      </Section>
    {/if}
  {/if}
</Page>

<style>
  .wide {
    grid-column: 1 / -1;
  }

  ul {
    margin: 0;
    padding-inline-start: 1.2rem;
  }

  pre {
    max-height: 14rem;
    margin: 0;
    padding: 0.4rem;
    overflow: auto;
    border: 1px solid var(--kit-line);
    font-family: var(--kit-mono);
    user-select: text;
  }
</style>
