<!-- The number of an effect, with the name that it gives, checked while it is typed. -->
<script lang="ts">
  import { onMount } from 'svelte'
  import { useProject } from '$lib/api'
  import { t, TextField } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { FxIdInfo } from '../../../bindings/ed-fx/ui_list'
  import { nameOf } from './shared.svelte'

  interface Props {
    id: number
    /** What the number means. Undefined until it is known. */
    info: FxIdInfo | undefined
    /** Whether it has to be free or that of an effect. */
    wants: 'free' | 'effect'
    label?: string
  }
  let { id = $bindable(), info = $bindable(), wants, label = t('FX_EffectList_New_Id') }: Props = $props()

  const api = useProject()
  let round = 0
  let isNumber = $state(true)

  async function ask(typed: string) {
    const mine = ++round
    const number = Number(typed.trim() || NaN)
    isNumber = Number.isInteger(number) && number >= 0 && number <= 0x7fffffff
    if (!isNumber) {
      info = undefined
      return
    }
    // Leaving the field with a press on the button must not disable that again
    if (info && number === id) return
    id = number
    info = undefined
    const answer = await api.call('fx/effects/id', { id: number })
    if (mine === round) info = answer
  }
  onMount(() => void ask(String(id)).catch(report))

  const error = $derived.by(() => {
    if (!isNumber) return t('FX_List_No_Number')
    if (!info) return undefined
    if (wants === 'free') return info.isTaken ? t('FX_EffectTree_Extract_Taken') : undefined
    return info.doc === null ? t('FX_EffectList_Missing_Effect', info.name) : undefined
  })
</script>

<div class="id" oninput={(event) => void ask((event.target as HTMLInputElement).value).catch(report)}>
  <span>{label}</span>
  <span class="field">
    <TextField value={String(id)} {label} inputmode="numeric" {error} oncommit={ask} />
    <span class="name">{info ? (wants === 'free' ? info.name : nameOf(info)) : ''}</span>
  </span>
</div>

<style>
  .id {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }

  .field {
    display: grid;
    grid-template-columns: 12rem 1fr;
    align-items: start;
    gap: 0.6rem;
  }

  .name {
    padding-top: 0.25rem;
    color: var(--kit-muted);
    overflow-wrap: anywhere;
  }
</style>
