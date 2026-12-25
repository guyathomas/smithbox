<!-- An action: what it is, and its values. -->
<script lang="ts">
  import type { DocId } from '$lib/api'
  import { ContextMenu, Section, t, tooltip, type MenuItem } from '$lib/kit'
  import type { NewFxValue } from '../../../bindings/ed-fx/edits'
  import type { FxValue, InspectedFxAction } from '../../../bindings/ed-fx/ui_tree'
  import { run, type Effects, type FxSettings } from '../ui/shared.svelte'
  import Raw from './Raw.svelte'
  import Value from './Value.svelte'

  interface Props {
    effects: Effects
    settings: FxSettings
    doc: DocId
    item: number
    action: InspectedFxAction
  }
  let { effects, settings, doc, item, action }: Props = $props()
  const { api, view } = $derived(effects)

  const known = $derived(action.values.filter(({ isUnknown }) => !isUnknown))
  const unknown = $derived(action.values.filter(({ isUnknown }) => isUnknown))
  const showsUnknown = $derived(settings.values.FxEditor_Inspector_Show_Unknown ?? false)

  const set =
    ({ index }: FxValue) =>
    (value: NewFxValue, isLive = false) =>
      api.call('fx/value/set', { view: view.view, doc, action: item, path: { index, inner: 0 }, value, isLive })
  /** How a value of the games with these types is stored. */
  const typeMenu =
    ({ index, types }: FxValue) =>
    (): MenuItem[] =>
      types.length
        ? [
            { heading: t('FX_Dlse_Value_Type') },
            ...types.map(({ fileType, name, isCurrent }) => ({
              label: name,
              tip: t('FX_Dlse_Value_Type_TT'),
              checked: isCurrent,
              disabled: isCurrent,
              onselect: () => {
                const edit = { kind: 'changeType' as const, action: item, index, fileType }
                run(api.call('fx/tree/edit', { view: view.view, doc, edit }))
              },
            })),
          ]
        : []
  const pick = (name: string) => run(api.call('fx/view/select-property', { view: view.view, name }))
</script>

{#snippet name(value: FxValue, isCurve: boolean)}
  {const { label, tip, isStored } = $derived(value)}
  {#if isCurve}
    <button
      type="button"
      class={{ missing: !isStored }}
      aria-pressed={value.name === action.property}
      onclick={() => pick(value.name)}
      {@attach tooltip({ text: tip, wide: true })}
    >
      {label}
    </button>
  {:else}
    <span class={{ missing: !isStored }} {@attach tooltip({ text: tip, wide: true })}>{label}</span>
  {/if}
{/snippet}

{#snippet table(values: FxValue[])}
  <div class="values">
    {#each values as value (value.index)}
      {const isCurve = $derived(
        value.content.kind === 'Curve' ||
          ((value.content.kind === 'Numbers' || value.content.kind === 'Resource') && value.content.isCurve),
      )}
      <div class="name">
        <ContextMenu label={t('FX_Dlse_Value_Type')} items={typeMenu(value)}>
          {@render name(value, isCurve)}
        </ContextMenu>
      </div>
      <div class="value">
        <Value {effects} {doc} {value} onset={set(value)} onopen={() => pick(value.name)} />
      </div>
    {/each}
  </div>
{/snippet}

<Section title={t('FX_Inspector_Action_Header')} tip={t('FX_Inspector_Action_Header_TT')}>
  <p class="title">{action.title}</p>
  {#if action.slot}<p>{t('FX_Inspector_Slot', action.slot)}</p>{/if}
  {#if action.description}<p class="muted">{action.description}</p>{/if}
  {#if action.rawReason}<p class="warning">{action.rawReason}</p>{/if}
</Section>
{#if action.raw}
  <Raw raw={action.raw} />
{:else}
  <Section title={t('FX_Inspector_Values_Header')} tip={t('FX_Inspector_Values_Header_TT')}>
    {@render table(known)}
  </Section>
  {#if unknown.length}
    <Section
      title={t('FX_Inspector_Unknown_Header')}
      tip={t('FX_Inspector_Unknown_Header_TT')}
      bind:open={() => showsUnknown, (open) => settings.set({ FxEditor_Inspector_Show_Unknown: open ?? false })}
    >
      {#if showsUnknown}{@render table(unknown)}{/if}
    </Section>
  {/if}
{/if}

<style>
  p {
    margin: 0;
    white-space: pre-line;
    overflow-wrap: anywhere;
  }

  .title {
    font-weight: 600;
  }

  .muted {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--kit-warning);
  }

  .values {
    display: grid;
    grid-template-columns: minmax(5rem, 2fr) minmax(0, 3fr);
    align-items: start;
  }

  .name,
  .value {
    min-width: 0;
    padding: 0.2rem 0.3rem;
    border-bottom: 1px solid var(--kit-line);
    height: 100%;
    box-sizing: border-box;
    overflow-wrap: anywhere;
  }

  .name button {
    width: 100%;
    padding: 0.1rem 0.25rem;
    border: 0;
    border-radius: 3px;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    cursor: pointer;
  }

  .name button:hover {
    background: var(--kit-row);
  }

  .name button[aria-pressed='true'] {
    background: var(--kit-control);
    box-shadow: inset 2px 0 var(--kit-accent);
  }

  .missing {
    color: var(--kit-muted);
  }
</style>
