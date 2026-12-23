<!-- A box with a search and the values that a link can have: rows of a param, aliases, or the options of an enum. The property
     grid opens it from the menu of a field; make it anew for each field. -->
<script lang="ts">
  import { onMount, tick } from 'svelte'
  import { ApiError, useProject } from '$lib/api'
  import { Popup, Rows, SearchField, t, tooltip, type Anchor } from '$lib/kit'
  import type { Link, PickChoice } from '../../bindings/sb-core/reference_helpers'

  interface Props {
    link: Link
    label: string
    anchor: HTMLElement | Anchor
    onpick: (value: string) => void
    onclose: () => void
  }

  let { link, label, anchor, onpick, onclose }: Props = $props()

  const api = useProject()
  const isRows = $derived(link.kind === 'Param')

  let open = $state(true)
  let search = $state('')
  let exact = $state(false)
  let found = $state.raw<PickChoice[]>()
  let problem = $state<string>()
  let at = $state(0)
  let field = $state<ReturnType<typeof SearchField>>()
  let rows = $state<ReturnType<typeof Rows>>()
  let list = $state<HTMLDivElement>()
  let round = 0

  async function ask(text: string, isExact: boolean) {
    const mine = ++round
    const answer = await api.call('references/choices', { link, search: text, exact: isExact })
    if (mine !== round) return
    problem = undefined
    search = text
    exact = isExact
    found = answer
    at = 0
    rows?.scrollToTop()
  }

  onMount(() => {
    // After the popup is shown; before, nothing in it can have the focus
    void tick().then(() => field?.focus())
    ask('', false).catch((error: unknown) => (problem = ApiError.from(error).message))
  })

  function pick(choice: PickChoice | undefined) {
    if (!choice) return
    onpick(choice.value)
    open = false
    onclose()
  }

  function move(to: number) {
    at = Math.max(0, Math.min(to, (found?.length ?? 0) - 1))
    rows?.scrollTo(at)
  }

  function key(event: KeyboardEvent) {
    const page = rows?.pageSize() ?? 1
    if (event.key === 'ArrowDown') move(at + 1)
    else if (event.key === 'ArrowUp') {
      if (at === 0) field?.focus()
      else move(at - 1)
    } else if (event.key === 'PageDown') move(at + page)
    else if (event.key === 'PageUp') move(at - page)
    else if (event.key === 'Home') move(0)
    else if (event.key === 'End') move((found?.length ?? 0) - 1)
    else if (event.key === 'Enter' || event.key === ' ') pick(found?.[at])
    else return
    event.preventDefault()
    event.stopPropagation()
  }
</script>

{#snippet row(index: number)}
  {const choice = $derived(found?.[index])}
  {#if choice}
    <!-- The keys are handled where the focus is -->
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_interactive_supports_focus -->
    <div
      class={['choice', { at: index === at }]}
      role="option"
      aria-selected={index === at}
      aria-setsize={found?.length}
      aria-posinset={index + 1}
      onpointermove={() => (at = index)}
      onclick={() => pick(choice)}
      {@attach tooltip(choice.help ? { text: choice.help, wide: true } : undefined)}
    >
      <span class="kit-cut">{choice.label}</span>
    </div>
  {/if}
{/snippet}

<Popup bind:open {anchor} {onclose} role="dialog" aria-label={label}>
  <div class="box">
    <SearchField
      bind:this={field}
      value={search}
      exact={isRows ? undefined : exact}
      onfilter={ask}
      error={problem}
      placeholder={isRows ? t('PARAM_FieldDecorator_ParamRef_EntrySearch_Hint') : undefined}
      tip={isRows ? t('PARAM_FieldDecorator_ParamRef_EntrySearch_TT') : undefined}
      onleave={() => list?.focus()}
    />
    {#if found?.length}
      <div class="rows" style:height="calc({Math.min(found.length, 14)} * var(--kit-row))">
        <Rows
          bind:this={rows}
          bind:element={list}
          count={found.length}
          {row}
          role="listbox"
          tabindex={0}
          aria-label={label}
          onkeydown={key}
        />
      </div>
    {:else if found && (search || !isRows)}
      <div class="nothing">{t('KIT_No_Matches')}</div>
    {/if}
  </div>
</Popup>

<style>
  .box {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    width: 24rem;
    padding: 0.3rem;
  }

  .rows {
    display: grid;
  }

  .choice {
    display: flex;
    align-items: center;
    height: 100%;
    padding: 0 0.5rem;
  }

  .at {
    background: var(--ImGui_Selection);
  }

  .nothing {
    padding: 0.2rem 0.4rem;
    color: var(--kit-muted);
  }
</style>
