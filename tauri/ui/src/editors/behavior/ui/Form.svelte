<!-- A dialog of the Behavior Editor. Rust makes what it shows, from what it is about and what the user changed in it. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource } from '$lib/api'
  import { Button, Checkbox, Combo, Dialog, ErrorPanel, Select, t, TextField, tooltip } from '$lib/kit'
  import type { BehaviorForm, BehaviorFormItem, BehaviorFormValues } from '../../../bindings/ed-havok/behavior_ui'
  import type { Behavior } from './shared.svelte'

  interface Props {
    behavior: Behavior
    form: BehaviorForm
    onclose: () => void
  }
  let { behavior, form, onclose }: Props = $props()
  const { api, of, options } = untrack(() => behavior)

  let open = $state(true)
  $effect(() => {
    if (!open) onclose()
  })
  let values = $state.raw<BehaviorFormValues>({})
  const set = (key: string, ...texts: string[]) => void (values = { ...values, [key]: texts })
  const shown = resource(() => api.call('behavior/form', { ...of, form, values }), {
    // Applying it changes the document too, and then what it is about may be gone
    outdated: (event) => event.kind === 'doc-changed' && event.project === api.id && open && !options.edits.running,
  })
  const page = $derived(shown.value)

  async function apply() {
    const failure = await options.edits.run((more) =>
      api.startTask('behavior/form/apply', { ...of, form, values }, more),
    )
    if (failure) throw failure
  }
  const keyOf = (item: BehaviorFormItem, at: number) => ('key' in item ? item.key : at)
  const tick = (key: string, ticked: string[], name: string, isTicked: boolean) =>
    set(key, ...ticked.filter((other) => other !== name), ...(isTicked ? [name] : []))
</script>

<!-- What has the focus at first depends on what it is -->
{#if page || shown.error}
  <Dialog
    bind:open
    title={page?.title ?? ''}
    apply={t('HAVOK_BehaviorActions_Apply')}
    danger={page?.isDeletion ?? false}
    blocked={!page?.canApply && ' '}
    width={36}
    onapply={apply}
  >
    {#if shown.error}
      <ErrorPanel error={shown.error} />
    {:else if page}
      <div class="items">
        {#each page.items as item, at (keyOf(item, at))}
          {#if item.kind === 'Heading'}
            <h3 {@attach tooltip({ text: item.tip, wide: true })}>{item.text}</h3>
          {:else if item.kind === 'Text'}
            <p
              class={item.tone}
              style:padding-left="{item.depth}rem"
              {@attach tooltip(item.tip ? { text: item.tip, wide: true } : undefined)}
            >
              {item.text}
              {#if item.offer}
                {const { key, value, label, tip } = $derived(item.offer)}
                <Button {tip} onclick={() => set(key, value)}>{label}</Button>
              {/if}
            </p>
          {:else if item.kind === 'Check'}
            <Checkbox
              checked={item.value}
              {...item.tip ? { tip: item.tip } : {}}
              onchange={(checked) => set(item.key, checked ? '1' : '0')}
            >
              {item.label}
            </Checkbox>
          {:else if item.kind === 'Ticks'}
            <div class="ticks" role="group" aria-label={item.label}>
              {#each item.names as name (name)}
                <Checkbox
                  checked={item.ticked.includes(name)}
                  onchange={(checked) => tick(item.key, item.ticked, name, checked)}
                >
                  {name}
                </Checkbox>
              {/each}
            </div>
          {:else}
            <div class="field">
              <span aria-hidden="true">{item.label}</span>
              <div {@attach tooltip(item.tip ? { text: item.tip, wide: true } : undefined)}>
                {#if item.input.kind === 'Choice'}
                  <Select
                    value={item.value}
                    options={item.input.options}
                    label={item.label}
                    onselect={(value) => set(item.key, value)}
                  />
                {:else if item.input.kind === 'Name'}
                  {const names = $derived(item.input.of)}
                  <Combo
                    value={item.value}
                    text={item.input.text}
                    options={() => api.call('behavior/form/names', { ...of, names })}
                    label={item.label}
                    onselect={(value) => set(item.key, value)}
                  />
                {:else}
                  <TextField
                    value={item.value}
                    label={item.label}
                    error={item.error ?? undefined}
                    inputmode={item.input.kind === 'Number' ? 'decimal' : 'text'}
                    oncommit={(text) => set(item.key, text)}
                  />
                {/if}
              </div>
            </div>
          {/if}
        {/each}
      </div>
    {/if}
  </Dialog>
{/if}

<style>
  .items {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }

  h3,
  p {
    margin: 0;
    font-size: inherit;
    overflow-wrap: anywhere;
  }

  h3 {
    margin-top: 0.4rem;
    padding-bottom: 0.2rem;
    border-bottom: 1px solid var(--kit-line);
    font-weight: 600;
  }

  .Muted {
    color: var(--kit-muted);
  }

  .Good {
    color: var(--ImGui_Benefit_Text_Color);
  }

  .Warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .Error {
    color: var(--kit-error);
  }

  .field {
    display: grid;
    grid-template-columns: minmax(6rem, 10rem) 1fr;
    gap: 0.6rem;
    align-items: center;
  }

  .ticks {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    max-height: 12rem;
    overflow-y: auto;
  }
</style>
