// Project the upstream SoapstoneLib generated lookup tables into the
// values used by Smithbox. Preserve their order for ambiguous binder IDs.
import { createReadStream, writeFileSync } from 'node:fs'
import { createInterface } from 'node:readline'

const source = new URL('../../../../src/Andre/SoapstoneLib/SoapstoneLib/SoulsFmg.Data.cs', import.meta.url)
const target = new URL('../src/soapstone/objects/fmg.tsv', import.meta.url)
const games = new Map()
let current
for await (const row of createInterface({input: createReadStream(source), crlfDelay: Infinity})) {
  const game = /\[FromSoftGame\.(\w+)\] = new FmgGameInfo/.exec(row)
  if (game) {
    current = game[1]
    games.set(current, [])
    continue
  }
  if (row.includes('new FmgKeyInfo(')) {
    const match = /new FmgKeyInfo\(FromSoftGame\.(\w+), FmgCategory\.(\w+), FmgType\.(\w+), FmgType\.(\w+), "([^"]*)", (-?\d+)\)/.exec(row)
    if (!match || match[1] !== current) throw Error(row)
    games.get(current).push([match[3],match[4],match[2],match[5],match[6]])
  }
  const lang = /\["([^"]+)"\] = FmgLanguage\.(\w+),/.exec(row)
  if (lang) games.get(current).push([lang[2],lang[1]])
}
const table = []
for (const [game, rows] of games) {
  if (!rows.some(row => row.length === 5) || !rows.some(row => row.length === 2)) throw Error(game)
  table.push(game, ...rows.map(row => row.join('\t')))
}
writeFileSync(target, table.join('\n')+'\n')
