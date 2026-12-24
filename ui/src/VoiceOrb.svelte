<script lang="ts" module>
  let uid = 0
  const tau = 2 * Math.PI
  function smooth(a: number, b: number, x: number) {
    const u = Math.max(0, Math.min(1, (x - a) / (b - a)))
    return u * u * (3 - 2 * u)
  }
</script>

<script lang="ts">
  import { untrack } from 'svelte'
  import { restOf } from './rest'
  let { tempo = 1, size = 24, state: mode = 'idle', animate = false, light = false, level = .6 }: {
    size?: number
    state?: 'idle' | 'listening' | 'thinking' | 'speaking' | 'searching'
    tempo?: number
    animate?: boolean
    light?: boolean
    level?: number
  } = $props()

  const rest = restOf()
  const id = `marten${uid++}-`
  const small = $derived(size <= 26)
  const width = $derived(Math.max(2.4, Math.min(8, 144 / size)))
  const search = $derived(mode === 'searching')
  let t = $state(0), turn = $state(0)
  type Mood = typeof mode
  // From one mood to the next, as the native face goes: it gives way softly, with a blink halfway.
  // While a mood holds the eyes stay open.
  let from = $state<Mood>(untrack(() => mode)), to = $state<Mood>(untrack(() => mode)), gone = $state(1)
  $effect(() => {
    if (mode === untrack(() => to)) return
    from = untrack(() => to)
    to = mode
    gone = untrack(() => animate && !rest.on) ? 0 : 1
  })
  // The native turn takes 520 ms. Reverse from the current angle if the
  // user changes the stage again. Headers and hidden previews have no clock.
  $effect(() => {
    const target = search ? 1 : 0
    // At rest it keeps the pose it was in.
    if (animate && rest.on) { gone = 1; return }
    if (!animate) {
      t = small ? 0 : .7
      turn = target
      gone = 1
      return
    }
    let last = performance.now(), raf = 0
    function tick(now: number) {
      const dt = Math.min((now - last) / 1000, .05)
      last = now
      t += dt * tempo
      if (gone < 1) gone = Math.min(1, gone + dt / .28)
      turn = Math.min(1, Math.max(0, turn + (target ? dt : -dt) / .52))
      raf = requestAnimationFrame(tick)
    }
    raf = requestAnimationFrame(tick)
    return () => cancelAnimationFrame(raf)
  })
  const weigh = (mood: Mood) => smooth(0, 1, (to === mood ? gone : 0) + (from === mood ? 1 - gone : 0))
  const listen = $derived(weigh('listening'))
  const think = $derived(weigh('thinking'))
  const energy = $derived(animate ? level * (.72 + .23 * Math.sin(t * 6) + .1 * Math.sin(t * 13)) : .6)
  const voice = $derived(energy * weigh('speaking'))
  const pulse = $derived(Math.sin(Math.PI * turn))
  const breath = $derived(Math.sin(t * tau / 3.2))
  const lift = $derived(-.43 * breath - (.29 + .48 * energy) * listen - .64 * voice)
  const scale = $derived(.985 + .014 * breath + .034 * voice)
  const gather = $derived(.04 * Math.sin(Math.PI * Math.min(1, turn / .16)))
  const sx = $derived(scale * (1 + gather) * (1 - .95 * smooth(.16, .52, turn)))
  const coat = $derived((1 - .28 * smooth(.16, .42, turn)) * (1 - smooth(.42, .52, turn)))
  const globe = $derived(smooth(.44, .6, turn))
  const unfold = $derived(.05 + .97 * smooth(.44, .84, turn) - .02 * smooth(.84, 1, turn))
  const head = $derived(`rotate(${(7 + 5 * energy + 2 * breath) * listen + 5 * think * Math.sin(t * tau / 2.4) - 4 * pulse} 74 112) translate(0 ${4.5 * voice + 6 * pulse})`)
  const ear = $derived(`translate(${112 + 3 * listen} ${44 - 10 * listen}) scale(-1 1) rotate(${-9 - listen * (20 + 7 * breath + 6 * energy) - 6 * think})`)
  const tail = $derived(`rotate(${4.2 * breath * (1 - .5 * think) + 10 * voice + 7 * listen * energy - 8 * pulse} 117 155)`)
  const eyes = $derived((1 - .76 * smooth(.45, .94, 4 * gone * (1 - gone))) * (1 + .1 * listen - .21 * think))
  const spark = $derived(t * tau / 2.8)
  const orbit = $derived(`rotate(-20 16 16) translate(${14.4 * Math.cos(spark)} ${4.4 * Math.sin(spark)})`)
