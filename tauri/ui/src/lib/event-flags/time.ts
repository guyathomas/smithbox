import { t } from '$lib/kit'

/** `14:03:09`, or with tenths of a second `14:03:09.4`. */
export function clock(at: number, tenths = false): string {
  const time = new Date(at)
  const parts = [time.getHours(), time.getMinutes(), time.getSeconds()].map((part) => String(part).padStart(2, '0'))
  return parts.join(':') + (tenths ? `.${Math.floor(time.getMilliseconds() / 100)}` : '')
}

/** How long ago something was. After an hour, when it was. */
export function ago(at: number, now: number): string {
  const seconds = Math.max(0, Math.floor((now - at) / 1000))
  if (seconds < 60) return t('EVENTFLAG_Tool_Ago_Seconds', seconds)
  if (seconds < 3600) return t('EVENTFLAG_Tool_Ago_Minutes', Math.floor(seconds / 60))
  return clock(at)
}
