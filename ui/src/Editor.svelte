<script lang="ts">
  /** Sable Annotation Editor: black stage, crisp backlit
   *  tool wells, pearl primary Save to Shelf action, full HTML5 2D Canvas annotation
   *  tools, real pixelate redaction, crop, undo/redo, and zero-residue IPC. */
  import { onMount, tick } from 'svelte'
  import Icon from './Icon.svelte'
  import { cornerRadius, tempo, type CornerStyle, type Prefs } from './shell'
  import { apply, type Accent } from './accent'
  import {
    SWATCHES,
    STROKE_WIDTHS,
    exportCompositedPng,
    hitAnnotation,
    normalizeRect,
    renderScene,
    translateAnnotation,
    type Annotation,
    type CropBox,
    type Pt,
    type Tool,
  } from './editorDoc'

  type InitPayload = {
    dataUrl: string
    width: number
    height: number
    title: string
    accent?: Accent
    cornerStyle?: CornerStyle
    speed?: Prefs['animation_speed']
    balanced?: boolean
    focus?: boolean
    contrast?: boolean
    dither?: number
    animateIcons?: boolean
    iconMotion?: Prefs['icon_motion']
    /** Sable's Reduced motion, or fades turned off: every state shows at once. */
    calm?: boolean
  }
  type EditorIncoming = {
    init?: InitPayload
    saved?: { action: 'copy' | 'save'; ok: boolean; id?: number }
    exercise?: boolean
    capture?: boolean
  }
  type Bridge = {
    postMessage: (m: object) => void
    addEventListener: (type: string, cb: (e: MessageEvent<EditorIncoming>) => void) => void
    removeEventListener: (type: string, cb: (e: MessageEvent<EditorIncoming>) => void) => void
  }
  const web = (window as unknown as { chrome: { webview: Bridge } }).chrome.webview
  const send = (cmd: string, data: object = {}) => web.postMessage({ cmd, ...data })

  const tools: { id: Tool; label: string; icon: string; key: string }[] = [
    { id: 'select', label: 'Select / Move', icon: 'cursor', key: 'V' },
    { id: 'arrow', label: 'Arrow', icon: 'arrow', key: 'A' },
    { id: 'rect', label: 'Rectangle', icon: 'rect', key: 'R' },
    { id: 'ellipse', label: 'Ellipse', icon: 'ellipse', key: 'O' },
    { id: 'highlight', label: 'Highlighter', icon: 'highlighter', key: 'H' },
    { id: 'pen', label: 'Pen', icon: 'pen', key: 'P' },
    { id: 'redact', label: 'Blur / Pixelate Redaction', icon: 'redact', key: 'B' },
    { id: 'text', label: 'Text Callout', icon: 'type', key: 'T' },
    { id: 'step', label: 'Step Number', icon: 'step', key: 'N' },
    { id: 'crop', label: 'Crop', icon: 'crop', key: 'C' },
  ]

  let title = $state('Screenshot')
  let imgWidth = $state(0)
  let imgHeight = $state(0)
  let loaded = $state(false)
  let busy = $state(false)
  let status = $state('')
  let calm = $state(false)
  let speed = $state<Prefs['animation_speed']>('Balanced')
  let balanced = $state(false), focus = $state(false), contrast = $state(false)
  let dither = $state(0), animateIcons = $state(true), steady = $state(false)
  let corners = $state<CornerStyle>('Rounded')

  let tool = $state<Tool>('arrow')
  let color = $state(SWATCHES[0].hex)
  let strokeWidth = $state(STROKE_WIDTHS[1].px)

  let items = $state<Annotation[]>([])
  let undoStack = $state<Annotation[][]>([])
  let redoStack = $state<Annotation[][]>([])
  let selectedId = $state<number | null>(null)
  let crop = $state<CropBox | null>(null)
  let cropDraft = $state<CropBox | null>(null)
  let draft = $state<Annotation | null>(null)

  let textEditor = $state<{ x: number; y: number; value: string } | null>(null)
  let textInput = $state<HTMLInputElement>()
  let canvasEl = $state<HTMLCanvasElement>()
  let sourceImg: HTMLImageElement | null = null
  let nextId = 1

  let dragging = false
  let dragStart: Pt = { x: 0, y: 0 }
  let moveOrigin: Annotation | null = null

  const canUndo = $derived(undoStack.length > 0)
  const canRedo = $derived(redoStack.length > 0)
  const active = $derived(tools.find(t => t.id === tool))
  const stepNext = $derived(
    items.reduce((max, a) => (a.kind === 'step' ? Math.max(max, a.n) : max), 0) + 1,
  )
  const activeDims = $derived(
    crop && crop.w >= 8 && crop.h >= 8
      ? `${Math.round(crop.w)} × ${Math.round(crop.h)} (cropped)`
      : `${imgWidth} × ${imgHeight}`,
  )

  function repaint() {
    if (!canvasEl || !sourceImg || !loaded) return
    const ctx = canvasEl.getContext('2d')
    if (!ctx) return
    renderScene(ctx, sourceImg, items, draft, selectedId, crop, cropDraft)
  }

  $effect(() => {
    void [loaded, items, draft, selectedId, crop, cropDraft]
    repaint()
  })

  function pushHistory() {
    undoStack = [...undoStack.slice(-39), items.map(a => ({ ...a }))]
    redoStack = []
  }

  function undo() {
    if (!undoStack.length) return
    redoStack = [...redoStack, items]
    items = undoStack[undoStack.length - 1]
    undoStack = undoStack.slice(0, -1)
    selectedId = null
  }

  function redo() {
    if (!redoStack.length) return
    undoStack = [...undoStack, items]
    items = redoStack[redoStack.length - 1]
    redoStack = redoStack.slice(0, -1)
    selectedId = null
  }

  function deleteSelected() {
    if (selectedId === null) return
    pushHistory()
    items = items.filter(a => a.id !== selectedId)
    selectedId = null
  }

  function canvasPoint(e: PointerEvent): Pt {
    const rect = canvasEl!.getBoundingClientRect()
    const sx = canvasEl!.width / Math.max(1, rect.width)
    const sy = canvasEl!.height / Math.max(1, rect.height)
    return {
      x: Math.max(0, Math.min(canvasEl!.width, (e.clientX - rect.left) * sx)),
      y: Math.max(0, Math.min(canvasEl!.height, (e.clientY - rect.top) * sy)),
    }
  }

  function commitText() {
    if (!textEditor) return
    const value = textEditor.value.trim()
    if (value) {
      pushHistory()
      items = [
        ...items,
        {
          id: nextId++,
          kind: 'text',
          x: textEditor.x,
          y: textEditor.y,
          text: value,
          color,
          size: Math.max(14, Math.round(strokeWidth * 3.8)),
        },
      ]
    }
    textEditor = null
  }

  async function onPointerDown(e: PointerEvent) {
    if (!canvasEl || !loaded || e.button !== 0) return
    if (textEditor) commitText()
    const pt = canvasPoint(e)

    if (tool === 'text') {
      textEditor = { x: pt.x, y: pt.y, value: '' }
      await tick()
      textInput?.focus()
      return
    }

    if (tool === 'step') {
      pushHistory()
      items = [
        ...items,
        {
          id: nextId++,
          kind: 'step',
          x: pt.x,
          y: pt.y,
          n: stepNext,
          color,
          radius: Math.max(14, Math.round(strokeWidth * 3.2)),
        },
      ]
      return
    }

    canvasEl.setPointerCapture(e.pointerId)
    dragging = true
    dragStart = pt

    if (tool === 'select') {
      const hit = hitAnnotation(items, pt.x, pt.y)
      selectedId = hit
      moveOrigin = hit !== null ? items.find(a => a.id === hit) ?? null : null
      if (moveOrigin) pushHistory()
      return
    }

    selectedId = null
    if (tool === 'crop') {
      cropDraft = { x: pt.x, y: pt.y, w: 0, h: 0 }
      return
    }

    const id = nextId++
    if (tool === 'arrow') {
      draft = { id, kind: 'arrow', x1: pt.x, y1: pt.y, x2: pt.x, y2: pt.y, color, width: strokeWidth }
    } else if (tool === 'rect') {
      draft = { id, kind: 'rect', x: pt.x, y: pt.y, w: 0, h: 0, color, width: strokeWidth }
    } else if (tool === 'ellipse') {
      draft = { id, kind: 'ellipse', x: pt.x, y: pt.y, w: 0, h: 0, color, width: strokeWidth }
    } else if (tool === 'redact') {
      draft = { id, kind: 'redact', x: pt.x, y: pt.y, w: 0, h: 0, block: Math.max(10, Math.round(strokeWidth * 3)) }
    } else if (tool === 'pen') {
      draft = { id, kind: 'pen', points: [pt], color, width: strokeWidth }
    } else if (tool === 'highlight') {
      draft = { id, kind: 'highlight', points: [pt], color, width: strokeWidth }
    }
  }

  function onPointerMove(e: PointerEvent) {
    if (!dragging || !canvasEl) return
    const pt = canvasPoint(e)

    if (tool === 'select' && selectedId !== null && moveOrigin) {
      const dx = pt.x - dragStart.x
      const dy = pt.y - dragStart.y
      items = items.map(a => (a.id === selectedId ? translateAnnotation(moveOrigin!, dx, dy) : a))
      return
    }

    if (tool === 'crop') {
      cropDraft = normalizeRect(dragStart.x, dragStart.y, pt.x, pt.y)
      return
    }

    if (!draft) return
    if (draft.kind === 'arrow') {
      draft = { ...draft, x2: pt.x, y2: pt.y }
    } else if (draft.kind === 'rect' || draft.kind === 'ellipse' || draft.kind === 'redact') {
      const r = normalizeRect(dragStart.x, dragStart.y, pt.x, pt.y)
      draft = { ...draft, ...r }
    } else if (draft.kind === 'pen' || draft.kind === 'highlight') {
      draft = { ...draft, points: [...draft.points, pt] }
    }
  }

  function onPointerUp(e: PointerEvent) {
    if (!dragging || !canvasEl) return
    dragging = false
    if (canvasEl.hasPointerCapture(e.pointerId)) {
      canvasEl.releasePointerCapture(e.pointerId)
    }

    if (tool === 'select') {
      moveOrigin = null
      return
    }

    if (tool === 'crop') {
      if (cropDraft && cropDraft.w >= 16 && cropDraft.h >= 16) {
        crop = cropDraft
        status = `Crop set to ${Math.round(crop.w)} × ${Math.round(crop.h)} px`
      }
      cropDraft = null
      return
    }

    if (draft) {
      const valid =
        draft.kind === 'arrow'
          ? Math.hypot(draft.x2 - draft.x1, draft.y2 - draft.y1) >= 6
          : draft.kind === 'rect' || draft.kind === 'ellipse' || draft.kind === 'redact'
            ? draft.w >= 6 && draft.h >= 6
            : draft.kind === 'pen' || draft.kind === 'highlight'
              ? draft.points.length >= 2
              : true
      if (valid) {
        pushHistory()
        items = [...items, draft]
      }
      draft = null
    }
  }

  function doCopy() {
    if (!sourceImg || !loaded || busy) return
    busy = true
    status = 'Copying…'
    const data = exportCompositedPng(sourceImg, items, crop)
    send('copy_png', { data })
  }

  function doSave() {
    if (!sourceImg || !loaded || busy) return
    busy = true
    status = 'Saving to Shelf…'
    const data = exportCompositedPng(sourceImg, items, crop)
    send('save_png', { data })
  }

  function onKeyDown(e: KeyboardEvent) {
    if (textEditor) {
      if (e.key === 'Enter') {
        e.preventDefault()
        commitText()
      } else if (e.key === 'Escape') {
        e.preventDefault()
        textEditor = null
      }
      return
    }
    if (e.ctrlKey && e.key.toLowerCase() === 'z') {
      e.preventDefault()
      if (e.shiftKey) redo()
      else undo()
      return
    }
    if (e.ctrlKey && e.key.toLowerCase() === 'y') {
      e.preventDefault()
      redo()
      return
    }
    if (e.ctrlKey && e.key.toLowerCase() === 'c') {
      e.preventDefault()
      doCopy()
      return
    }
    if (e.ctrlKey && e.key.toLowerCase() === 's') {
      e.preventDefault()
      doSave()
      return
    }
    if (e.key === 'Delete' || e.key === 'Backspace') {
      deleteSelected()
      return
    }
    if (e.key === 'Escape') {
      send('window_close')
      return
    }
    const found = tools.find(t => t.key.toLowerCase() === e.key.toLowerCase())
    if (found) tool = found.id
  }

  function loadImage(payload: InitPayload) {
    title = payload.title || 'Screenshot'
    calm = !!payload.calm
    speed = payload.speed ?? 'Balanced'
    balanced = !!payload.balanced
    focus = !!payload.focus
    contrast = !!payload.contrast
    dither = payload.dither ?? 0
    animateIcons = payload.animateIcons ?? true
    steady = payload.iconMotion === 'Subtle'
    corners = payload.cornerStyle ?? 'Rounded'
    if (payload.accent) apply(payload.accent)
    const img = new Image()
    img.onload = async () => {
      sourceImg = img
      imgWidth = img.naturalWidth
      imgHeight = img.naturalHeight
      items = []
      undoStack = []
      redoStack = []
      selectedId = null
      crop = null
      loaded = true
      await tick()
      if (canvasEl) {
        canvasEl.width = img.naturalWidth
        canvasEl.height = img.naturalHeight
      }
      repaint()
      send('ready')
    }
    img.src = payload.dataUrl
  }

  function seedProofAnnotations() {
    if (!sourceImg) return
    const w = sourceImg.naturalWidth
    const h = sourceImg.naturalHeight
    pushHistory()
    items = [
      {
        id: nextId++,
        kind: 'redact',
        x: Math.round(w * 0.25),
        y: Math.round(h * 0.56),
        w: Math.round(w * 0.14),
        h: Math.round(h * 0.14),
        block: 10,
      },
      {
        id: nextId++,
        kind: 'highlight',
        points: [
          { x: Math.round(w * 0.08), y: Math.round(h * 0.39) },
          { x: Math.round(w * 0.44), y: Math.round(h * 0.39) },
        ],
        color: '#f0b44c',
        width: 5,
      },
      {
        id: nextId++,
        kind: 'rect',
        x: Math.round(w * 0.06),
        y: Math.round(h * 0.31),
        w: Math.round(w * 0.42),
        h: Math.round(h * 0.17),
        color: '#8b7af0',
        width: 3.5,
      },
      {
        id: nextId++,
        kind: 'arrow',
        x1: Math.round(w * 0.58),
        y1: Math.round(h * 0.24),
        x2: Math.round(w * 0.49),
        y2: Math.round(h * 0.36),
        color: '#f05365',
        width: 4,
      },
      {
        id: nextId++,
        kind: 'step',
        x: Math.round(w * 0.06),
        y: Math.round(h * 0.31),
        n: 1,
        color: '#8b7af0',
        radius: 15,
      },
      {
        id: nextId++,
        kind: 'step',
        x: Math.round(w * 0.25),
        y: Math.round(h * 0.56),
        n: 2,
        color: '#f05365',
        radius: 15,
      },
      {
        id: nextId++,
        kind: 'text',
        x: Math.round(w * 0.50),
        y: Math.round(h * 0.11),
        text: 'Verify line & redact ID',
        color: '#8b7af0',
        size: 15,
      },
    ]
    tool = 'arrow'
    color = SWATCHES[0].hex
    status = `${items.length} annotations ready`
  }

  onMount(() => {
    const handle = async (data: EditorIncoming) => {
      if (data.init) {
        loadImage(data.init)
      }
      if (data.saved) {
        busy = false
        if (data.saved.action === 'copy') {
          status = data.saved.ok ? 'Copied annotated PNG' : 'Copy failed'
        } else {
          status = data.saved.ok ? 'Saved to Shelf' : 'Save failed'
        }
      }
      if (data.exercise) {
        document.documentElement.style.pointerEvents = 'none'
        seedProofAnnotations()
        await tick()
        repaint()
        await document.fonts.ready
        if (data.capture) {
          setTimeout(() => {
            send('rendered')
            setTimeout(() => doSave(), 260)
          }, 420)
        } else {
          doSave()
        }
      }
    }
    const bootHost = window as unknown as { __sableBoot?: { take: () => EditorIncoming[] } }
    const boot = bootHost.__sableBoot
    const queued = boot?.take() ?? []
    delete bootHost.__sableBoot
    let chain = Promise.resolve()
    const enqueue = (data: EditorIncoming) => { chain = chain.then(() => handle(data)) }
    const onMessage = (e: MessageEvent<EditorIncoming>) => enqueue(e.data)
    web.addEventListener('message', onMessage)
    for (const data of queued) enqueue(data)
    if (!boot) send('hydrate')
    return () => web.removeEventListener('message', onMessage)
  })
