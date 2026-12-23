<!-- The params to look in, to tick in a list. -->
<script lang="ts">
  import { tick } from 'svelte'
  import { resource, useProject } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, Icon, Popup, Rows, SearchField, t } from '$lib/kit'
  import { matches } from './filter'
  import type { MassEditPage } from './state.svelte'

  let { page }: { page: MassEditPage } = $props()

  const api = useProject()
  const names = resource(() => api.call('param/structured/params'), { outdated: () => false })

  let open = $state(false)
  let button = $state<HTMLButtonElement>()
  let search = $state<ReturnType<typeof SearchField>>()
  let filter = $state('')

  const found = $derived((names.value ?? []).filter((name) => matches(filter, name)))
  const chosen = $derived.by(() => {
    if (!page.params.length) return t('PARAM_StructuredMassEdit_Params_None')
    return page.params.length === 1 ? page.params[0] : t('PARAM_StructuredMassEdit_Params_Count', page.params.length)
  })

  async function toggle() {
    open = !open
    await tick()
    search?.focus()
  }

  const choose = (name: string, on: boolean) => {
    page.params = on ? [...page.params, name] : page.params.filter((one) => one !== name)
  }
</script>

{#snippet row(index: number)}
  {const name = $derived(found[index])}
  {#if name}
    <Checkbox checked={page.params.includes(name)} onchange={(on) => choose(name, on)}>{name}</Checkbox>
  {/if}
{/snippet}

<Button
  bind:element={button}
  tip={t('PARAM_StructuredMassEdit_Params_TT')}
  aria-haspopup="dialog"
  aria-expanded={open}
  onclick={toggle}
>
  {chosen}
  <Icon name="CaretDown" />
</Button>
<Popup bind:open anchor={button} match role="dialog" aria-label={t('PARAM_StructuredMassEdit_Params_TT')}>
  <div class="picker">
    <SearchField
      bind:this={search}
      value={filter}
      onfilter={(text) => void (filter = text)}
      label={t('PARAM_StructuredMassEdit_Params_Filter_Hint')}
      placeholder={t('PARAM_StructuredMassEdit_Params_Filter_Hint')}
    />
    <div>
      <Button plain disabled={!page.params.length} onclick={() => (page.params = [])}>
        {t('PARAM_StructuredMassEdit_Params_Clear')}
      </Button>
    </div>
    {#if names.error}<ErrorPanel compact error={names.error} onretry={names.refresh} />{/if}
    <div class="names" style:height="calc({Math.max(1, Math.min(found.length, 14))} * var(--kit-row))">
      <Rows count={found.length} {row} key={(index) => found[index] ?? index} />
    </div>
  </div>
</Popup>

<style>
  .picker {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    width: max(100%, 20rem);
    padding: 0.3rem;
  }

  .names {
    display: flex;
    flex-direction: column;
  }
</style>
