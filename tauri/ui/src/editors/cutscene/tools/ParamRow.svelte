<!-- A row of a param by its ID or name, or none (`ParamRowCombo` of `CutsceneActorsTool.cs`). -->
<script lang="ts">
  import type { ProjectApi } from '$lib/api'
  import { Combo, t } from '$lib/kit'

  interface Props {
    api: ProjectApi
    param: 'NpcParam' | 'CharaInitParam'
    /** -1 is none. */
    value: number
    label: string
    tip: string
    onselect: (row: number) => void
  }
  let { api, param, value, label, tip, onselect }: Props = $props()

  const none = { value: '-1', label: t('CUTSCENE_ActorsTool_Row_None') }
  let isMissing = $state(false)

  async function rows() {
    const found = await api.call('cutscene/param-rows', { param })
    isMissing = !found.isLoaded
    return [
      none,
      ...found.rows.map(({ id, name }) => ({ value: String(id), label: name ? `${id}  ${name}` : String(id) })),
    ]
  }
</script>

<Combo
  value={String(value)}
  options={rows}
  text={value < 0 ? none.label : undefined}
  {label}
  {tip}
  note={isMissing ? t('CUTSCENE_ActorsTool_No_Param', param) : undefined}
  onselect={(row) => onselect(Number(row))}
/>
