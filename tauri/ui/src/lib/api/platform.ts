/** What the system does for the page. The program does it, as a page can't; nothing here blocks the page. */
import type { MessageOptions, PickOptions } from '../../bindings/sb-contract/platform'
import { startAppTask } from './index'

export type { FileFilter, MessageOptions, PickOptions } from '../../bindings/sb-contract/platform'

/** The path, or null when the user cancels, here and in the next three. */
export const pickFile = (options: PickOptions = {}) => startAppTask('platform/pick-file', options).done
export const pickFiles = (options: PickOptions = {}) => startAppTask('platform/pick-files', options).done
export const pickFolder = (options: PickOptions = {}) => startAppTask('platform/pick-folder', options).done
export const pickSavePath = (options: PickOptions = {}) => startAppTask('platform/pick-save-path', options).done

export const openFolder = (folder: string) => startAppTask('platform/open-folder', folder).done
export const revealFile = (file: string) => startAppTask('platform/reveal-file', file).done
export const openLink = (url: string) => startAppTask('platform/open-link', url).done

/** Boxes of the system. The kit's `Dialog` and `Confirm` are for everything else. */
export const message = (options: MessageOptions) => startAppTask('platform/message', options).done
export const confirm = (options: MessageOptions) => startAppTask('platform/confirm', options).done

export const readClipboard = () => startAppTask('platform/read-clipboard').done
export const writeClipboard = (text: string) => startAppTask('platform/write-clipboard', text).done
