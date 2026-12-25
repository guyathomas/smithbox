import { mount, unmount } from 'svelte'
import Choice from './Choice.svelte'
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

export interface Choices<Id extends string> {
  title: string
  text: string
  /** The first is the button that stands out. */
  choices: readonly { id: Id; label: string }[]
}

/** As `confirm`, with several answers. Undefined: Cancel. */
export function choose<const Id extends string>(question: Choices<Id>): Promise<Id | undefined> {
  return new Promise((resolve) => {
    let answered = false
    const answer = (id?: string) => {
      if (answered) return
      answered = true
      resolve(id as Id | undefined)
      setTimeout(() => void unmount(shown))
    }
    const shown = mount(Choice, {
      target: document.body,
      props: { ...question, open: true, onchoose: answer, oncancel: () => answer() },
    })
  })
}
