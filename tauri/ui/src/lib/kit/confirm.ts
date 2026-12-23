import { mount, unmount } from 'svelte'
import Confirm from './Confirm.svelte'

export interface Question {
  title: string
  text: string
  accept?: string
  cancel?: string
  danger?: boolean
}

/** Asks and waits: `if (await confirm({ title, text, danger: true })) ...`. */
export function confirm(question: Question): Promise<boolean> {
  return new Promise((resolve) => {
    let answered = false
    const answer = (yes: boolean) => {
      if (answered) return
      answered = true
      resolve(yes)
      // After the dialog gave the focus back
      setTimeout(() => void unmount(shown))
    }
    const shown = mount(Confirm, {
      target: document.body,
      props: { ...question, open: true, onaccept: () => answer(true), oncancel: () => answer(false) },
    })
  })
}
