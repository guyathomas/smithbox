<!-- What the word under the mouse means, and what is wrong with it. Data, so only as text. -->
<script lang="ts">
  import { t } from '$lib/kit'
  import Floating from './Floating.svelte'
  import type { Hover } from './hover.svelte'

  let { hover, shown }: { hover: Hover; shown: NonNullable<Hover['shown']> } = $props()

  const doc = $derived(shown.doc)
  const paragraphs = $derived(doc?.description?.split(/\n[ \t]*\n/).filter((part) => part.trim()) ?? [])
</script>

<Floating
  class="kit-selectable"
  role="tooltip"
  anchor={shown.anchor}
  onmouseenter={() => hover.enter()}
  onmouseleave={() => hover.hideSoon()}
>
  <div class="tip">
    {#if doc}
      {#if doc.signature}<div class="signature">{doc.signature}</div>{/if}
      {#each paragraphs as paragraph, index (index)}<p>{paragraph}</p>{/each}
      {#if doc.params?.length}
        <div class="faint">{t('CODE_Hover_Parameters')}</div>
        <dl>
          {#each doc.params as { name, format, description, optional }, index (index)}
            <dt>
              <span class="name">{name}</span>
              <span class="faint">{[format, optional && t('CODE_Hover_Optional')].filter(Boolean).join(', ')}</span>
            </dt>
            {#if description}<dd>{description}</dd>{/if}
          {/each}
        </dl>
      {/if}
      {#if doc.returns}<p>{t('CODE_Hover_Returns', doc.returns)}</p>{/if}
      {#each doc.notes ?? [] as note, index (index)}<p class="faint">{note}</p>{/each}
      {#if doc.unverified}<p class="faint">{t('CODE_Hover_Unverified')}</p>{/if}
    {/if}
    {#if shown.messages.length}
      <div class={['messages', { below: doc }]}>
        {#each shown.messages as { severity, message }, index (index)}<div class={severity}>{message}</div>{/each}
      </div>
    {/if}
  </div>
</Floating>

<style>
  .tip {
    max-width: 35rem;
    padding: 0.35rem 0.6rem;
    overflow-wrap: anywhere;
  }

  .signature,
  p,
  dd,
  .messages > div {
    white-space: pre-wrap;
  }

  .signature {
    color: var(--ImGui_Code_Function);
    font-family: var(--kit-mono);
  }

  .signature:not(:last-child),
  .messages.below {
    margin-bottom: 0.35rem;
    padding-bottom: 0.35rem;
    border-bottom: 1px solid var(--kit-line);
  }

  .messages.below {
    margin: 0.35rem 0 0;
    padding: 0.35rem 0 0;
    border-top: 1px solid var(--kit-line);
    border-bottom: none;
  }

  p {
    margin: 0 0 0.4rem;
  }

  p:last-child {
    margin-bottom: 0;
  }

  .faint {
    color: var(--kit-muted);
  }

  dl {
    margin: 0 0 0.4rem;
    padding-left: 0.75rem;
  }

  dd {
    margin: 0 0 0 0.75rem;
  }

  .name {
    color: var(--ImGui_Code_Constant);
    font-family: var(--kit-mono);
  }

  .error {
    color: var(--kit-error);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
