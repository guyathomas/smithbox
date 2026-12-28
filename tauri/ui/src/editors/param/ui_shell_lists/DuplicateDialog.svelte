<!-- Which references follow the rows that are duplicated. -->
<script lang="ts">
  import { Checkbox, t } from '$lib/kit'
  import type { DuplicateOptions } from '../../../bindings/ed-param/edit_core'
  import Options from './DuplicateOptions.svelte'

  interface Props {
    open: boolean
    /** Without them it says nothing about references. */
    options?: DuplicateOptions
    duplicate: () => Promise<unknown>
  }

  let { open = $bindable(), options, duplicate }: Props = $props()

  const kinds = ['Attack', 'Bullet', 'Behavior', 'SpEffect', 'Source'] as const
  type Kind = (typeof kinds)[number]
  const settingOf = (kind: Kind) => `Param_Toolbar_Duplicate_Affect${kind}Field` as const
  const keys = kinds.map(settingOf)
  let moved = $state<Partial<Record<Kind, boolean>>>({})

  const there = $derived(kinds.filter((kind) => options?.fields.some((field) => field.kinds.includes(kind))))
  const fields = $derived(options?.fields.filter((field) => field.kinds.some((kind) => moved[kind as Kind])) ?? [])
</script>

<Options
  bind:open
  {keys}
  {duplicate}
  read={(values) => (moved = Object.fromEntries(kinds.map((kind) => [kind, values[settingOf(kind)] ?? false])))}
  changes={() => Object.fromEntries(kinds.map((kind) => [settingOf(kind), moved[kind] ?? false]))}
>
  {#snippet children(by)}
    {#if there.length}
      <p>{t('PARAM_Duplicate_Reference_Header')}</p>
      {#each there as kind (kind)}
        <div>
          <Checkbox checked={moved[kind] ?? false} onchange={(on) => void (moved[kind] = on)}>
            {t(`PARAM_Duplicate_Reference_${kind}`)}
          </Checkbox>
        </div>
      {/each}
      {#if fields.length}
        <p>
          {by ? t('PARAM_Duplicate_Reference_Preview', by) : t('PARAM_Duplicate_Reference_Offset_Zero')}
          <br />{fields.map((field) => field.field).join(', ')}
        </p>
      {/if}
    {:else if options}
      <p class="hint">{t('PARAM_Duplicate_Reference_None')}</p>
    {/if}
  {/snippet}
</Options>

<style>
  p {
    margin: 0.4rem 0;
  }

  .hint {
    color: var(--kit-muted);
    white-space: pre-line;
  }
</style>
