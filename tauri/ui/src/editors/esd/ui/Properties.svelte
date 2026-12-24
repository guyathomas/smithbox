<!-- What the view has selected, to read and to edit: a state, a transition or a command, or else the machine
     (`EsdProperties.cs`). -->
<script lang="ts">
  import { SvelteSet } from 'svelte/reactivity'
  import { resource } from '$lib/api'
  import { Button, Combo, EmptyState, ErrorPanel, Icon, IconButton, Menu, Section, Select, t, tooltip } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import type {
    EsdArgDetails,
    EsdBlockAt,
    EsdCommandDetails,
    EsdConditionDetails,
    EsdMachineDetails,
    EsdStateDetails,
    ListedEsdBlock,
  } from '../../../bindings/ed-esd/ui'
  import Expression from './Expression.svelte'
  import { onOff, settingKeys } from './menus'
  import { panelOutdated, run, useCatalog, useChoices, useEsd } from './shared.svelte'
  import ValueField from './ValueField.svelte'

  const esd = useEsd()
  const { api, view } = esd
  const panel = $derived(esd.panel)
  const settings = settingsOf(settingKeys)
  const catalog = useCatalog(esd)
  const choices = useChoices(esd)
  const answer = resource(() => api.call('esd/details', { view: view.view }), {
    outdated: panelOutdated(api.id, () => view.view),
  })
  const shown = $derived(answer.value)
  const bytecode = $derived(settings.values.EsdEditor_Properties_Display_Bytecode ?? false)

  /** The single values that are shown as expressions, by block and argument. */
  const asText = new SvelteSet<string>()
  const keyOf = ({ block, state }: EsdBlockAt, arg: number) => `${block}/${state}/${arg}`
  const flip = (key: string) => (asText.has(key) ? asText.delete(key) : asText.add(key))

  const NONE = 'none'
  const machines = $derived((choices.value?.machines ?? []).map(({ id, label }) => ({ value: id, label })))
  const title = (state: string) => t('ESD_States_State_Title', state)
</script>

