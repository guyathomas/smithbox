<script lang="ts">
  import { Button, Dialog, t } from '$lib/kit'
  import { answerPrompt, prompt } from './unsaved.svelte'

  const asking = $derived(prompt.state === 'asking')
  const files = $derived(prompt.groups.reduce((sum, group) => sum + group.editors.length, 0))
</script>

<Dialog
  bind:open={() => prompt.action !== undefined, (open) => !open && asking && answerPrompt('cancel')}
  title={t('UNSAVED_Header')}
  width={36}
  danger
  apply={t('UNSAVED_Action_Save_All')}
  cancel={t('UNSAVED_Action_Cancel')}
  applyTip={t('UNSAVED_Action_Save_All_TT')}
  cancelTip={t('UNSAVED_Action_Cancel_TT')}
  blocked={!asking && t('UNSAVED_Saving')}
  onapply={() => {
    answerPrompt('save')
    // The question closes it when everything is saved
    return false
  }}
>
  {#if asking}
    <p>{t(`UNSAVED_Message_${prompt.action ?? 'Exit'}`, prompt.project)}</p>
    {#if prompt.incomplete}<p class="warning" role="alert">{t('UNSAVED_Save_Incomplete')}</p>{/if}
    <div class="list">
      {#each prompt.groups as group, at (at)}
        {#if prompt.groups.length > 1}<div class="project">{group.project}</div>{/if}
        {#each group.editors as editor, nth (nth)}
          <details open={files < 4 || prompt.incomplete}>
            <summary>{t('UNSAVED_Editor_Entry', editor.name, editor.files.length)}</summary>
            <ul class="kit-selectable">
              {#each editor.files as file, index (index)}<li>{file}</li>{/each}
            </ul>
          </details>
        {/each}
      {/each}
    </div>
  {:else}
    <p role="status">{t('UNSAVED_Saving')}</p>
  {/if}
  {#snippet buttons()}
    <Button disabled={!asking} tip={t('UNSAVED_Action_Discard_TT')} onclick={() => answerPrompt('discard')}>
      {t(`UNSAVED_Action_Discard_${prompt.action ?? 'Exit'}`)}
    </Button>
  {/snippet}
</Dialog>

<style>
  p {
    margin: 0 0 0.6rem;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .list {
    max-height: 21rem;
    padding: 0.4rem 0.6rem;
    overflow: auto;
    border: 1px solid var(--kit-line);
    background: var(--ImGui_ChildBg);
  }

  .project {
    margin-top: 0.3rem;
    font-weight: 600;
  }

  .project ~ details {
    margin-left: 0.8rem;
  }

  ul {
    margin: 0.1rem 0 0.4rem;
    padding: 0 0 0 1.2rem;
    list-style: none;
  }

  li {
    overflow-wrap: anywhere;
  }
</style>
