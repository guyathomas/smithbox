<!-- One of a list that the selected project gives. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Select, t } from '$lib/kit'
  import { shell } from '$lib/shell'
  import type { ChoiceList } from './definitions/define'
  import { listChoices } from './store.svelte'

  interface Props {
    value: string
    list: ChoiceList
    label: string
    onchange: (value: string) => Promise<unknown>
  }

  let { value, list, label, onchange }: Props = $props()

  const choices = resource(async () => (shell.selected === null ? [] : listChoices(list, shell.selected)), {
    outdated: () => false,
  })
  const options = $derived((choices.value ?? []).map(({ value, text }) => ({ value, label: t(text) })))
</script>

<Select {value} {options} {label} onselect={onchange} error={choices.error?.message} />