{#snippet row(key: string, value: string, tip?: string)}
  <dt>{t(`ESD_Properties_${key}`)}</dt>
  <dd {@attach tooltip(tip)}>{value}</dd>
{/snippet}

{#snippet links(blocks: ListedEsdBlock[])}
  {#each blocks as { block, text }, at (at)}
    <button class="link kit-cut" onclick={() => run(esd.select(block))}>{text}</button>
  {/each}
{/snippet}

{#snippet ofMachine(of: EsdMachineDetails)}
  <dl>
    {@render row('File', of.file)}
    {@render row('Kind', t(`ESD_Kind_${of.script}`))}
    {@render row('Format', of.format)}
    {#if of.name}{@render row('Esd_Name', of.name)}{/if}
    {@render row('Machine', of.machine)}
    {@render row('States', String(of.stateCount))}
    {@render row('Catalogue', of.catalog ?? t('ESD_Properties_Catalogue_None'), of.catalogSource || undefined)}
  </dl>
  {#each of.problems as problem (problem)}<p class="warning">{problem}</p>{/each}
  {#if of.problemCount > of.problems.length}<p class="warning">…</p>{/if}
  <Section title={t('ESD_Properties_Called_By')} tip={t('ESD_Properties_Called_By_TT')}>
    {#each of.callers as { machine, title, calls } (machine)}
      <button class="link kit-cut" onclick={() => run(esd.goMachine(machine))}>{title} ({calls})</button>
    {:else}
      <p>{t(of.isSub ? 'ESD_Properties_Not_Called_Sub' : 'ESD_Properties_Not_Called_Entry')}</p>
    {/each}
  </Section>
{/snippet}

{#snippet ofState(of: EsdStateDetails)}
  <dl>
    {@render row('State', of.block.state)}
    {#if of.name}{@render row('Name', of.name)}{/if}
    <dt>{t('ESD_Section_Entry')}</dt>
    <dd>{of.entry}</dd>
    {#if of.during !== null}
      <dt>{t('ESD_Section_While')}</dt>
      <dd>{of.during}</dd>
    {/if}
    <dt>{t('ESD_Section_Exit')}</dt>
    <dd>{of.exit}</dd>
    {@render row('Conditions', String(of.conditions))}
  </dl>
  <Section title={t('ESD_Properties_Reached_From')} tip={t('ESD_Properties_Reached_From_TT')}>
    {#each of.reachedFrom as state (state)}
      <button class="link" onclick={() => run(esd.goState(state))}>{title(state)}</button>
    {:else}
      <p>{t('ESD_Properties_Reached_From_None')}</p>
    {/each}
  </Section>
{/snippet}

{#snippet ofCondition(of: EsdConditionDetails)}
  {const { block, target } = $derived(of)}
  {#if of.shared > 1}<p class="warning">{t('ESD_Properties_Shared', of.shared)}</p>{/if}
  <Section title={t('ESD_Properties_Target')} tip={t('ESD_Properties_Target_TT')}>
    <div class="line">
      <Combo
        value={target ?? NONE}
        text={target === null ? t('ESD_Properties_Target_None') : title(target)}
        options={[
          ...(of.subconditions.length || target === null
            ? [{ value: NONE, label: t('ESD_Properties_Target_None') }]
            : []),
          ...(choices.value?.states ?? []).map(({ id, label }) => ({ value: id, label })),
        ]}
        target={block}
        onselect={(state, block) => esd.edit(block, { kind: 'SetTarget', state: state === NONE ? null : state })}
        label={t('ESD_Properties_Target')}
      />
      {#if target !== null}
        <IconButton
          icon="LongArrowRight"
          label={t('ESD_Properties_Go_To_State_TT', target)}
          onclick={() => run(esd.goState(target))}
        />
      {/if}
    </div>
  </Section>
  <Section title={t('ESD_Properties_Test')} tip={t('ESD_Properties_Test_TT')}>
    <div class="line">
      <Button tip={t('ESD_Properties_Always_TT')} onclick={() => run(esd.edit(block, { kind: 'SetAlways' }))}>
        {t('ESD_Properties_Always')}
      </Button>
      <Button tip={t('ESD_Edit_Set_Never_TT')} onclick={() => run(esd.edit(block, { kind: 'SetNever' }))}>
        {t('ESD_Properties_Never')}
      </Button>
    </div>
    <Expression {esd} {block} arg={null} label={t('ESD_Properties_Test')} expression={of.test} {bytecode} />
  </Section>
  {#if of.pass.length}
    <Section title={t('ESD_Properties_Pass_Commands')} tip={t('ESD_Properties_Pass_Commands_TT')}>
      {@render links(of.pass)}
    </Section>
  {/if}
  {#if of.subconditions.length}
    <Section title={t('ESD_Properties_Subconditions')} tip={t('ESD_Properties_Subconditions_TT')}>
      {@render links(of.subconditions)}
    </Section>
  {/if}
{/snippet}

{#snippet argument(block: EsdBlockAt, arg: EsdArgDetails, index: number)}
  {const key = $derived(keyOf(block, index))}
  {const { value } = $derived(arg)}
  {const isText = $derived(!value || asText.has(key))}
  <div class="arg">
    <div class="line">
      <span class="name" {@attach tooltip(arg.comment ?? undefined)}>{arg.name}</span>
      <span class="muted">{arg.what ?? t('ESD_Properties_Arg_Undocumented')}</span>
      {#if arg.isOptional}<span class="muted">{t('ESD_Properties_Optional')}</span>{/if}
      {#if value}
        <button
          class="flip"
          aria-pressed={isText}
          aria-label={t(isText ? 'ESD_Properties_As_Value_TT' : 'ESD_Properties_As_Expression_TT')}
          onclick={() => flip(key)}
          {@attach tooltip(t(isText ? 'ESD_Properties_As_Value_TT' : 'ESD_Properties_As_Expression_TT'))}
        >
          ƒ
        </button>
      {/if}
      {#if arg.canRemove}
        <IconButton
          icon="Minus"
          plain
          label={t('ESD_Properties_Remove_Arg_TT')}
          onclick={() => run(esd.edit(block, { kind: 'RemoveArgument', arg: index }))}
        />
      {/if}
    </div>
    {#if value && !isText}<ValueField {esd} {block} arg={index} {value} />{/if}
    <Expression {esd} {block} arg={index} label={arg.name} expression={arg.expression} fields={isText} {bytecode} />
  </div>
{/snippet}

{#snippet ofCommand(of: EsdCommandDetails)}
  {const { block, what } = $derived(of)}
  <Section title={t('ESD_Properties_Command')} tip={t('ESD_Properties_Command_TT')}>
    {#if what.kind === 'Call'}
      <div class="line">
        <Select
          value={what.machine}
          text={of.name}
          options={machines}
          target={block}
          onselect={(machine, block) => esd.edit(block, { kind: 'SetMachine', machine })}
          label={t('ESD_Properties_Machine')}
          tip={t('ESD_Properties_Call_Machine_TT')}
        />
        <IconButton
          icon="LongArrowRight"
          label={t('ESD_Properties_Go_To_Machine_TT')}
          onclick={() => run(esd.goMachine(what.machine))}
        />
      </div>
    {:else if what.kind === 'Game' && catalog.value}
      <Combo
        value="{of.bank}:{of.id}"
        text={of.name}
        options={catalog.value.commands.map(({ bank, id, name }) => ({ value: `${bank}:${id}`, label: name }))}
        target={block}
        onselect={(key, block) => {
          const [bank = 0, id = 0] = key.split(':').map(Number)
          return esd.edit(block, { kind: 'ChangeCommand', bank, id })
        }}
        label={t('ESD_Properties_Command')}
        tip={t('ESD_Properties_Change_Command_TT')}
      />
    {:else}
      <p>{of.name}</p>
    {/if}
    <p class="muted">{of.bank}:{of.id}</p>
    {#if of.comment}<p class="comment">{of.comment}</p>{/if}
  </Section>
  <Section title={t('ESD_Properties_Args')} tip={t('ESD_Properties_Args_TT')}>
    {#if of.countWarning}
      <div class="line warning">
        <Icon name="ExclamationTriangle" />
        <span>{of.countWarning}</span>
        <Button tip={t('ESD_Properties_Fix_Args_TT')} onclick={() => run(esd.edit(block, { kind: 'FixArguments' }))}>
          {t('ESD_Properties_Fix_Args')}
        </Button>
      </div>
    {/if}
    {#each of.args as arg, index (`${keyOf(block, index)}/${of.bank}:${of.id}`)}
      {@render argument(block, arg, index)}
    {:else}
      <p>{t('ESD_Properties_No_Args')}</p>
    {/each}
    {#if of.nextArg !== null}
      <Button
        icon="Plus"
        tip={t(of.nextArg ? 'ESD_Properties_Add_Named_Arg_TT' : 'ESD_Properties_Add_Arg_TT')}
        onclick={() => run(esd.edit(block, { kind: 'AddArgument' }))}
      >
        {of.nextArg ? t('ESD_Properties_Add_Named_Arg', of.nextArg) : t('ESD_Properties_Add_Arg')}
      </Button>
    {/if}
  </Section>
{/snippet}

{#if (esd.answer.error && !panel) || (answer.error && !shown)}
  <ErrorPanel error={esd.answer.error ?? answer.error} onretry={() => (esd.answer.refresh(), answer.refresh())} />
{:else if panel}
  <div class="panel">
    <div class="bar">
      <Menu
        icon="Cogs"
        label={t('EDITOR_CogMenu_TT')}
        items={() => [onOff(settings, 'EsdEditor_Properties_Display_Bytecode', 'ESD_Properties_Show_Bytecode')]}
      />
    </div>
    <div class="content">
      {#if !shown}
        <EmptyState title={t('ESD_Properties_Nothing')} />
      {:else if shown.kind === 'Machine'}
        {@render ofMachine(shown)}
      {:else if shown.kind === 'State'}
        {@render ofState(shown)}
      {:else if shown.kind === 'Condition'}
        {@render ofCondition(shown)}
      {:else}
        {@render ofCommand(shown)}
      {/if}
    </div>
  </div>
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .bar {
    padding: 0.3rem;
  }

  .content {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.6rem;
    min-height: 0;
    padding: 0 0.4rem 0.4rem;
    overflow: auto;
  }

  dl {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 0.2rem 0.8rem;
    margin: 0;
  }

  dt,
  .muted {
    color: var(--kit-muted);
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }

  p {
    margin: 0.2rem 0;
    overflow-wrap: anywhere;
  }

  .comment {
    white-space: pre-line;
  }

  .line {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  .name {
    overflow-wrap: anywhere;
  }

  .arg {
    margin-bottom: 0.5rem;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .link,
  .flip {
    padding: 0.05rem 0.2rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
  }

  .link {
    display: block;
    width: 100%;
  }

  .flip {
    margin-left: auto;
    padding: 0 0.4rem;
  }

  .flip[aria-pressed='true'] {
    background: var(--ImGui_Selection);
  }

  .link:hover,
  .flip:hover {
    background: var(--ImGui_Selection_Hover);
  }
</style>
