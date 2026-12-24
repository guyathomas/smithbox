/**
 * The merge panel of the editors, for the commands `<editor>/merge/…` that `sb_core::merge` describes. Each editor has its
 * tool around it, with the options that only it has (tauri/docs/packages/script-text-merge.md).
 */
export { default as Choice } from './Choice.svelte'
export { default as MergePanel } from './MergePanel.svelte'
export { MergeForm } from './state.svelte'
