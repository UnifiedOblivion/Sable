/** Reads an Ask answer written as Markdown into blocks the history page can lay out:
 *  a research report (`crates/voice/src/research.rs`) or any answer with headings, lists or a
 *  table. Only text is produced here. A source opens through the shell, which reads its address
 *  from the saved report, so nothing in an answer can name an address to open. */

export type Inline =
  | { t: 'text' | 'b' | 'i' | 'code'; s: string }
  | { t: 'cite'; n: number }

export type Block =
  | { k: 'h'; level: number; inl: Inline[] }
  | { k: 'p' | 'note'; inl: Inline[] }
  | { k: 'ul' | 'ol'; items: Inline[][] }
  | { k: 'table'; head: Inline[][]; rows: Inline[][][] }

export type Source = { n: number; title: string; domain: string }

export type Report = {
  /** The report's own title, when it opens with one. */
  title: string
  blocks: Block[]
  sources: Source[]
  /** "Sources consulted": pages found but not cited in the text. */
  consulted: boolean
  /** How the report was made: date, searches, model, cost. */
  made: string
}

const BLOCK = /^(#{1,4} |\s*[-*] |\s*\d{1,3}[.)] |\|)/m

/** Whether an answer carries structure worth laying out. A plain reply keeps its plain look. */
export const structured = (text: string) => BLOCK.test(text)

const INLINE = /(\*\*[^*\n]+\*\*|`[^`\n]+`|\[\d{1,3}\]|\[[^\]\n]+\]\(https?:\/\/[^\s)]+(?:\([^\s)]*\)[^\s)]*)*\)|\*[^*\s][^*\n]*\*)/g

function inline(text: string, cited: (n: number) => boolean): Inline[] {
  const out: Inline[] = []
  for (const part of text.split(INLINE)) {
    if (!part) continue
    if (part.startsWith('**') && part.endsWith('**') && part.length > 4) out.push({ t: 'b', s: part.slice(2, -2) })
    else if (part.startsWith('`') && part.endsWith('`') && part.length > 2) out.push({ t: 'code', s: part.slice(1, -1) })
    else if (/^\[\d{1,3}\]$/.test(part)) {
      const n = +part.slice(1, -1)
      out.push(cited(n) ? { t: 'cite', n } : { t: 'text', s: part })
    } else if (part.startsWith('[') && part.endsWith(')') && part.includes('](')) out.push({ t: 'text', s: part.slice(1, part.indexOf('](')) })
    else if (part.startsWith('*') && part.endsWith('*') && part.length > 2) out.push({ t: 'i', s: part.slice(1, -1) })
    else out.push({ t: 'text', s: part })
  }
  return out
}

function domain(url: string) {
  try {
    return new URL(url).hostname.replace(/^www\./, '')
  } catch {
    return ''
  }
}

const cells = (line: string) => line.trim().replace(/^\||\|$/g, '').split('|').map(c => c.trim())

export function read(text: string): Report {
  const lines = text.replace(/\r/g, '').split('\n')
  // The sources come first, so a citation in the text knows whether its number is listed.
  const sources: Source[] = []
  let consulted = false, made = ''
  for (let i = 0; i < lines.length; i++) {
    const name = /^#{1,3} +(sources(?: consulted)?)\s*$/i.exec(lines[i])
    if (!name) continue
    const found: Source[] = []
    let j = i + 1
    for (; j < lines.length; j++) {
      const row = /^\s*(\d{1,3})[.)] +\[([^\]]*)\]\((https?:\/\/\S+)\)\s*$/.exec(lines[j])
      if (row) found.push({ n: +row[1], title: row[2].trim() || domain(row[3]), domain: domain(row[3]) })
      else if (lines[j].trim()) break
    }
    if (found.length) {
      sources.push(...found)
      consulted = /consulted/i.test(name[1])
      lines.splice(i, j - i)
    }
    break
  }
  // The last lines say how the report was made.
  for (let i = lines.length - 1; i >= 0 && i >= lines.length - 4; i--) {
    const note = /^_(Researched .+)_$/.exec(lines[i].trim())
    if (!note) continue
    made = note[1]
    lines.splice(i, 1)
    if (lines[i - 1]?.trim() === '---') lines.splice(i - 1, 1)
    break
  }
  const cited = (n: number) => sources.some(s => s.n === n)
  const blocks: Block[] = []
  let title = ''
  let para: string[] = []
  const flush = () => {
    if (!para.length) return
    const joined = para.join(' ')
    const note = /^_(.+)_$/.exec(joined)
    blocks.push({ k: note ? 'note' : 'p', inl: inline(note ? note[1] : joined, cited) })
    para = []
  }
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i]
    const heading = /^(#{1,4}) +(.*)$/.exec(line)
    if (heading) {
      flush()
      const words = heading[2].replace(/\s+#+\s*$/, '').trim()
      if (heading[1].length === 1 && !title && !blocks.length) title = words.replace(/\*\*/g, '')
      else blocks.push({ k: 'h', level: Math.max(2, heading[1].length), inl: inline(words, cited) })
      continue
    }
    const bullet = /^\s*[-*] +(.*)$/.exec(line), step = /^\s*\d{1,3}[.)] +(.*)$/.exec(line)
    if (bullet || step) {
      flush()
      const k = bullet ? 'ul' : 'ol'
      const last = blocks[blocks.length - 1]
      const list = last?.k === k ? last : (blocks.push({ k, items: [] }), blocks[blocks.length - 1] as Extract<Block, { k: 'ul' | 'ol' }>)
      let words = (bullet ?? step)![1]
      // A wrapped item continues on indented lines.
      while (/^\s{2,}\S/.test(lines[i + 1] ?? '') && !/^\s*([-*]|\d{1,3}[.)]) /.test(lines[i + 1])) words += ' ' + lines[++i].trim()
      list.items.push(inline(words, cited))
      continue
    }
    if (line.trim().startsWith('|')) {
      flush()
      const rows: string[][] = []
      for (; i < lines.length && lines[i].trim().startsWith('|'); i++) {
        if (!/^\s*\|?\s*:?-{2,}/.test(lines[i])) rows.push(cells(lines[i]))
      }
      i--
      const [head, ...rest] = rows
      if (head) blocks.push({ k: 'table', head: head.map(c => inline(c, cited)), rows: rest.map(r => r.map(c => inline(c, cited))) })
      continue
    }
    if (!line.trim() || /^\s*(-{3,}|\*{3,})\s*$/.test(line)) {
      flush()
      continue
    }
    para.push(line.trim())
  }
  flush()
  return { title, blocks, sources, consulted, made }
}

/** An answer's opening words for the list, without Markdown or citation marks. */
export const plain = (text: string) =>
  text.replace(/^# .*\n+/, '').replace(/\[([^\]\n]+)\]\(https?:\/\/[^\s)]+\)/g, '$1').replace(/\s?\[\d{1,3}\]/g, '').replace(/\*\*|`|^#{1,6} |^\s*[-*] |^\|.*$|^_Researched .*$|^---$/gm, '').replace(/\s+/g, ' ').trim()