</script>

<svg width={size} height={size} viewBox="0 0 32 32" aria-hidden="true" stroke-linejoin="round">
  <defs>
    <linearGradient id="{id}rim" x1="0" y1="0" x2=".77" y2="1">
      <stop stop-color="#faf6ff"/><stop offset=".14" stop-color="#e0f9ff"/><stop offset=".28" stop-color="var(--cool)"/><stop offset=".45" stop-color="var(--deep)"/><stop offset=".64" stop-color="var(--live)"/><stop offset=".82" stop-color="var(--warm)"/><stop offset="1" stop-color="#fff0d8"/>
    </linearGradient>
    <linearGradient id="{id}pearl" x2=".32" y2="1">
      <stop stop-color="#fff"/><stop offset=".34" stop-color="#fffaf3"/><stop offset=".78" stop-color="var(--pale)"/><stop offset="1" stop-color="var(--lit)"/>
    </linearGradient>
    <linearGradient id="{id}silk" x1=".1" y1=".94" x2=".84" y2=".09">
      <stop stop-color="var(--deep)"/><stop offset=".36" stop-color="var(--live)"/><stop offset=".68" stop-color="var(--lit)"/><stop offset=".92" stop-color="var(--pale)"/><stop offset="1" stop-color="#fff9ef"/>
    </linearGradient>
    <linearGradient id="{id}gleam" x1="0" x2=".94" y1="0" y2=".45">
      <stop stop-color="#e4f8ff" stop-opacity="0"/><stop offset=".29" stop-color="var(--pale)" stop-opacity=".85"/><stop offset=".48" stop-color="white"/><stop offset=".78" stop-color="#fff1da" stop-opacity=".76"/><stop offset="1" stop-color="#ffe8da" stop-opacity="0"/>
    </linearGradient>
    <radialGradient id="{id}halo"><stop stop-color="var(--live)" stop-opacity=".68"/><stop offset=".48" stop-color="var(--live)" stop-opacity=".32"/><stop offset="1" stop-color="var(--live)" stop-opacity="0"/></radialGradient>
    <radialGradient id="{id}enamel" cx=".36" cy=".19" r=".79">
      <stop stop-color="#595d78"/><stop offset=".25" stop-color="#303349"/><stop offset=".57" stop-color="#131421"/><stop offset=".79" stop-color="#080812"/><stop offset=".93" stop-color="var(--shade)"/><stop offset="1" stop-color="var(--deep)"/>
    </radialGradient>
    <radialGradient id="{id}matte" cx=".32" cy=".08" r=".88">
      <stop stop-color="#666979"/><stop offset=".31" stop-color="#353847"/><stop offset=".59" stop-color="#1c1e28"/><stop offset=".9" stop-color="#0b0b13"/><stop offset="1" stop-color="#22222d"/>
    </radialGradient>
    <linearGradient id="{id}aBrow" x1=".35" y1="0" x2=".48" y2=".94">
      <stop stop-color="white" stop-opacity=".83"/><stop offset=".34" stop-color="#e3f0ff" stop-opacity=".27"/><stop offset="1" stop-color="var(--cool)" stop-opacity="0"/>
    </linearGradient>
    <linearGradient id="{id}bFur" x1=".3" y1=".02" x2=".63" y2="1">
      <stop stop-color="#858698"/><stop offset=".19" stop-color="#474958"/><stop offset=".39" stop-color="#2b2a37"/><stop offset=".76" stop-color="#14131e"/><stop offset=".94" stop-color="#0b0a13"/><stop offset="1" stop-color="var(--shade)"/>
    </linearGradient>
    <linearGradient id="{id}bTailCoat" x1=".23" y1=".16" x2=".74" y2=".93">
      <stop stop-color="#fffaf2"/><stop offset=".18" stop-color="var(--pale)"/><stop offset=".36" stop-color="var(--live)"/><stop offset=".52" stop-color="var(--deep)"/><stop offset=".73" stop-color="var(--shade)"/><stop offset=".9" stop-color="#15131f"/><stop offset="1" stop-color="#36384c"/>
    </linearGradient>
    <linearGradient id="{id}bTip" x1=".9" y1="0" x2=".12" y2="1">
      <stop stop-color="#fff7e5"/><stop offset=".22" stop-color="var(--warm)"/><stop offset=".48" stop-color="var(--live)"/><stop offset=".82" stop-color="var(--shade)"/><stop offset="1" stop-color="#151526"/>
    </linearGradient>
    <linearGradient id="{id}bBib" x1=".38" y1="0" x2=".75" y2=".98">
      <stop stop-color="#b3b0be"/><stop offset=".32" stop-color="#fff9e9"/><stop offset=".62" stop-color="var(--pale)"/><stop offset=".87" stop-color="var(--lit)"/><stop offset="1" stop-color="var(--deep)"/>
    </linearGradient>
    <radialGradient id="{id}bEar" cx=".54" cy=".65" r=".68">
      <stop stop-color="#0b0b12"/><stop offset=".48" stop-color="#1b1b25"/><stop offset=".72" stop-color="#535263"/><stop offset=".86" stop-color="#a0a0b2"/><stop offset="1" stop-color="#efebf2"/>
    </radialGradient>
    <radialGradient id="{id}bMask" cx=".43" cy=".47" r=".64">
      <stop stop-color="#191824"/><stop offset=".75" stop-color="#090913"/><stop offset="1" stop-color="#211e2d"/>
    </radialGradient>
    <radialGradient id="{id}eye" cx=".37" cy=".27" r=".82">
      <stop stop-color="#fffaf3"/><stop offset=".46" stop-color="var(--pale)"/><stop offset=".87" stop-color="var(--lit)"/><stop offset="1" stop-color="var(--live)"/>
    </radialGradient>
    <linearGradient id="{id}pass" gradientUnits="userSpaceOnUse" x1="0" x2="54" y1="60" y2="81" gradientTransform="translate({-52 + 235 * ((t / 2.8) % 1)} 0)">
      <stop stop-color="var(--pale)" stop-opacity="0"/><stop offset=".45" stop-color="#fff6e6" stop-opacity=".38"/><stop offset="1" stop-color="var(--lit)" stop-opacity="0"/>
    </linearGradient>
    <path id="{id}tail" d="M44 145C59 184 116 192 155 169C202 141 191 82 170 47C171 73 158 83 146 95C132 110 136 131 116 144C96 157 62 153 44 145Z"/>
    <path id="{id}bust" d="M48 93C28 123 34 153 58 166Q83 181 115 161C140 147 144 121 116 96Z"/>
    <path id="{id}lobe" d="M-12 19C-22 10-23-6-13-16C-3-26 15-22 21-3L14 13Z"/>
    <path id="{id}hood" d="M18 89C18 65 33 36 61 31C84 26 108 34 120 50C131 64 135 80 132 95C128 112 95 135 73 135C53 135 22 113 18 89Z"/>
    <g id="{id}ear">
      <use href="#{id}lobe" fill="url(#{id}bEar)" stroke="url(#{id}rim)" stroke-width={width}/>
      <path d="M-11 10Q-18-7-6-12Q5-16 12-3Z" fill="var(--shade)"/>
      <path d="M-12 8Q-15-7-6-10T10-4C2-9-5 4-12 8Z" fill="url(#{id}silk)" opacity=".87"/>
    </g>
  </defs>
  <circle cx="16" cy="16" r="16" fill="url(#{id}halo)" opacity={.25 + pulse * .55}/>
  {#if turn > 0 && turn < 1}
    <circle cx="16" cy="16" r={11.2 + 4.2 * turn} fill="none" stroke="var(--pale)" opacity={.78 * pulse * pulse} stroke-width=".7"/>
  {/if}
  {#if coat > 0}
    <!-- The same 200-unit plate as render/src/avatar/marten.rs. -->
    <g opacity={coat} transform="rotate({-4.5 * smooth(.1, .52, turn)} 16 16) translate(16 {16 + lift}) scale({.16 * sx} {.16 * scale * (1 - 1.5 * gather)}) translate(-100 -100)">
      {#if light}
        <g fill="none" stroke="#110f1a" stroke-width={width + Math.max(3, 400 / size)} opacity=".94">
          <use href="#{id}tail" transform={tail}/><use href="#{id}bust"/>
          <g transform={head}>
            <use href="#{id}lobe" transform="translate(37 45) rotate(-9)"/>
            <use href="#{id}lobe" transform={ear}/><use href="#{id}hood"/>
          </g>
        </g>
      {/if}
      <g transform={tail}>
        <use href="#{id}tail" fill="url(#{id}bTailCoat)" stroke="url(#{id}rim)" stroke-width={width}/>
        <path d="M170 47C166 88 125 92 137 133C143 112 165 116 181 85Q177 61 170 47" fill="url(#{id}silk)"/>
        <path d="M170 47C188 107 146 113 135 141C161 128 178 131 187 108C187 84 179 61 170 47" fill="url(#{id}bTip)"/>
        <path d="M171 51C182 96 151 108 139 123C147 104 174 95 171 51" fill="url(#{id}pearl)" opacity=".88"/>
        {#if !small}
          <path d="M185 90C187 156 125 177 70 166C119 190 194 163 185 90" fill="url(#{id}bTip)" opacity=".84"/>
          <path d="M181 126C166 164 134 177 97 178Q164 178 181 126Z" fill="url(#{id}gleam)"/>
        {/if}
        <ellipse cx="169" cy="83" rx="25" ry="35" fill="url(#{id}halo)" opacity={.11 + listen * (.1 + .42 * energy) + .72 * voice}/>
      </g>
      <use href="#{id}bust" fill="url(#{id}enamel)" stroke="url(#{id}rim)" stroke-width={width}/>
      <path d="M43 105C44 145 58 159 97 168C79 140 121 137 122 99Z" fill="url(#{id}bBib)"/>
      {#if !small}<path d="M43 115C50 143 71 148 85 151C57 147 47 135 43 115Z" fill="white" opacity=".7"/>{/if}
      <g transform={head}>
        <use href="#{id}ear" transform="translate(37 45) rotate(-9)"/><use href="#{id}ear" transform={ear}/>
        <use href="#{id}hood" fill="url(#{id}bFur)" stroke="url(#{id}rim)" stroke-width={width}/>
        {#if think}<use href="#{id}hood" fill="url(#{id}pass)"/>{/if}
        <path d="M21 86C33 48 54 43 67 43C52 42 46 42 33 54C54 23 107 26 122 57C98 33 65 39 57 63Q35 59 21 86Z" fill="url(#{id}aBrow)" opacity=".36"/>
        <path d="M19 89C28 105 45 109 57 103C68 96 79 97 91 105C104 111 126 100 133 87C131 108 100 136 73 136C55 135 20 113 19 89Z" fill="url(#{id}pearl)"/>
        <path d="M22 80C23 66 40 59 51 63C60 66 68 75 73 75C79 75 88 64 99 63C119 61 129 73 128 86C124 102 107 109 91 102C78 96 71 95 58 101C40 108 19 98 22 80Z" fill="url(#{id}bMask)" opacity=".7"/>
        {#if !small}
          <path d="M25 73Q40 46 69 71C50 59 34 61 25 73ZM79 70Q102 49 121 67C108 59 96 60 79 70Z" fill="url(#{id}gleam)" opacity=".37"/>
          <path d="M47 38Q69 26 94 35Q64 31 47 38" fill="url(#{id}gleam)"/>
        {/if}
        <path d="M52 106Q73 89 94 107C103 117 89 130 73 130C53 129 44 114 52 106Z" fill="url(#{id}pearl)"/>
        <path d="M64 108C63 103 83 103 82 108C81 113 75 116 73 116C70 116 64 112 64 108Z" fill="#15131d"/>
        {#if !small}<ellipse cx="71" cy="107.4" rx="3.4" ry="1.1" fill="#a7a4af"/>{/if}
        {#each [48, 98] as x}
          <g transform="translate({x + (73 - x) * .09 * think + 2 * listen} {84 - 4 * think - 1.6 * listen}) scale(1 {eyes})">
            <ellipse rx="17" ry="16" fill="url(#{id}halo)" opacity={.53 + .45 * voice}/>
            <ellipse rx={small ? 10 : 7.8} ry={small ? 12 : 10} fill="url(#{id}eye)"/>
            <circle r={3.1 + voice} cx="-1.9" cy="-3.3" fill="white"/>
          </g>
        {/each}
      </g>
      <path d="M39 139C66 171 111 165 135 140C149 126 160 106 184 100C159 113 168 149 137 169C95 196 50 178 39 139Z" fill="url(#{id}matte)"/>
      <path d="M43 146C87 184 135 149 153 126C166 110 179 105 184 100C144 124 163 149 128 168C111 177 64 181 43 146Z" fill="url(#{id}bTip)"/>
      <path d="M42 145C78 176 119 163 143 132C123 165 74 184 42 145" fill="url(#{id}gleam)"/>
    </g>
  {/if}
  {#if globe > 0}
    <g opacity={globe} transform="rotate({4.5 * (1 - smooth(.44, .9, turn))} 16 16) translate(16 16) scale({unfold} {.9 + .1 * smooth(.44, .84, turn)}) translate(-16 -16)">
      <defs>
        <radialGradient id="{id}gb" cx="34%" cy="28%" r="78%">
          <stop offset="0" stop-color="#444456" />
          <stop offset="0.38" stop-color="#22222f" />
          <stop offset="0.76" stop-color="#0e0e15" />
          <stop offset="1" stop-color="#060609" />
        </radialGradient>
        <radialGradient id="{id}gd" cx="68%" cy="78%" r="62%">
          <stop offset="0" style:stop-color="var(--live, #8b7af0)" stop-opacity="0.54" />
          <stop offset="0.56" style:stop-color="var(--live-deep, #5e4cc7)" stop-opacity="0.18" />
          <stop offset="1" style:stop-color="var(--live-deep, #5e4cc7)" stop-opacity="0" />
        </radialGradient>
        <radialGradient id="{id}gf" cx="50%" cy="50%" r="50%">
          <stop offset="0.68" stop-color="#ffffff" stop-opacity="0" />
          <stop offset="0.9" style:stop-color="var(--live-2, #b4a7ff)" stop-opacity="0.28" />
          <stop offset="1" style:stop-color="var(--live-pale, #ddd6ff)" stop-opacity="0.48" />
        </radialGradient>
        <radialGradient id="{id}gs" cx="50%" cy="50%" r="50%">
          <stop offset="0" stop-color="#ffffff" stop-opacity="0.72" />
          <stop offset="0.55" stop-color="#ffffff" stop-opacity="0.2" />
          <stop offset="1" stop-color="#ffffff" stop-opacity="0" />
        </radialGradient>
        <linearGradient id="{id}gr" x1="0.15" y1="0.08" x2="0.85" y2="0.95">
          <stop offset="0" stop-color="#ffffff" stop-opacity="0.95" />
          <stop offset="0.42" style:stop-color="var(--live-pale, #ddd6ff)" stop-opacity="0.6" />
          <stop offset="0.78" style:stop-color="var(--live-2, #b4a7ff)" stop-opacity="0.34" />
          <stop offset="1" stop-color="#ffffff" stop-opacity="0.52" />
        </linearGradient>
        <linearGradient id="{id}gc" x1="0" y1="1" x2="1" y2="0">
          <stop offset="0" stop-color="#ffffff" stop-opacity="0" />
          <stop offset="0.55" stop-color="#fffaf0" stop-opacity="0.95" />
          <stop offset="1" stop-color="#ffffff" stop-opacity="0" />
        </linearGradient>
        <linearGradient id="{id}gm" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stop-color="#ffffff" stop-opacity="1" />
          <stop offset="0.52" stop-color="#f4f4f6" stop-opacity="0.92" />
          <stop offset="1" style:stop-color="var(--live-pale, #ddd6ff)" stop-opacity="0.76" />
        </linearGradient>
        <linearGradient id="{id}go" x1="0" y1="0" x2="1" y2="0">
          <stop offset="0" style:stop-color="var(--live-2, #b4a7ff)" stop-opacity="0.36" />
          <stop offset="0.34" style:stop-color="var(--live-pale, #ddd6ff)" stop-opacity="0.86" />
          <stop offset="0.56" stop-color="#fff8ec" stop-opacity="1" />
          <stop offset="1" style:stop-color="var(--live-2, #b4a7ff)" stop-opacity="0.34" />
        </linearGradient>
        <radialGradient id="{id}gh" cx="50%" cy="50%" r="50%">
          <stop offset="0" style:stop-color="var(--live-2, #b4a7ff)" stop-opacity="0.66" />
          <stop offset="0.45" style:stop-color="var(--live, #8b7af0)" stop-opacity="0.22" />
          <stop offset="1" style:stop-color="var(--live, #8b7af0)" stop-opacity="0" />
        </radialGradient>
        <clipPath id="{id}gk"><circle cx="16" cy="16" r="10.4" /></clipPath>
        <g id="{id}spark">
          <circle cx="16" cy="16" r="3.0" fill="url(#{id}gh)" />
          <circle cx="16" cy="16" r="1.65" style:fill="var(--live-pale, #ddd6ff)" fill-opacity="0.58" />
          <circle cx="16" cy="16" r="1.05" fill="#fff8ec" />
          <circle cx="16" cy="16" r="0.5" fill="#ffffff" />
        </g>
      </defs>
      <path d="M1.6 16A14.4 4.4 0 0 1 30.4 16" transform="rotate(-20 16 16)" fill="none" stroke="white" stroke-width=".7" opacity=".24"/>
      {#if Math.sin(spark) <= 0}<use href="#{id}spark" transform={orbit} opacity=".42"/>{/if}
      <circle cx="16" cy="16" r="10.4" fill="url(#{id}gb)"/>
      <circle cx="16" cy="16" r="10.4" fill="url(#{id}gd)"/>
      <g clip-path="url(#{id}gk)" fill="none" stroke-linecap="round">
        <path d="M5.6 16A10.4 2.1 0 0 0 26.4 16" stroke="white" opacity=".44" stroke-width=".72"/>
        <path d="M7.48 10.03A8.52 1.7 0 0 0 24.52 10.03M7.48 21.97A8.52 1.7 0 0 0 24.52 21.97" stroke="white" opacity=".28" stroke-width=".6"/>
        {#each [0, 1, 2] as i}
          {@const lon = (t * .92 + i * Math.PI / 3) % Math.PI - Math.PI / 2}
          {@const rx = 10.4 * Math.sin(lon)}
          <path d="M16 5.6A{Math.abs(rx)} 10.4 0 0 {rx > 0 ? 1 : 0} 16 26.4" stroke="url(#{id}gm)" stroke-width=".9" opacity={Math.cos(lon) ** .8}/>
        {/each}
      </g>
      <circle cx="16" cy="16" r="10.4" fill="url(#{id}gf)" stroke="url(#{id}gr)" stroke-width=".85"/>
      <ellipse cx="12.3" cy="11.1" rx="4.7" ry="2.6" fill="url(#{id}gs)" transform="rotate(-32 12.3 11.1)"/>
      <path d="M6.73 13.52A9.6 9.6 0 0 1 11.94 7.3" fill="none" stroke="url(#{id}gc)" stroke-width=".68"/>
      <path d="M1.6 16A14.4 4.4 0 0 0 30.4 16" transform="rotate(-20 16 16)" fill="none" stroke="url(#{id}go)" stroke-width="1.05"/>
      {#if Math.sin(spark) > 0}<use href="#{id}spark" transform={orbit}/>{/if}
    </g>
  {/if}
</svg>

<style>
  svg {
    display:block;
    forced-color-adjust:none;
    --deep:color-mix(in srgb,var(--live),#120928 31%);
    --shade:color-mix(in srgb,var(--live),#090817 76%);
    --lit:color-mix(in srgb,var(--live),white 39%);
    --pale:color-mix(in srgb,var(--live),#fffaf5 77%);
    --cool:color-mix(in srgb,var(--live),#95efff 77%);
    --warm:color-mix(in srgb,var(--live),#ffb998 72%);
  }
</style>
