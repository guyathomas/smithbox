<script lang="ts">
  import { hasText, Select, t } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import SettingCheck from '../SettingCheck.svelte'
  import SettingColor from '../SettingColor.svelte'
  import SettingNumber from '../SettingNumber.svelte'
  import Row from '../Row.svelte'
  import type { Field } from './controls'

  let { settings, fields }: { settings: LiveSettings; fields: Field[] } = $props()
</script>

{#if settings.value}
  {const values = $derived(settings.value)}
  {#each fields as field (field.name)}
    {const { text, requires } = $derived(field)}
    <div inert={requires !== undefined && !values[requires]}>
      {#if field.kind === 'check'}
        <SettingCheck {settings} name={field.name} {text} />
      {:else if field.kind === 'value'}
        <SettingNumber {settings} name={field.name} {text} range={field.range} late={field.late} />
      {:else if field.kind === 'color'}
        <SettingColor {settings} name={field.name} {text} />
      {:else}
        <Row label={t(text)} tip={hasText(text + '_TT') ? t(text + '_TT') : undefined}>
          <Select
            label={t(text)}
            value={String(values[field.name])}
            options={field.choices.map((key, index) =>
              typeof key === 'string'
                ? { value: String(index), label: t(key) }
                : { value: String(key), label: String(key) },
            )}
            onselect={(value) => settings.change({ [field.name]: Number(value) })}
          />
        </Row>
      {/if}
    </div>
  {/each}
{/if}

<style>
  div[inert] {
    opacity: 0.58;
  }
</style>
