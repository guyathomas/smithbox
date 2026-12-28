<script lang="ts">
  import { Checkbox, Select, TextField } from '$lib/kit'
  import type { Page, PaintOp } from '../../../bindings/ed-maptools/nav'
  import { c, tip, hex, parseHex, flags, levelName } from './state.svelte'

  const { page, value, op, change }: { page: Page; value: number; op?: PaintOp; change: (v: number) => unknown } =
    $props()
  const ngp = $derived(page.game === 'Ngp')
  const nvm = $derived(page.game === 'Nvm')
  const mask = $derived(
    page.legend.reduce((bits, entry) => bits | entry.value, value) |
      page.faceBits.reduce((bits, [bit]) => bits | bit, 0),
  )
  const shown = $derived(
    ngp || nvm
      ? page.faceBits
      : Array.from({ length: 32 }, (_, i): [number, string] => {
          const v = 2 ** i
          return [v, page.faceBits.find(([bit]) => bit === v)?.[1] ?? 'Unknown']
        }).filter(([v]) => (mask & v) !== 0),
  )
  const key = (name: string) => (ngp ? 'Ngp_Attribute_' : nvm ? 'Nvm_Flag_' : 'Bit_') + name
</script>

{#if ngp && (!op || op === 'Level')}
  <Select
    label={c('Ngp_Paint_Level')}
    tip={tip('Ngp_Level')}
    value={String(value & 7)}
    options={Array.from({ length: 8 }, (_, i) => ({ value: String(i), label: levelName(i) }))}
    onselect={(v) => change(((value & ~7) | Number(v)) >>> 0)}
  />
{/if}
{#if ngp && (!op || op === 'Type')}
  <Select
    label={c('Ngp_Paint_Type')}
    tip={tip('Ngp_Type_' + page.ngpTypes[(value & 0x78) >> 3])}
    value={String(value & 0x78)}
    options={page.ngpTypes.map((name, i) => ({
      value: String(i * 8),
      label: '0x' + hex(i * 8, 2) + ' ' + c('Ngp_Type_' + name),
    }))}
    onselect={(v) => change(((value & ~0x78) | Number(v)) >>> 0)}
  />
{/if}
{#if !ngp || !op || op === 'Set'}
  <TextField
    label={c('Paint_Value_TT')}
    value={hex(value, nvm ? 4 : 8)}
    oncommit={(v) => change(parseHex(v, nvm ? 4 : 8))}
  />
  {#if ngp}
    <p>{flags(page, value)}</p>
    {#if value & ~0x7ff}<p class="warn">{c('Ngp_Picked_Unknown_Bits', hex(value & ~0x7ff, 3))}</p>{/if}
  {/if}
{/if}
{#if !ngp || !op || op === 'AddAttributes' || op === 'RemoveAttributes'}
  <div class="fields">
    {#each shown as [bit, name] (bit)}
      <Checkbox
        checked={!!(value & bit)}
        tip={tip(key(name))}
        onchange={(v) => change((v ? value | bit : value & ~bit) >>> 0)}
      >
        {nvm ? name : ngp ? c(key(name)) : hex(bit) + ' ' + c(key(name))}
      </Checkbox>
    {/each}
  </div>
{/if}
