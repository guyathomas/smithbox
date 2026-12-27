<!-- The three parts of the number of an asset that is a posed body (`EldenRingAssetMaskAndAnimRow`). -->
<script lang="ts">
  import { Combo, t } from '$lib/kit'
  import type { PartProps } from '$lib/props'

  interface Part {
    label: string
    current: string | null
    none: string
    options: { value: string; name: string; part: number }[]
  }

  const { data, place, edit }: PartProps = $props()
  const parts = $derived(data as Part[])
  // Two choices can lead to one number, so the part tells them apart
  const none = 'none'
  const choices = ({ options }: Part) => [
    { value: none, label: t('MAP_Properties_Asset_None') },
    ...options.map(({ name, part }) => ({ value: String(part), label: `${part}: ${name}` })),
  ]
  const chosen = ({ current, options }: Part) => String(options.find(({ value }) => value === current)?.part ?? none)
  const numberOf = (part: Part, choice: string) =>
    part.options.find((option) => String(option.part) === choice)?.value ?? part.none
</script>

<div class="parts">
  {#each parts as part (part.label)}
    <div class="line">
      <span>{t(part.label)}</span>
      <Combo
        label={t(part.label)}
        value={chosen(part)}
        target={{ place, part }}
        options={choices(part)}
        onselect={(choice, from) => edit([numberOf(from.part, choice)], from.place)}
      />
    </div>
  {/each}
</div>

<style>
  .parts {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    width: 100%;
  }

  .line {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  span {
    flex: 0 0 6rem;
    color: var(--kit-muted);
  }
</style>
