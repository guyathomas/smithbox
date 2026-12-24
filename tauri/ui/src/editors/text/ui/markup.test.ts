import { expect, test } from 'vitest'
import { setTexts } from '$lib/kit'
import { pieces, warnings } from './markup'

setTexts({
  TEXT_Markup_Warning_Unclosed_Font: 'open {0}',
  TEXT_Markup_Warning_Stray_Font_Close: 'stray {0}',
  TEXT_Markup_Warning_Unclosed_Tag: 'unclosed {0}',
})

test('text in the colour of the font around it', () => {
  expect(pieces('a<font color="#FF0000">b<FONT colour=00ff00>c</font>d</font>e')).toEqual([
    { text: 'a', isTag: false, color: undefined },
    { text: '<font color="#FF0000">', isTag: true },
    { text: 'b', isTag: false, color: '#FF0000' },
    { text: '<FONT colour=00ff00>', isTag: true },
    { text: 'c', isTag: false, color: '#00ff00' },
    { text: '</font>', isTag: true },
    { text: 'd', isTag: false, color: '#FF0000' },
    { text: '</font>', isTag: true },
    { text: 'e', isTag: false, color: undefined },
  ])
  expect(pieces('')).toEqual([])
})

test('what is wrong with the markup', () => {
  expect(warnings('Press <?keyicon@31?> to <b>go</b>')).toEqual([])
  expect(warnings('<font size="2">a')).toEqual(['open 1'])
  expect(warnings('a</font><font>b</font>')).toEqual(['stray 1'])
  expect(warnings('1 < 2 <font>')).toEqual(['open 1', 'unclosed 1'])
  expect(warnings('1 < 2')).toEqual(['unclosed 1'])
})
