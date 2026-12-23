/** `string.Format` as far as the localization files use it: `{0}`, `{1,-8}`, and numbers as `{0:D6}`, `F2`, `X2`, `0.##`. */
export function format(template: string, args: readonly unknown[]): string {
  return template.replace(/\{\{|\}\}|\{(\d+)(?:,(-?\d+))?(?::([^{}]*))?\}/g, (whole, index, width, spec) => {
    if (whole === '{{') return '{'
    if (whole === '}}') return '}'
    // The C# throws. A text with a gap is of more use
    if (Number(index) >= args.length) return whole
    const value = args[Number(index)]
    const text = typeof value === 'number' && spec ? number(value, spec) : String(value ?? '')
    if (!width) return text
    return Number(width) < 0 ? text.padEnd(-Number(width)) : text.padStart(Number(width))
  })
}

function number(value: number, spec: string): string {
  const standard = /^([DFX])(\d*)$/i.exec(spec)
  if (standard) {
    const digits = Number(standard[2] || 0)
    const kind = standard[1]!
    if (kind.toUpperCase() === 'F') return value.toFixed(standard[2] ? digits : 2)
    if (kind.toUpperCase() === 'D') {
      return (value < 0 ? '-' : '') + String(Math.abs(Math.trunc(value))).padStart(digits, '0')
    }
    // Negative numbers as 32 bits, which is what an int gives
    const hex = (value < 0 ? value >>> 0 : value).toString(16).padStart(digits, '0')
    return kind === 'X' ? hex.toUpperCase() : hex
  }
  const custom = /^(0+)(?:\.(0*)(#*))?$/.exec(spec)
  if (!custom) return String(value)
  const [, whole = '', fixed = '', optional = ''] = custom
  let [front = '', back = ''] = Math.abs(value)
    .toFixed(fixed.length + optional.length)
    .split('.')
  while (back.length > fixed.length && back.endsWith('0')) back = back.slice(0, -1)
  front = front.padStart(whole.length, '0')
  const sign = value < 0 && /[1-9]/.test(front + back) ? '-' : ''
  return sign + front + (back && `.${back}`)
}
