<!-- One setting: its name, what changes it, and its explanation. -->
<script lang="ts">
  import {
    Button,
    Checkbox,
    ColorField,
    NumberField,
    parse,
    RangeField,
    Select,
    TextField,
    t,
    type Color,
  } from '$lib/kit'
  import type { Settings, ThemeInfo } from '../../../bindings/sb-settings/settings'
  import type { Change, Item } from './definitions/define'
  import ListSetting from './ListSetting.svelte'
  import PathSetting from './PathSetting.svelte'
  import { shell } from '$lib/shell'
  import { nameOf, selectedGame } from './store.svelte'

  interface Props {
    item: Item
    settings: Settings
    change: (values: Change) => Promise<void>
    theme: ThemeInfo
  }

  let { item, settings, change, theme }: Props = $props()

  const name = $derived(nameOf(item))
  const control = $derived(item.control)
  const disabled = $derived(item.disabled?.(settings) ?? false)
  const tip = $derived(item.tip ? t(item.tip) : '')
  const isRow = $derived(control?.kind === 'color' || !control)

  async function save(values: Change) {
    await change(values)
    if (item.after && shell.selected !== null) await item.after(shell.selected)
  }

  const textColor = $derived.by((): Color => {
    const [r, g, b, a] = theme.colors.ImGui_Default_Text_Color ?? [1, 1, 1, 1]
    return { r, g, b, a }
  })
</script>

{#snippet reset({ text, isDefault, change: back }: NonNullable<Item['reset']>)}
  <Button disabled={isDefault(settings)} onclick={() => save(back(settings))}>{t(text)}</Button>
{/snippet}

<div class={['setting', { row: isRow }]}>
  {#if control?.kind === 'check'}
    <Checkbox checked={control.get(settings)} {disabled} onchange={(on) => save(control.set(on, settings))}>
      {name}
    </Checkbox>
  {:else}
    <span class="name">{name}</span>
    {#if control?.kind === 'number'}
      <RangeField
        value={control.get(settings)}
        range={control.range}
        label={name}
        {disabled}
        onchange={(value) => save(control.set(value, settings))}
      >
        {#if item.reset}{@render reset(item.reset)}{/if}
      </RangeField>
    {:else if control?.kind === 'text'}
      <div class="short">
        <TextField value={control.get(settings)} label={name} oncommit={(text) => save(control.set(text, settings))} />
      </div>
    {:else if control?.kind === 'path'}
      <PathSetting
        value={control.get(settings)}
        picker={control.picker}
        label={name}
        onchange={(path) => save(control.set(path, settings))}
      />
    {:else if control?.kind === 'choice'}
      <div class="short">
        {#if typeof control.choices === 'string'}
          <ListSetting
            value={control.get(settings)}
            list={control.choices}
            label={name}
            onchange={(value) => save(control.set(value, settings))}
          />
        {:else}
          {const game = $derived(selectedGame())}
          {const current = $derived(control.get(settings))}
          {const options = $derived(control.choices.filter((choice) => !game || !choice.unavailableIn?.includes(game)))}
          {const incompatible = $derived(
            control.choices.find((choice) => choice.value === current && !options.includes(choice)),
          )}
          <Select
            value={current}
            text={incompatible && t(incompatible.text)}
            options={options.map(({ value, text }) => ({ value, label: t(text) }))}
            label={name}
            onselect={(value) => save(control.set(value, settings))}
          />
          {#if incompatible && game}
            <p class="warning" role="status">{t('PREF_Choice_Unsupported_Game', t(incompatible.text), game)}</p>
          {/if}
        {/if}
      </div>
    {:else if control?.kind === 'color'}
      <ColorField
        value={control.get(settings) ?? textColor}
        label={name}
        oncommit={(color) => save(control.set(color, settings))}
      />
    {:else if control?.kind === 'vector'}
      {const value = $derived(control.get(settings))}
      <div class="vector">
        {#each ['X', 'Y', 'Z'] as const as part (part)}
          <NumberField
            value={String(value[part])}
            label="{name} {part}"
            oncommit={async (text) => save(control.set({ ...value, [part]: parse(text, {}) }, settings))}
          />
        {/each}
      </div>
    {:else if control?.kind === 'own'}
      <control.component {settings} {change} {theme} at={control.at} />
    {/if}
  {/if}
  {#if item.reset && control?.kind !== 'number'}{@render reset(item.reset)}{/if}
  {#if item.note}<p>{item.note()}</p>{/if}
  {#if tip}<p>{tip}</p>{/if}
</div>

<style>
  .setting {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.2rem;
  }

  /* The name after the colour, as there are many of them */
  .row {
    flex-flow: row wrap;
    align-items: center;
    gap: 0.2rem 0.6rem;
  }

  .row .name {
    order: 1;
    flex: 1;
  }

  .row p {
    order: 2;
    flex-basis: 100%;
  }

  .short {
    width: 100%;
    max-width: 20rem;
  }

  .vector {
    display: flex;
    gap: 0.4rem;
    max-width: 24rem;
  }

  p {
    margin: 0;
    color: var(--kit-muted);
    white-space: pre-line;
  }

  .warning {
    color: var(--kit-warning);
  }
</style>
