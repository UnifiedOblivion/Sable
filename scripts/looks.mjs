// Prints the app's looks as JSON, as Appearance has them: what choosing each
// one sets, and the light of the picture it is chosen by.
//   node scripts/looks.mjs
// The scene `stills::named_looks` reads it. The list is the page's own. Node
// 22.18 and newer read TypeScript, but not a name without its ending.
import { registerHooks } from 'node:module'

registerHooks({ resolve: (name, from, next) => next(/^\.+\/[^.]*$/.test(name) ? name + '.ts' : name, from) })
// The page looks for its shell as it loads. There is none here.
globalThis.window = { chrome: {} }
const { THEMES, patchOf } = await import('../ui/src/themes.ts')
const { SCENES } = await import('../ui/src/scenes.ts')

const number = colour => parseInt(colour.slice(1), 16)
const looks = THEMES.filter(theme => theme.look).map(theme => {
  const { mood, paper = false } = SCENES[theme.tone]
  return { name: theme.name, set: patchOf(theme, { settings_theme: 'Dark' }), light: { mood: mood.map(number), hot: number(theme.hot), paper } }
})
console.log(JSON.stringify(looks))
