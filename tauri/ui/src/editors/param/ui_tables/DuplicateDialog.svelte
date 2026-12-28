<!-- Whether a duplicated group can join an existing one. -->
<script lang="ts">
  import { Checkbox, t } from '$lib/kit'
  import Options from '../ui_shell_lists/DuplicateOptions.svelte'

  let { open = $bindable(), duplicate }: { open: boolean; duplicate: () => Promise<unknown> } = $props()
  const keys = ['Param_TableGroupView_AllowDuplicateInject'] as const
  let joins = $state(false)
</script>

<Options
  bind:open
  table
  {keys}
  {duplicate}
  read={(values) => (joins = values.Param_TableGroupView_AllowDuplicateInject ?? false)}
  changes={() => ({ Param_TableGroupView_AllowDuplicateInject: joins })}
>
  <Checkbox
    checked={joins}
    onchange={(on) => void (joins = on)}
    tip={t('PARAM_TableWindow_Duplicate_Toggle_Unrestricted_TT')}
  >
    {t('PARAM_TableWindow_Duplicate_Toggle_Unrestricted')}
  </Checkbox>
</Options>
