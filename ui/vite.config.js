import { defineConfig } from 'vite'
import { svelte } from '@sveltejs/vite-plugin-svelte'
import { viteSingleFile } from 'vite-plugin-singlefile'

/** Two rules every style sheet keeps, whoever writes it.
 *
 *  Four weights. A variable font is cut again for each weight on the page, and 27 of them took
 *  110 ms of every open. A weight between two steps takes the nearer one.
 *
 *  Widths are the page's own. Settings text size zooms the page, and a media query would go on
 *  reading the window, so `@media (max-width: …)` asks the `page` container instead. The editor
 *  has no such setting and keeps its media queries. */
const step = w => w < 475 ? 450 : w < 535 ? 500 : w < 605 ? 570 : 640
const house = {
  name: 'house-styles',
  enforce: 'pre',
  transform(code, id) {
    if (!/\.css($|\?)/.test(id) || id.includes('node_modules')) return
    const css = code
      .replace(/(font-weight:\s*|font:\s*)([1-9]\d\d)\b/g, (_, rule, w) => rule + step(+w))
      .replace(/@media\s*(\((?:max|min)-width:[^)]+\))/g, id.includes('Editor.svelte') ? '@media $1' : '@container page $1')
    return { code: css, map: null }
  },
}
export default defineConfig({ plugins: [house, svelte(), viteSingleFile()] })