</script>

<svelte:window onkeydown={onKeyDown}/>

<div class="editor" class:still={calm} class:balanced class:focus class:contrast
  class:animated-icons={!calm && animateIcons} class:steady style:--tempo="{tempo[speed]}ms" style:--dots={dither}
  style:--button="{cornerRadius(corners,32)}px" style:--tool="{cornerRadius(corners,40)}px" style:--chip="{cornerRadius(corners,28)}px">
  <header>
    <div class="brand">
      <span class="well"><Icon name="brand" size={24}/></span>
      Sable <span>Editor</span>
      <em class="doc">{title}</em>
      {#if loaded}<span class="dims">{activeDims}</span>{/if}
    </div>
    <div class="drag" role="presentation" onmousedown={e => { if (e.button === 0) send('window_drag') }}></div>
    <div class="actions">
      {#if status}<span class="note" role="status">{status}</span>{/if}
      <button class="ghost" disabled={!loaded || busy} onclick={doCopy} title="Copy Annotated (Ctrl+C)">
        <Icon name="copy" size={14}/>Copy Annotated
      </button>
      <button class="pearl" disabled={!loaded || busy} onclick={doSave} title="Save to Shelf (Ctrl+S)">
        <Icon name="save" size={14}/>Save to Shelf
      </button>
    </div>
    <button class="win" aria-label="Minimize" onclick={() => send('window_minimize')}><Icon name="minimize"/></button>
    <button class="win close" aria-label="Close" onclick={() => send('window_close')}><Icon name="close"/></button>
  </header>

  <div class="bar" role="toolbar" aria-label="Annotation tools">
    <div class="group">
      {#each tools as t}
        <button
          class="tool"
          class:active={tool === t.id}
          aria-pressed={tool === t.id}
          aria-label={t.label}
          title={`${t.label} (${t.key})`}
          onclick={() => (tool = t.id)}
        >
          <span class="well"><Icon name={t.icon} size={15}/></span>
        </button>
      {/each}
    </div>

    <i class="sep" aria-hidden="true"></i>

    <div class="group swatches" role="radiogroup" aria-label="Accent color">
      {#each SWATCHES as s}
        <button
          class="color-dot"
          role="radio"
          aria-checked={color === s.hex}
          aria-label={s.name}
          title={s.name}
          onclick={() => (color = s.hex)}
        >
          <span style:background={s.hex}></span>
        </button>
      {/each}
    </div>

    <i class="sep" aria-hidden="true"></i>

    <div class="group widths" role="radiogroup" aria-label="Stroke width">
      {#each STROKE_WIDTHS as sw}
        <button
          class="chip"
          role="radio"
          aria-checked={strokeWidth === sw.px}
          onclick={() => (strokeWidth = sw.px)}
        >{sw.label}</button>
      {/each}
    </div>

    <i class="sep" aria-hidden="true"></i>

    <div class="group">
      <button class="chip" disabled={!canUndo} onclick={undo} title="Undo (Ctrl+Z)">
        <Icon name="undo" size={14}/>
      </button>
      <button class="chip" disabled={!canRedo} onclick={redo} title="Redo (Ctrl+Y)">
        <Icon name="redo" size={14}/>
      </button>
      {#if selectedId !== null}
        <button class="chip danger" onclick={deleteSelected} title="Delete selected">
          <Icon name="trash" size={14}/>
        </button>
      {/if}
      {#if crop}
        <button class="chip" onclick={() => { crop = null; status = 'Crop cleared' }} title="Reset crop">
          Reset Crop
        </button>
      {/if}
    </div>
  </div>

  <main class="stage">
    <div class="frame" class:ready={loaded}>
      <canvas
        bind:this={canvasEl}
        onpointerdown={onPointerDown}
        onpointermove={onPointerMove}
        onpointerup={onPointerUp}
        style:cursor={tool === 'select' ? 'default' : tool === 'text' ? 'text' : 'crosshair'}
      ></canvas>
      {#if textEditor && canvasEl}
        <div
          class="callout-input"
          style:left={`${(textEditor.x / Math.max(1, canvasEl.width)) * 100}%`}
          style:top={`${(textEditor.y / Math.max(1, canvasEl.height)) * 100}%`}
        >
          <input
            bind:this={textInput}
            type="text"
            placeholder="Callout text…"
            bind:value={textEditor.value}
            onblur={commitText}
          />
        </div>
      {/if}
      {#if !loaded}
        <div class="loading">Loading screenshot…</div>
      {/if}
    </div>
  </main>

  <footer>
    <span class="now">Tool: <strong>{active?.label}</strong>{#if active}<kbd>{active.key}</kbd>{/if}</span>
    <span class="count">{items.length} annotation{items.length === 1 ? '' : 's'}</span>
    <span class="hint">
      <span><kbd>Ctrl</kbd><kbd>Z</kbd>undo</span>
      <span><kbd>Ctrl</kbd><kbd>C</kbd>copy</span>
      <span><kbd>Ctrl</kbd><kbd>S</kbd>save</span>
      <span><kbd>Esc</kbd>close</span>
    </span>
  </footer>
</div>

<style>
  .editor {
    display: grid;
    grid-template-rows: 52px 54px minmax(0, 1fr) 34px;
    height: 100vh;
    background: var(--bg-canvas);
    color: var(--text);
    overflow: hidden;
  }
  header {
    display: flex;
    align-items: center;
    position: relative;
    border-bottom: 1px solid var(--border);
    background: linear-gradient(180deg, #101010, #090909);
    padding-left: 16px;
  }
  .brand {
    position: relative;
    z-index: 2;
    pointer-events: none;
    display: flex;
    align-items: center;
    gap: 9px;
    margin: 0;
    font-weight: 650;
    font-size: 14.5px;
    letter-spacing: -.02em;
  }
  .brand > span:nth-of-type(2) {
    font-weight: 450;
    color: var(--text-2);
    margin-left: -4px;
  }
  .doc {
    font-style: normal;
    font-size: 12.5px;
    font-weight: 450;
    color: var(--text-3);
    padding-left: 10px;
    border-left: 1px solid var(--border);
    max-width: 240px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .dims {
    font: 500 11px var(--face-mono);
    color: var(--text-3);
    background: var(--bg-surface);
    border: 1px solid var(--border);
    border-radius: 5px;
    padding: 2px 7px;
  }
  .drag { position: absolute; inset: 0; z-index: 1; }
  .actions {
    position: relative;
    z-index: 2;
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 8px;
    padding-right: 10px;
  }
  .note {
    font-size: 12px;
    color: var(--live-2);
    padding-right: 6px;
  }
  .ghost {
    height: 32px;
    padding: 0 12px;
    font-size: 12.5px;
    font-weight: 520;
    color: var(--text);
    background: var(--sheen) var(--bg-raised);
    border: 1px solid var(--border-control);
    border-radius: var(--button);
    box-shadow: var(--bevel-top);
  }
  .ghost:hover:not(:disabled) {
    background: var(--bg-pressed);
    border-color: var(--border-strong);
  }
  .pearl {
    height: 32px;
    padding: 0 14px;
    font-size: 12.5px;
    font-weight: 620;
    color: var(--text-inv);
    background: linear-gradient(180deg, #ffffff, #dcdce2);
    border: 1px solid #ffffff;
    border-radius: var(--button);
    box-shadow: var(--lip-pearl);
  }
  .pearl:hover:not(:disabled) {
    background: #ffffff;
    color: var(--text-inv);
  }
  .pearl:active:not(:disabled) {
    background: var(--primary-bg-active);
    border-color: var(--primary-bg-active);
  }
  .win {
    position: relative;
    z-index: 2;
    width: 44px;
    height: 100%;
    border-radius: 0;
    color: var(--text-2);
  }
  .win.close:hover:not(:disabled) { background: #b1293d; color: #fff; }

  /* The tool row: three groups on one cadence, a faded hairline between each. */
  .bar {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 14px;
    padding: 0 14px;
    background: var(--bg-rail);
    border-bottom: 1px solid var(--border);
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.025);
  }
  .group {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .sep {
    width: 1px;
    height: 24px;
    background: linear-gradient(transparent, var(--border-control) 26%, var(--border-control) 74%, transparent);
  }
  .tool {
    padding: 4px;
    border-radius: var(--tool);
    border: 1px solid transparent;
  }
  /* A tool's well is lit from behind when it is the one in hand: the live tint fades up over
     the neutral tile and light pools on the bar under it. */
  .tool .well {
    position: relative;
    width: 30px;
    height: 30px;
    border-radius: var(--button);
    transition:
      color var(--dur-std),
      box-shadow var(--dur-panel) var(--ease-out),
      transform var(--dur-std) var(--ease-out);
  }
  .tool .well::before {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background:
      radial-gradient(62% 58% at 50% 52%, rgb(var(--live-rgb) / 0.17), transparent 74%),
      linear-gradient(180deg, rgb(var(--live-rgb) / 0.2), rgb(16 16 16 / 0.9)),
      #0c0c0f;
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.3), inset 0 0 0 1px rgb(var(--live-rgb) / 0.38);
    opacity: 0;
    transition: opacity var(--dur-panel) var(--ease-out);
  }
  .tool .well :global(svg) {
    position: relative;
    transition: filter var(--dur-panel) var(--ease-out);
  }
  .animated-icons:not(.balanced) .tool:hover:not(.active) .well {
    color: #fff;
    transform: translateY(-1px);
  }
  .tool.active {
    background: var(--live-wash);
    border-color: var(--live-border);
  }
  .tool.active .well {
    color: #fff;
    box-shadow:
      inset 0 1px 0 rgb(255 255 255 / 0.26),
      inset 0 0 0 1px rgb(var(--live-rgb) / 0.2),
      inset 0 -1px 0 rgb(0 0 0 / 0.5),
      0 1px 1.5px rgb(0 0 0 / 0.6),
      0 8px 18px -7px rgb(var(--live-rgb) / 0.33);
  }
  .tool.active .well::before {
    opacity: 1;
  }
  .tool.active .well :global(svg) {
    filter: drop-shadow(0 0 3px rgb(var(--live-2-rgb) / 0.65));
  }
  .editor.focus .tool .well,.editor.focus .tool.active .well {background:none;box-shadow:none}
  .editor.focus .tool .well::before {display:none}
  .editor.focus .tool.active {background:var(--rail-row-active);border-color:var(--border-strong)}
  .editor.focus .tool.active .well :global(svg) {filter:none;color:var(--live-2)}
  .editor.contrast {--border:#ffffff66;--text-2:#ddd;--live-border:#ffffffa3}
  .editor.contrast .tool.active {outline:2px solid var(--text);outline-offset:-2px}
  .editor .tool.active .well::after {
    content:"";position:absolute;inset:0;border-radius:inherit;pointer-events:none;
    background:radial-gradient(circle,var(--live-2) .85px,transparent 1.15px) center / 4px 4px;
    mask-image:radial-gradient(circle,transparent 34%,black 84%);opacity:var(--dots)
  }
  .animated-icons:not(.balanced,.focus) .tool.active .well :global(svg) {
    animation:pick-tool var(--tempo) var(--ease-out)
  }
  @keyframes pick-tool {from {transform:translateY(2px) scale(.88)} 55% {transform:translateY(-1px) scale(1.08)}}
  @media(max-width:1120px) {
    .bar {justify-content:safe center;overflow-x:auto;scrollbar-width:thin;gap:8px}
    .bar .group,.sep {flex:none}
  }
  .swatches {
    gap: 2px;
  }
  .color-dot {
    width: 26px;
    height: 26px;
    margin: 0;
    border-radius: 50%;
    border: 1.5px solid transparent;
    padding: 0;
  }
  .color-dot span {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    box-shadow:
      inset 0 1px 0 rgb(255 255 255 / 0.4),
      inset 0 -1px 0 rgb(0 0 0 / 0.22),
      0 1px 2px rgb(0 0 0 / 0.5);
    transition: transform var(--dur-panel) var(--ease-tactile);
  }
  .color-dot:hover:not([aria-checked=true]) span {
    transform: scale(1.14);
  }
  .color-dot[aria-checked=true] {
    border-color: rgb(255 255 255 / 0.92);
    background: rgb(255 255 255 / 0.08);
  }
  .color-dot[aria-checked=true] span {
    transform: scale(1.07);
  }
  .chip {
    height: 28px;
    min-width: 28px;
    padding: 0 8px;
    font: 560 11.5px var(--face-mono);
    color: var(--text-2);
    background: var(--bg-surface);
    border: 1px solid var(--border);
    border-radius: var(--chip);
    box-shadow: var(--bevel-top);
  }
  .chip[aria-checked=true] {
    color: var(--text);
    border-color: var(--live-border);
    background: var(--live-wash);
    box-shadow: inset 0 1px 0 rgb(var(--live-2-rgb) / 0.2);
  }
  .chip.danger { color: var(--danger); }

  /* The stage: a matted bench under one top light, and the picture standing a little off it. */
  .stage {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 22px;
    background:
      radial-gradient(90% 70% at 50% 0%, rgb(255 255 255 / 0.023), transparent 62%),
      var(--bg-canvas);
    overflow: hidden;
  }
  .stage::before {
    content: "";
    position: absolute;
    inset: 10px;
    border-radius: 14px;
    border: 1px solid var(--border-subtle);
    background: linear-gradient(180deg, rgb(255 255 255 / 0.02), transparent 32%);
    pointer-events: none;
  }
  .frame {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    max-width: 100%;
    max-height: 100%;
    border-radius: 10px;
    box-shadow:
      0 0 0 1px rgb(255 255 255 / 0.14),
      0 0 0 2px rgb(0 0 0 / 0.6),
      0 2px 5px rgb(0 0 0 / 0.55),
      0 26px 60px -18px rgb(0 0 0 / 0.9);
    overflow: hidden;
    background: var(--bg-well);
  }
  /* The picture seats itself once when it arrives. */
  .frame.ready {
    animation: seat 300ms var(--ease-out);
  }
  @keyframes seat {
    from {
      transform: translateY(6px) scale(0.988);
      box-shadow:
        0 0 0 1px rgb(255 255 255 / 0.14),
        0 0 0 2px rgb(0 0 0 / 0.6),
        0 1px 2px rgb(0 0 0 / 0.55),
        0 8px 20px -12px rgb(0 0 0 / 0.9);
    }
  }
  canvas {
    display: block;
    max-width: calc(100vw - 64px);
    max-height: calc(100vh - 186px);
    width: auto;
    height: auto;
    touch-action: none;
  }
  .callout-input {
    position: absolute;
    z-index: 4;
  }
  .callout-input input {
    min-width: 180px;
    height: 32px;
    padding: 0 10px;
    font-size: 13px;
    color: #f4f4f6;
    background: rgba(9, 9, 9, 0.94);
    border: 1.5px solid var(--live);
    border-radius: var(--button);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.7);
    user-select: text;
    outline: none;
    caret-color: var(--live-2);
  }
  .loading {
    padding: 48px 64px;
    color: var(--text-3);
    font-size: 13px;
  }

  /* The key bar: what is in hand on the left, each shortcut as caps then its word on the right. */
  footer {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 0 14px 0 16px;
    font-size: 11.5px;
    color: var(--text-3);
    background: var(--bg-overlay);
    border-top: 1px solid var(--border);
  }
  footer strong { color: var(--text); font-weight: 560; }
  footer .now { display: flex; align-items: center; gap: 6px; }
  footer .count { padding-left: 14px; border-left: 1px solid var(--border); }
  footer .hint { margin-left: auto; display: flex; align-items: center; gap: 16px; }
  footer .hint span { display: flex; align-items: center; gap: 3px; }
  footer .hint kbd:last-of-type { margin-right: 3px; }
  footer kbd {
    display: inline-grid;
    place-items: center;
    min-width: 18px;
    height: 18px;
    padding: 0 5px;
    font-size: 10.5px;
    line-height: 1;
    color: var(--text-2);
    border-radius: 4px;
  }
</style>
