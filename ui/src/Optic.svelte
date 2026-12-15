<script lang="ts" module>
  // Static artwork only. No settings, file names or bridge values enter the markup.
  const sun = `<g data-part="sun">${Array.from({length:8}, (_, i) =>
    `<path d="M50 2L55 13 50 20 45 13Z" transform="rotate(${45*i} 50 50)" fill="url(#cut-solar)" stroke="#ffe8ad" stroke-width="1.2"/>`).join('')}</g>
    <circle cx="50" cy="50" r="24" fill="url(#cut-solar)" stroke="#ffefbe" stroke-width="3"/>
    <path d="M30 46C33 30 51 24 64 36C47 33 44 47 30 46Z" fill="url(#cut-shade)"/>
    <ellipse cx="42" cy="36" rx="8" ry="4" fill="url(#cut-spot)" opacity=".82"/>`
  const cloud = `<g data-part="vapor">
    <path d="M24 64C0 64 -1 32 22 29C28 -1 68 -1 76 28C102 29 103 63 78 64Z" fill="url(#cut-vapor)" stroke="url(#cut-rim)" stroke-width="3.5"/>
    <path d="M10 48C8 39 17 32 26 33C31 7 58 5 70 26C45 15 44 46 10 48Z" fill="url(#cut-shade)"/>
    <path d="M27 29C32 8 55 7 65 18" fill="none" stroke="white" stroke-width="3" opacity=".88"/>
    <path d="M16 57C31 65 71 63 85 57" fill="none" stroke="url(#cut-pearl)" stroke-width="2" opacity=".84"/></g>`
  const low = `<g transform="translate(3 -1) scale(.94)">${cloud}</g>`
  const star = '<path d="M0 -14L4 -4 12 0 4 4 0 14 -4 4 -12 0 -4 -4Z" fill="url(#cut-pearl)" stroke="#c2ecff" stroke-width="1.6"/>'
  const artwork: Record<string, string> = {
  // Shared with the prebuilt Direct2D cuts in render/src/icons/plates.rs.
  focusEye: `
    <path d="M2 50C24 8 75 8 98 50C75 92 24 92 2 50Z" fill="url(#cut-graphite)" stroke="url(#cut-rim)" stroke-width="5"/>
    <path d="M9 50C30 20 69 20 91 50C70 80 30 80 9 50Z" fill="url(#cut-ice)" stroke="#090815" stroke-width="3"/>
    <ellipse cx="50" cy="50" rx="26" ry="26" fill="url(#cut-wing)" stroke="#17132b" stroke-width="4"/>
    <ellipse cx="50" cy="50" rx="19" ry="19" fill="url(#cut-lens)" stroke="url(#cut-silk)" stroke-width="3"/>
    <ellipse cx="50" cy="50" rx="12" ry="12" fill="#090817"/>
    <ellipse cx="43" cy="42" rx="7" ry="7" fill="#ffffff"/>
    <ellipse cx="58" cy="57" rx="3.4" ry="3.4" fill="#aaeeff"/>
    <path d="M14 37C30 13 65 12 81 31" fill="none" stroke="url(#cut-pearl)" stroke-width="4" opacity="0.92"/>`,
  guard: `
    <path d="M50 3L90 17L89 49C87 72 69 88 50 97C29 88 12 71 11 49L10 17Z" fill="url(#cut-graphite)" stroke="url(#cut-rim)" stroke-width="5"/>
    <path d="M50 12L81 23L80 48C78 66 66 78 50 87C34 78 22 66 20 48L19 23Z" fill="url(#cut-lens)" stroke="url(#cut-silk)" stroke-width="3"/>
    <path d="M50 14L79 24L78 48C76 66 65 76 50 85Z" fill="url(#cut-wing)" opacity="0.72"/>
    <path d="M39 46L39 38C39 22 61 22 61 38L61 46" fill="none" stroke="url(#cut-pearl)" stroke-width="7"/>
    <rect x="32" y="43" width="36" height="25" rx="5" fill="url(#cut-ice)"/>
    <ellipse cx="50" cy="54" rx="4" ry="6" fill="#211640"/>`,
  onDevice: `
    <rect x="2" y="25" width="96" height="8" rx="3" fill="url(#cut-metal)" stroke="#312852" stroke-width="2"/>
    <rect x="25" y="2" width="8" height="96" rx="3" fill="url(#cut-metal)" stroke="#312852" stroke-width="2"/>
    <rect x="2" y="46" width="96" height="8" rx="3" fill="url(#cut-metal)" stroke="#312852" stroke-width="2"/>
    <rect x="46" y="2" width="8" height="96" rx="3" fill="url(#cut-metal)" stroke="#312852" stroke-width="2"/>
    <rect x="2" y="67" width="96" height="8" rx="3" fill="url(#cut-metal)" stroke="#312852" stroke-width="2"/>
    <rect x="67" y="2" width="8" height="96" rx="3" fill="url(#cut-metal)" stroke="#312852" stroke-width="2"/>
    <rect x="12" y="12" width="76" height="76" rx="18" fill="url(#cut-graphite)" stroke="url(#cut-rim)" stroke-width="4"/>
    <rect x="19" y="19" width="62" height="62" rx="13" fill="url(#cut-lens)" stroke="url(#cut-silk)" stroke-width="2.8"/>
    <path d="M27 50L50 26L73 50L50 74Z" fill="url(#cut-silk)" stroke="url(#cut-pearl)" stroke-width="3.5"/>
    <path d="M27 50L50 26L50 51Z" fill="url(#cut-ice)"/>
    <path d="M73 50L50 74L50 51Z" fill="url(#cut-wing)"/>
    <path d="M20 44C21 21 28 20 54 20L73 21C47 24 43 37 20 44Z" fill="url(#cut-shade)"/>
    <ellipse cx="48" cy="47" rx="10" ry="10" fill="url(#cut-spot)"/>`,
  quill: `
    <path d="M13 86C18 69 11 49 36 26C52 12 79 7 94 7C93 21 90 38 82 48L63 53L77 55C65 74 43 76 25 78Z" fill="url(#cut-graphite)" stroke="url(#cut-rim)" stroke-width="5"/>
    <path d="M23 70C18 46 46 15 88 13C67 25 42 43 23 70Z" fill="url(#cut-ice)"/>
    <path d="M31 70C48 48 69 31 87 19L78 43L50 56L66 58C56 67 43 68 31 70Z" fill="url(#cut-silk)"/>
    <path d="M7 94C26 69 48 41 84 17" fill="none" stroke="#211539" stroke-width="9"/>
    <path d="M7 94C26 69 48 41 84 17" fill="none" stroke="url(#cut-pearl)" stroke-width="4.5"/>
    <path d="M16 9L20 21L33 25L20 29L16 41L12 29L0 25L12 21Z" fill="url(#cut-ice)" stroke="url(#cut-wing)" stroke-width="1.8"/>`,
  cloudEngine: `<g transform="translate(0 15)">
    <path d="M24 64C0 64 -1 32 22 29C28 -1 68 -1 76 28C102 29 103 63 78 64Z" stroke="#252040" stroke-width="9"/>
    ${cloud}</g>`,
  ClearDay: sun,
  ClearNight: `<g data-part="moon"><path d="M52 8C16 10 0 51 25 78C45 99 82 92 93 58C53 75 31 35 52 8Z" fill="url(#cut-ice)" stroke="url(#cut-rim)" stroke-width="3"/>
    <path d="M40 16C22 23 13 47 25 65C21 42 35 42 40 16Z" fill="url(#cut-shade)"/></g>
    <g transform="translate(70 26)">${star}</g><g transform="translate(84 41) scale(.48)">${star}</g>`,
  PartlyCloudy: `<g transform="translate(34 0) scale(.66)">${sun}</g><g transform="translate(1 31) scale(.89)">${cloud}</g>`,
  Cloudy: `<g transform="translate(0 15)">${cloud}</g>`,
  Rain: low + [27,50,73].map((x,i) => `<g transform="translate(${x} ${79+i%2*6})"><path d="M4 -10C6 1 6 10 -1 10C-12 9 -3 -2 4 -10Z" fill="url(#cut-water)" stroke="#b7eaff" stroke-width="1.6"/></g>`).join(''),
  Storm: low + '<path d="M51 43H70L54 64H68L35 96 45 71H32Z" fill="url(#cut-solar)" stroke="#ffefc5" stroke-width="2"/>',
  Snow: low + [32,68].map(x => `<g transform="translate(${x} 79)">${[0,60,120].map(angle => `<rect x="-3" y="-13" width="6" height="26" rx="3" fill="url(#cut-ice)" stroke="#cfeeff" transform="rotate(${angle})"/>`).join('')}</g>`).join(''),
  Fog: low + '<g fill="url(#cut-pearl)" stroke="url(#cut-rim)" stroke-width="1.3"><rect x="9" y="68" width="72" height="6" rx="3"/><rect x="26" y="82" width="62" height="5" rx="2.5"/></g>',
  wave: `
    <ellipse cx="50" cy="51" rx="61" ry="49" fill="url(#cut-aura)" opacity=".5"/>
    <rect x="1" y="15" width="98" height="71" rx="35.5" fill="url(#cut-graphite)" stroke="url(#cut-rim)" stroke-width="2"/>
    <rect x="5" y="19" width="90" height="63" rx="31.5" fill="url(#cut-inset)" stroke="#06050f" stroke-width="1"/>
    <rect x="7" y="21" width="86" height="59" rx="29.5" fill="url(#cut-lens)" stroke="url(#cut-wing)" stroke-width="1.3"/>
    <path d="M8 50Q12 21 38 22H64Q81 22 89 37Q61 26 39 33Q19 40 8 50" fill="url(#cut-shade)" opacity=".72"/>
    <ellipse cx="50" cy="51" rx="40" ry="27" fill="url(#cut-aura)"/>
    <path d="M10 51H90" fill="none" stroke="var(--cut-light)" stroke-width="0.7" opacity=".29"/>
    <g transform="translate(22 50)" >
    <g transform="scale(1 0.37)" data-part="f" style="--order:0">
    <rect x="-4" y="-23" width="8" height="46" rx="4" fill="url(#cut-ice)" stroke="url(#cut-pearl)" stroke-width="0.65"/>
    <rect x="-2.8" y="-20" width="1.2" height="37" rx="0.6" fill="#fff" opacity=".49"/>
    <ellipse cx="-0.4" cy="-20" rx="3.1" ry="2.7" fill="#fff"/>
    <ellipse cx="0" cy="-19" rx="11" ry="11" fill="url(#cut-spot)" opacity=".72"/>
    <ellipse cx="0" cy="20" rx="2.1" ry="1.6" fill="var(--cut-hot)"/>
    </g>
    </g>
    <g transform="translate(36 50)" >
    <g transform="scale(1 0.76)" data-part="f" style="--order:1">
    <rect x="-4" y="-23" width="8" height="46" rx="4" fill="url(#cut-ice)" stroke="url(#cut-pearl)" stroke-width="0.65"/>
    <rect x="-2.8" y="-20" width="1.2" height="37" rx="0.6" fill="#fff" opacity=".49"/>
    <ellipse cx="-0.4" cy="-20" rx="3.1" ry="2.7" fill="#fff"/>
    <ellipse cx="0" cy="-19" rx="11" ry="11" fill="url(#cut-spot)" opacity=".72"/>
    <ellipse cx="0" cy="20" rx="2.1" ry="1.6" fill="var(--cut-hot)"/>
    </g>
    </g>
    <g transform="translate(50 50)" >
    <g transform="scale(1 1.12)" data-part="f" style="--order:2">
    <rect x="-4" y="-23" width="8" height="46" rx="4" fill="url(#cut-ice)" stroke="url(#cut-pearl)" stroke-width="0.65"/>
    <rect x="-2.8" y="-20" width="1.2" height="37" rx="0.6" fill="#fff" opacity=".49"/>
    <ellipse cx="-0.4" cy="-20" rx="3.1" ry="2.7" fill="#fff"/>
    <ellipse cx="0" cy="-19" rx="11" ry="11" fill="url(#cut-spot)" opacity=".72"/>
    <ellipse cx="0" cy="20" rx="2.1" ry="1.6" fill="var(--cut-hot)"/>
    </g>
    </g>
    <g transform="translate(64 50)" >
    <g transform="scale(1 0.64)" data-part="f" style="--order:3">
    <rect x="-4" y="-23" width="8" height="46" rx="4" fill="url(#cut-ice)" stroke="url(#cut-pearl)" stroke-width="0.65"/>
    <rect x="-2.8" y="-20" width="1.2" height="37" rx="0.6" fill="#fff" opacity=".49"/>
    <ellipse cx="-0.4" cy="-20" rx="3.1" ry="2.7" fill="#fff"/>
    <ellipse cx="0" cy="-19" rx="11" ry="11" fill="url(#cut-spot)" opacity=".72"/>
    <ellipse cx="0" cy="20" rx="2.1" ry="1.6" fill="var(--cut-hot)"/>
    </g>
    </g>
    <g transform="translate(78 50)" >
    <g transform="scale(1 0.41)" data-part="f" style="--order:4">
    <rect x="-4" y="-23" width="8" height="46" rx="4" fill="url(#cut-ice)" stroke="url(#cut-pearl)" stroke-width="0.65"/>
    <rect x="-2.8" y="-20" width="1.2" height="37" rx="0.6" fill="#fff" opacity=".49"/>
    <ellipse cx="-0.4" cy="-20" rx="3.1" ry="2.7" fill="#fff"/>
    <ellipse cx="0" cy="-19" rx="11" ry="11" fill="url(#cut-spot)" opacity=".72"/>
    <ellipse cx="0" cy="20" rx="2.1" ry="1.6" fill="var(--cut-hot)"/>
    </g>
    </g>
    <path d="M16 26Q24 16 38 16H63" fill="none" stroke="url(#cut-pearl)" stroke-width="1.5"/>
    <path d="M29 79Q53 85 73 78" fill="none" stroke="url(#cut-bounce)" stroke-width="1.2"/>`,
  ask: `
    <ellipse cx="50" cy="50" rx="47" ry="57" fill="url(#cut-aura)"/>
    <g >
    <g data-part="petal" style="--order:0">
    <path d="M26 17Q-2.8999999999999986 50 26 83Q-16.5 50 26 17Z" fill="url(#cut-ice)" stroke="url(#cut-pearl)" stroke-width="1.15"/>
    <path d="M31 29Q12.3 50 31 71Q3.5 50 31 29Z" fill="url(#cut-ice)" stroke="url(#cut-pearl)" stroke-width="1.15"/>
    </g>
    </g>
    <g transform="translate(100 0) scale(-1 1)" >
    <g data-part="petal" style="--order:1">
    <path d="M26 17Q-2.8999999999999986 50 26 83Q-16.5 50 26 17Z" fill="url(#cut-ice)" stroke="url(#cut-pearl)" stroke-width="1.15"/>
    <path d="M31 29Q12.3 50 31 71Q3.5 50 31 29Z" fill="url(#cut-ice)" stroke="url(#cut-pearl)" stroke-width="1.15"/>
    </g>
    </g>
    <path d="M50 3L69 24L74 58L50 97L26 58L31 24Z" fill="url(#cut-graphite)" stroke="url(#cut-rim)" stroke-width="2.3"/>
    <path d="M50 4L32 24L27 58L41 48Z" fill="url(#cut-wing)"/>
    <path d="M32 24L50 4L42 36Z" fill="url(#cut-pearl)"/>
    <path d="M50 4L68 24L58 37L42 36Z" fill="url(#cut-silk)"/>
    <path d="M68 24L73 58L58 37Z" fill="url(#cut-bounce)"/>
    <path d="M27 58L42 36L39 65L50 96Z" fill="url(#cut-silk)"/>
    <path d="M58 37L73 58L50 96L60 63Z" fill="url(#cut-wing)"/>
    <path d="M42 36L50 23L58 37L60 63L50 84L39 65Z" fill="url(#cut-ice)"/>
    <path d="M42 36L51 23L49 72L39 65Z" fill="url(#cut-pearl)"/>
    <path d="M50 23L58 37L49 72Z" fill="#fff" opacity=".72"/>
    <path d="M39 65L49 72L60 63L50 95Z" fill="url(#cut-bounce)"/>
    <path d="M32 24L42 36L27 58M50 4L58 37L73 58M39 65L50 95M50 23L49 72" fill="none" stroke="#fff" stroke-width="0.95" opacity=".83"/>
    <g data-part="gleam">
    <ellipse cx="45" cy="32" rx="19" ry="19" fill="url(#cut-spot)"/>
    <ellipse cx="46" cy="42" rx="1.5" ry="12" fill="#fff"/>
    </g>`,
  web: `
    <ellipse cx="50" cy="50" rx="56" ry="56" fill="url(#cut-aura)"/>
    <g transform="rotate(-26 50 50)" >
    <ellipse cx="50" cy="50" rx="52" ry="18" fill="none" stroke="url(#cut-metal)" stroke-width="2.3"/>
    </g>
    <ellipse cx="50" cy="50" rx="39.5" ry="39.5" fill="url(#cut-globe)" stroke="url(#cut-rim)" stroke-width="2.6"/>
    <ellipse cx="50" cy="50" rx="36.3" ry="36.3" fill="none" stroke="var(--cut-light)" stroke-width="1" opacity=".52"/>
    <path d="M14 39C21 12 54 4 75 22Q45 16 33 37Q25 44 14 39" fill="url(#cut-shade)"/>
    <g transform="rotate(19 50 50)" >
    <ellipse cx="50" cy="50" rx="18" ry="39" fill="none" stroke="url(#cut-frost)" stroke-width="2.1"/>
    <ellipse cx="50" cy="50" rx="32" ry="39" fill="none" stroke="url(#cut-silk)" stroke-width="1.2"/>
    <path d="M50 11V89M11 50H89M16 32Q48 19 84 32M16 68Q48 81 84 68" fill="none" stroke="url(#cut-pearl)" stroke-width="1.45" opacity=".94"/>
    <path d="M11 50Q50 73 89 50" fill="none" stroke="url(#cut-frost)" stroke-width="2.3"/>
    </g>
    <g data-part="radar">
    <path d="M50 50L49 13A37 37 0 0 1 83 34Z" fill="url(#cut-shade)" opacity=".6"/>
    <path d="M52 12A38 38 0 0 1 85 35" fill="none" stroke="url(#cut-pearl)" stroke-width="3.8"/>
    <path d="M50 50L85 35" fill="none" stroke="var(--cut-cold)" stroke-width="1.4"/>
    <ellipse cx="85" cy="35" rx="13" ry="13" fill="url(#cut-point)"/>
    <ellipse cx="85" cy="35" rx="3.1" ry="3.1" fill="#fff"/>
    </g>
    <g transform="rotate(-26 50 50)" >
    <path d="M-2 50C-2 73 102 73 102 50" fill="none" stroke="url(#cut-pearl)" stroke-width="3.1"/>
    <ellipse cx="9" cy="61" rx="4" ry="4" fill="#fff"/>
    <ellipse cx="9" cy="61" rx="10" ry="10" fill="url(#cut-spot)"/>
    </g>
    <path d="M24 31Q33 17 47 17Q31 24 24 31" fill="#fff"/>
    <ellipse cx="29" cy="25" rx="2.2" ry="2.2" fill="#fff"/>`,
  jewel: `
    <g data-part="halo">
    <ellipse cx="50" cy="50" rx="58" ry="58" fill="url(#cut-aura)"/>
    </g>
    <path d="M50,3L80,15L96,42L88,73L63,92L37,92L12,73L4,42L20,15Z" fill="url(#cut-silk)" stroke="url(#cut-rim)" stroke-width="2.3"/>
    <path d="M50,3L80,15L69,28Z" fill="url(#cut-pearl)"/>
    <path d="M50,3L69,28L50,20Z" fill="url(#cut-bounce)" stroke="#fcf8ff66" stroke-width="0.7"/>
    <path d="M80,15L96,42L78,46Z" fill="url(#cut-silk)"/>
    <path d="M80,15L78,46L69,28Z" fill="url(#cut-ice)" stroke="#fcf8ff66" stroke-width="0.7"/>
    <path d="M96,42L88,73L72,64Z" fill="url(#cut-bounce)"/>
    <path d="M96,42L72,64L78,46Z" fill="url(#cut-wing)" stroke="#fcf8ff66" stroke-width="0.7"/>
    <path d="M88,73L63,92L58,76Z" fill="url(#cut-wing)"/>
    <path d="M88,73L58,76L72,64Z" fill="url(#cut-silk)" stroke="#fcf8ff66" stroke-width="0.7"/>
    <path d="M63,92L37,92L42,76Z" fill="url(#cut-pearl)"/>
    <path d="M63,92L42,76L58,76Z" fill="url(#cut-bounce)" stroke="#fcf8ff66" stroke-width="0.7"/>
    <path d="M37,92L12,73L28,64Z" fill="url(#cut-silk)"/>
    <path d="M37,92L28,64L42,76Z" fill="url(#cut-wing)" stroke="#fcf8ff66" stroke-width="0.7"/>
    <path d="M12,73L4,42L22,46Z" fill="url(#cut-ice)"/>
    <path d="M12,73L22,46L28,64Z" fill="url(#cut-pearl)" stroke="#fcf8ff66" stroke-width="0.7"/>
    <path d="M4,42L20,15L31,28Z" fill="url(#cut-pearl)"/>
    <path d="M4,42L31,28L22,46Z" fill="url(#cut-wing)" stroke="#fcf8ff66" stroke-width="0.7"/>
    <path d="M20,15L50,3L50,20Z" fill="url(#cut-silk)"/>
    <path d="M20,15L50,20L31,28Z" fill="url(#cut-ice)" stroke="#fcf8ff66" stroke-width="0.7"/>
    <path d="M50,20L69,28L78,46L72,64L58,76L42,76L28,64L22,46L31,28Z" fill="url(#cut-pearl)" stroke="#fffbfd" stroke-width="1.7"/>
    <path d="M31 28L50 20L69 28L55 48L22 46Z" fill="url(#cut-pearl)"/>
    <path d="M22 46L55 48L42 76L28 64Z" fill="url(#cut-ice)"/>
    <path d="M55 48L78 46L58 76L42 76Z" fill="url(#cut-bounce)"/>
    <path d="M50 20L57 42L76 46L55 51L42 76L46 52L22 46L45 43Z" fill="#fff" opacity=".65"/>
    <path d="M28 64L42 76L58 76L72 64L55 68Z" fill="url(#cut-pearl)"/>
    <g data-part="caustic">
    <path d="M38 30L52 25L63 61L50 67Z" fill="url(#cut-shine)"/>
    <ellipse cx="46" cy="38" rx="17" ry="17" fill="url(#cut-spot)"/>
    </g>
    <path d="M20 15L50 3L80 15M12 73L37 92L63 92" fill="none" stroke="#fff" stroke-width="1.6"/>
    <ellipse cx="31" cy="28" rx="4" ry="4" fill="#fff"/>`,
  record: `
    <ellipse cx="50" cy="50" rx="48.1" ry="48.1" fill="url(#cut-graphite)" stroke="url(#cut-metal)" stroke-width="1.3"/>
    <ellipse cx="50" cy="50" rx="45.6" ry="45.6" fill="#0b0a0e" stroke="#040407" stroke-width="1.4"/>
    <ellipse cx="50" cy="50" rx="43.7" ry="43.7" fill="none" stroke="#333240" stroke-width="1.3"/>
    <path d="M50 8V10.4" fill="none" stroke="#aaa9b7" stroke-width="0.85" transform="rotate(0 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(6 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(12 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(18 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(24 50 50)"/>
    <path d="M50 8V10.4" fill="none" stroke="#aaa9b7" stroke-width="0.85" transform="rotate(30 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(36 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(42 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(48 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(54 50 50)"/>
    <path d="M50 8V10.4" fill="none" stroke="#aaa9b7" stroke-width="0.85" transform="rotate(60 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(66 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(72 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(78 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(84 50 50)"/>
    <path d="M50 8V10.4" fill="none" stroke="#aaa9b7" stroke-width="0.85" transform="rotate(90 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(96 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(102 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(108 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(114 50 50)"/>
    <path d="M50 8V10.4" fill="none" stroke="#aaa9b7" stroke-width="0.85" transform="rotate(120 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(126 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(132 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(138 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(144 50 50)"/>
    <path d="M50 8V10.4" fill="none" stroke="#aaa9b7" stroke-width="0.85" transform="rotate(150 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(156 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(162 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(168 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(174 50 50)"/>
    <path d="M50 8V10.4" fill="none" stroke="#aaa9b7" stroke-width="0.85" transform="rotate(180 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(186 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(192 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(198 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(204 50 50)"/>
    <path d="M50 8V10.4" fill="none" stroke="#aaa9b7" stroke-width="0.85" transform="rotate(210 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(216 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(222 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(228 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(234 50 50)"/>
    <path d="M50 8V10.4" fill="none" stroke="#aaa9b7" stroke-width="0.85" transform="rotate(240 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(246 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(252 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(258 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(264 50 50)"/>
    <path d="M50 8V10.4" fill="none" stroke="#aaa9b7" stroke-width="0.85" transform="rotate(270 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(276 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(282 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(288 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(294 50 50)"/>
    <path d="M50 8V10.4" fill="none" stroke="#aaa9b7" stroke-width="0.85" transform="rotate(300 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(306 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(312 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(318 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(324 50 50)"/>
    <path d="M50 8V10.4" fill="none" stroke="#aaa9b7" stroke-width="0.85" transform="rotate(330 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(336 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(342 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(348 50 50)"/>
    <path d="M50 8V9.2" fill="none" stroke="#565463" stroke-width="0.42" transform="rotate(354 50 50)"/>
    <ellipse cx="50" cy="50" rx="38.5" ry="38.5" fill="url(#cut-inset)" stroke="url(#cut-metal)" stroke-width="0.85"/>
    <ellipse cx="50" cy="50" rx="36.7" ry="36.7" fill="#060609"/>
    <g transform="rotate(0 50 50)" >
    <g data-part="iris" style="--order:0">
    <path d="M50 13.6A36.4 36.4 0 0 1 81.52 31.8L43.8 39.26L37.6 50Z" fill="url(#cut-bezel)" stroke="#090913" stroke-width="0.95"/>
    <path d="M50 15Q64 16 75 27L57 32L45 31Z" fill="url(#cut-shade)" opacity=".37"/>
    <path d="M38 49L50.3 14.7" fill="none" stroke="#bbc2d5" stroke-width="0.65" opacity=".75"/>
    </g>
    </g>
    <g transform="rotate(60 50 50)" >
    <g data-part="iris" style="--order:1">
    <path d="M50 13.6A36.4 36.4 0 0 1 81.52 31.8L43.8 39.26L37.6 50Z" fill="url(#cut-bezel)" stroke="#090913" stroke-width="0.95"/>
    <path d="M50 15Q64 16 75 27L57 32L45 31Z" fill="url(#cut-shade)" opacity=".37"/>
    <path d="M38 49L50.3 14.7" fill="none" stroke="#bbc2d5" stroke-width="0.65" opacity=".75"/>
    </g>
    </g>
    <g transform="rotate(120 50 50)" >
    <g data-part="iris" style="--order:2">
    <path d="M50 13.6A36.4 36.4 0 0 1 81.52 31.8L43.8 39.26L37.6 50Z" fill="url(#cut-bezel)" stroke="#090913" stroke-width="0.95"/>
    <path d="M50 15Q64 16 75 27L57 32L45 31Z" fill="url(#cut-shade)" opacity=".37"/>
    <path d="M38 49L50.3 14.7" fill="none" stroke="#bbc2d5" stroke-width="0.65" opacity=".75"/>
    </g>
    </g>
    <g transform="rotate(180 50 50)" >
    <g data-part="iris" style="--order:3">
    <path d="M50 13.6A36.4 36.4 0 0 1 81.52 31.8L43.8 39.26L37.6 50Z" fill="url(#cut-bezel)" stroke="#090913" stroke-width="0.95"/>
    <path d="M50 15Q64 16 75 27L57 32L45 31Z" fill="url(#cut-shade)" opacity=".37"/>
    <path d="M38 49L50.3 14.7" fill="none" stroke="#bbc2d5" stroke-width="0.65" opacity=".75"/>
    </g>
    </g>
    <g transform="rotate(240 50 50)" >
    <g data-part="iris" style="--order:4">
    <path d="M50 13.6A36.4 36.4 0 0 1 81.52 31.8L43.8 39.26L37.6 50Z" fill="url(#cut-bezel)" stroke="#090913" stroke-width="0.95"/>
    <path d="M50 15Q64 16 75 27L57 32L45 31Z" fill="url(#cut-shade)" opacity=".37"/>
    <path d="M38 49L50.3 14.7" fill="none" stroke="#bbc2d5" stroke-width="0.65" opacity=".75"/>
    </g>
    </g>
    <g transform="rotate(300 50 50)" >
    <g data-part="iris" style="--order:5">
    <path d="M50 13.6A36.4 36.4 0 0 1 81.52 31.8L43.8 39.26L37.6 50Z" fill="url(#cut-bezel)" stroke="#090913" stroke-width="0.95"/>
    <path d="M50 15Q64 16 75 27L57 32L45 31Z" fill="url(#cut-shade)" opacity=".37"/>
    <path d="M38 49L50.3 14.7" fill="none" stroke="#bbc2d5" stroke-width="0.65" opacity=".75"/>
    </g>
    </g>
    <ellipse cx="50" cy="50" rx="36.6" ry="36.6" fill="none" stroke="#0a0b13" stroke-width="1.3"/>
    <ellipse cx="50" cy="50" rx="37.2" ry="37.2" fill="none" stroke="url(#cut-bezel)" stroke-width="0.8"/>
    <g data-part="tally">
    <ellipse cx="50" cy="50" rx="23" ry="23" fill="url(#cut-pulse)"/>
    <path d="M50 39.8L58.8 44.9V55.1L50 60.2L41.2 55.1V44.9Z" fill="url(#cut-ruby)" stroke="#ffadc1" stroke-width="0.8"/>
    <path d="M41.2 44.9L50 39.8L58.8 44.9L51 46Z" fill="url(#cut-rose)"/>
    <path d="M41.2 44.9L51 46L47 55L41.2 55.1Z" fill="url(#cut-ruby)"/>
    <path d="M51 46L58.8 44.9L58.8 55.1L47 55Z" fill="#e70842"/>
    <path d="M47 55L58.8 55.1L50 60.2L41 55Z" fill="url(#cut-rose)"/>
    <path d="M43 45L49 41.6" fill="none" stroke="#fff3de" stroke-width="1.25"/>
    <ellipse cx="44" cy="44" rx="4" ry="4" fill="url(#cut-spot)"/>
    </g>
    <g data-part="clock">
    <path d="M13 26.7A43.7 43.7 0 0 1 50 6.3" fill="none" stroke="url(#cut-sweep)" stroke-width="1.9"/>
    <ellipse cx="50" cy="6.3" rx="5.8" ry="5.8" fill="url(#cut-redpoint)"/>
    <ellipse cx="50" cy="6.3" rx="1.15" ry="1.15" fill="#fff"/>
    </g>
    <path d="M15.7 16A48.1 48.1 0 0 1 43 2.45" fill="none" stroke="#fff" stroke-width="0.67"/>`,
  film: `
    <rect x="4" y="12" width="92" height="76" rx="13" fill="url(#cut-graphite)" stroke="url(#cut-rim)" stroke-width="2.2"/>
    <rect x="9" y="18" width="82" height="64" rx="8" fill="#090813" stroke="url(#cut-bezel)" stroke-width="1.4"/>
    <rect x="22" y="21" width="56" height="58" rx="5" fill="url(#cut-lens)" stroke="url(#cut-wing)" stroke-width="1.7"/>
    <rect x="11" y="24" width="6" height="8" rx="1.6" fill="url(#cut-metal)"/>
    <rect x="11" y="39" width="6" height="8" rx="1.6" fill="url(#cut-metal)"/>
    <rect x="11" y="54" width="6" height="8" rx="1.6" fill="url(#cut-metal)"/>
    <rect x="11" y="69" width="6" height="8" rx="1.6" fill="url(#cut-metal)"/>
    <rect x="83" y="24" width="6" height="8" rx="1.6" fill="url(#cut-metal)"/>
    <rect x="83" y="39" width="6" height="8" rx="1.6" fill="url(#cut-metal)"/>
    <rect x="83" y="54" width="6" height="8" rx="1.6" fill="url(#cut-metal)"/>
    <rect x="83" y="69" width="6" height="8" rx="1.6" fill="url(#cut-metal)"/>
    <path d="M4 37V23Q4 13 14 13H28" fill="none" stroke="url(#cut-pearl)" stroke-width="5"/>
    <g transform="translate(100 100) rotate(180)" >
    <path d="M4 37V23Q4 13 14 13H28" fill="none" stroke="url(#cut-pearl)" stroke-width="5"/>
    </g>
    <g data-part="bloom">
    <ellipse cx="50" cy="50" rx="34" ry="34" fill="url(#cut-aura)"/>
    </g>
    <g transform="translate(25 23) scale(.54)" >
    <path d="M28 7Q24 4 21 9V91Q22 96 28 93L93 54Q99 50 93 46Z" fill="url(#cut-pearl)" stroke="#fff" stroke-width="1.8"/>
    <path d="M24 11L46 50L24 89Z" fill="url(#cut-ice)"/>
    <path d="M24 11L92 49L46 50Z" fill="url(#cut-pearl)"/>
    <path d="M24 89L46 50L92 49Z" fill="url(#cut-silk)"/>
    <path d="M25 13L45 49L88 49" fill="none" stroke="#fff" stroke-width="2.4"/>
    <path d="M24 12L49 27L30 23L24 51Z" fill="#fff" opacity=".81"/>
    </g>
    <path d="M34 86H64" fill="none" stroke="url(#cut-chamfer)" stroke-width="1.5"/>`,
  badge: `
    <path d="M3 .5H41L43.5 3V11L41 13.5H3L.5 11V3Z" fill="url(#cut-graphite)" stroke="url(#cut-metal)" stroke-width="0.45"/>
    <path d="M3.4 1.4H40.6L42.5 3.3V10.6L40.6 12.6H3.4L1.5 10.6V3.3Z" fill="#0a090f" stroke="#020207" stroke-width="0.45"/>
    <path d="M5 .68H30" fill="none" stroke="url(#cut-chamfer)" stroke-width="0.32"/>
    <g transform="translate(3.3 2.5) scale(.09)" >
    <path d="M28 7Q24 4 21 9V91Q22 96 28 93L93 54Q99 50 93 46Z" fill="url(#cut-ruby)" stroke="#ffafbb" stroke-width="1.8"/>
    <path d="M24 11L46 50L24 89Z" fill="url(#cut-rose)"/>
    <path d="M24 11L92 49L46 50Z" fill="url(#cut-rose)"/>
    <path d="M24 89L46 50L92 49Z" fill="url(#cut-ruby)"/>
    <path d="M25 13L45 49L88 49" fill="none" stroke="#ffdcda" stroke-width="2.4"/>
    <path d="M24 12L49 27L30 23L24 51Z" fill="#fff" opacity=".81"/>
    </g>
    <text x="15" y="10.1" style="font:550 9px var(--face-mono);font-variant-numeric:tabular-nums;fill:#fff8ff">0:02</text>
    <g transform="translate(7 0)" data-part="sheen">
    <path d="M4 1.1H13L18 12.9H9Z" fill="url(#cut-shine)" opacity=".42"/>
    </g>`,
  ears: `
    <g transform="translate(15 50)" >
    <g transform="scale(1 0.47)" data-part="eq" style="--order:0">
    <rect x="-5" y="-27" width="10" height="54" rx="5" fill="url(#cut-ice)"/>
    </g>
    </g>
    <g transform="translate(32 50)" >
    <g transform="scale(1 0.92)" data-part="eq" style="--order:1">
    <rect x="-5" y="-27" width="10" height="54" rx="5" fill="url(#cut-ice)"/>
    </g>
    </g>
    <g transform="translate(49 50)" >
    <g transform="scale(1 1.3)" data-part="eq" style="--order:2">
    <rect x="-5" y="-27" width="10" height="54" rx="5" fill="url(#cut-ice)"/>
    </g>
    </g>
    <g transform="translate(66 50)" >
    <g transform="scale(1 0.7)" data-part="eq" style="--order:3">
    <rect x="-5" y="-27" width="10" height="54" rx="5" fill="url(#cut-ice)"/>
    </g>
    </g>
    <g transform="translate(83 50)" >
    <g transform="scale(1 0.44)" data-part="eq" style="--order:4">
    <rect x="-5" y="-27" width="10" height="54" rx="5" fill="url(#cut-ice)"/>
    </g>
    </g>`,
  suite0: `
    <rect x="1.3" y="1.3" width="97.4" height="97.4" rx="26" fill="url(#cut-graphite)" stroke="url(#cut-metal)" stroke-width="2.1"/>
    <rect x="4" y="4" width="92" height="92" rx="23.5" fill="url(#cut-tile)" stroke="#08080c" stroke-width="1.4"/>
    <path d="M18 6Q22 3 32 3H68Q77 3 83 7" fill="none" stroke="url(#cut-chamfer)" stroke-width="1.4"/>
    <ellipse cx="50" cy="67" rx="46" ry="30" fill="url(#cut-aura)" opacity=".25"/>
    <g transform="translate(8 8) scale(.84)" >
    <g transform="translate(11 50)" >
    <g transform="scale(1 0.3)" data-part="r" style="--order:0">
    <rect x="-4" y="-24" width="8" height="48" rx="4" fill="url(#cut-ice)" stroke="url(#cut-pearl)" stroke-width="1.1"/>
    <ellipse cx="0" cy="-21" rx="3" ry="2" fill="#fff"/>
    </g>
    </g>
    <g transform="translate(24 50)" >
    <g transform="scale(1 0.65)" data-part="r" style="--order:1">
    <rect x="-4" y="-24" width="8" height="48" rx="4" fill="url(#cut-ice)" stroke="url(#cut-pearl)" stroke-width="1.1"/>
    <ellipse cx="0" cy="-21" rx="3" ry="2" fill="#fff"/>
    </g>
    </g>
    <g transform="translate(37 50)" >
    <g transform="scale(1 1.1)" data-part="r" style="--order:2">
    <rect x="-4" y="-24" width="8" height="48" rx="4" fill="url(#cut-ice)" stroke="url(#cut-pearl)" stroke-width="1.1"/>
    <ellipse cx="0" cy="-21" rx="3" ry="2" fill="#fff"/>
    </g>
    </g>
    <g transform="translate(50 50)" >
    <g transform="scale(1 1.48)" data-part="r" style="--order:3">
    <rect x="-4" y="-24" width="8" height="48" rx="4" fill="url(#cut-ice)" stroke="url(#cut-pearl)" stroke-width="1.1"/>
    <ellipse cx="0" cy="-21" rx="3" ry="2" fill="#fff"/>
    </g>
    </g>
    <g transform="translate(63 50)" >
    <g transform="scale(1 0.94)" data-part="r" style="--order:4">
    <rect x="-4" y="-24" width="8" height="48" rx="4" fill="url(#cut-ice)" stroke="url(#cut-pearl)" stroke-width="1.1"/>
    <ellipse cx="0" cy="-21" rx="3" ry="2" fill="#fff"/>
    </g>
    </g>
    <g transform="translate(76 50)" >
    <g transform="scale(1 0.61)" data-part="r" style="--order:5">
    <rect x="-4" y="-24" width="8" height="48" rx="4" fill="url(#cut-ice)" stroke="url(#cut-pearl)" stroke-width="1.1"/>
    <ellipse cx="0" cy="-21" rx="3" ry="2" fill="#fff"/>
    </g>
    </g>
    <g transform="translate(89 50)" >
    <g transform="scale(1 0.26)" data-part="r" style="--order:6">
    <rect x="-4" y="-24" width="8" height="48" rx="4" fill="url(#cut-ice)" stroke="url(#cut-pearl)" stroke-width="1.1"/>
    <ellipse cx="0" cy="-21" rx="3" ry="2" fill="#fff"/>
    </g>
    </g>
    </g>`,
  suite1: `
    <rect x="1.3" y="1.3" width="97.4" height="97.4" rx="26" fill="url(#cut-graphite)" stroke="url(#cut-metal)" stroke-width="2.1"/>
    <rect x="4" y="4" width="92" height="92" rx="23.5" fill="url(#cut-tile)" stroke="#08080c" stroke-width="1.4"/>
    <path d="M18 6Q22 3 32 3H68Q77 3 83 7" fill="none" stroke="url(#cut-chamfer)" stroke-width="1.4"/>
    <ellipse cx="50" cy="67" rx="46" ry="30" fill="url(#cut-aura)" opacity=".25"/>
    <g transform="translate(8 8) scale(.84)" >
    <g transform="rotate(0 50 50)" >
    <g data-part="arm" style="--order:0">
    <path d="M15 36V22Q15 15 22 15H36" fill="none" stroke="url(#cut-pearl)" stroke-width="7"/>
    <path d="M13 34V20Q13 13 20 13H33" fill="none" stroke="#fff" stroke-width="1.6"/>
    </g>
    </g>
    <g transform="rotate(90 50 50)" >
    <g data-part="arm" style="--order:1">
    <path d="M15 36V22Q15 15 22 15H36" fill="none" stroke="url(#cut-pearl)" stroke-width="7"/>
    <path d="M13 34V20Q13 13 20 13H33" fill="none" stroke="#fff" stroke-width="1.6"/>
    </g>
    </g>
    <g transform="rotate(180 50 50)" >
    <g data-part="arm" style="--order:2">
    <path d="M15 36V22Q15 15 22 15H36" fill="none" stroke="url(#cut-pearl)" stroke-width="7"/>
    <path d="M13 34V20Q13 13 20 13H33" fill="none" stroke="#fff" stroke-width="1.6"/>
    </g>
    </g>
    <g transform="rotate(270 50 50)" >
    <g data-part="arm" style="--order:3">
    <path d="M15 36V22Q15 15 22 15H36" fill="none" stroke="url(#cut-pearl)" stroke-width="7"/>
    <path d="M13 34V20Q13 13 20 13H33" fill="none" stroke="#fff" stroke-width="1.6"/>
    </g>
    </g>
    <ellipse cx="50" cy="50" rx="20" ry="20" fill="url(#cut-lens)" stroke="url(#cut-frost)" stroke-width="5"/>
    <ellipse cx="50" cy="50" rx="11" ry="11" fill="url(#cut-silk)" stroke="url(#cut-ice)" stroke-width="2"/>
    <g data-part="glint">
    <ellipse cx="44" cy="42" rx="14" ry="14" fill="url(#cut-spot)"/>
    <ellipse cx="44" cy="42" rx="3.6" ry="3.6" fill="#fff"/>
    </g>
    </g>`,
  suite2: `
    <rect x="1.3" y="1.3" width="97.4" height="97.4" rx="26" fill="url(#cut-graphite)" stroke="url(#cut-metal)" stroke-width="2.1"/>
    <rect x="4" y="4" width="92" height="92" rx="23.5" fill="url(#cut-tile)" stroke="#08080c" stroke-width="1.4"/>
    <path d="M18 6Q22 3 32 3H68Q77 3 83 7" fill="none" stroke="url(#cut-chamfer)" stroke-width="1.4"/>
    <ellipse cx="50" cy="67" rx="46" ry="30" fill="url(#cut-aura)" opacity=".25"/>
    <g transform="translate(8 8) scale(.84)" >
    <g data-part="lens">
    <path d="M64 64L87 87" fill="none" stroke="url(#cut-metal)" stroke-width="12"/>
    <path d="M68 65L88 85" fill="none" stroke="url(#cut-pearl)" stroke-width="3.5"/>
    <ellipse cx="42" cy="42" rx="30" ry="30" fill="url(#cut-globe)" stroke="url(#cut-metal)" stroke-width="8"/>
    <ellipse cx="42" cy="42" rx="31" ry="31" fill="none" stroke="url(#cut-pearl)" stroke-width="4"/>
    <path d="M20 38Q23 20 44 20" fill="none" stroke="url(#cut-frost)" stroke-width="2.6"/>
    <g data-part="reflection">
    <path d="M24 47Q21 37 29 29L53 56Q43 65 37 63Z" fill="url(#cut-shade)"/>
    </g>
    </g>
    </g>`,
  suite3: `
    <rect x="1.3" y="1.3" width="97.4" height="97.4" rx="26" fill="url(#cut-graphite)" stroke="url(#cut-metal)" stroke-width="2.1"/>
    <rect x="4" y="4" width="92" height="92" rx="23.5" fill="url(#cut-tile)" stroke="#08080c" stroke-width="1.4"/>
    <path d="M18 6Q22 3 32 3H68Q77 3 83 7" fill="none" stroke="url(#cut-chamfer)" stroke-width="1.4"/>
    <ellipse cx="50" cy="67" rx="46" ry="30" fill="url(#cut-aura)" opacity=".25"/>
    <g transform="translate(8 8) scale(.84)" >
    <g data-part="gear">
    <g transform="rotate(0 50 50)" >
    <path d="M41 20L44 6H56L59 20Z" fill="url(#cut-metal)" stroke="url(#cut-pearl)" stroke-width="1.9"/>
    </g>
    <g transform="rotate(45 50 50)" >
    <path d="M41 20L44 6H56L59 20Z" fill="url(#cut-metal)" stroke="url(#cut-pearl)" stroke-width="1.9"/>
    </g>
    <g transform="rotate(90 50 50)" >
    <path d="M41 20L44 6H56L59 20Z" fill="url(#cut-metal)" stroke="url(#cut-pearl)" stroke-width="1.9"/>
    </g>
    <g transform="rotate(135 50 50)" >
    <path d="M41 20L44 6H56L59 20Z" fill="url(#cut-metal)" stroke="url(#cut-pearl)" stroke-width="1.9"/>
    </g>
    <g transform="rotate(180 50 50)" >
    <path d="M41 20L44 6H56L59 20Z" fill="url(#cut-metal)" stroke="url(#cut-pearl)" stroke-width="1.9"/>
    </g>
    <g transform="rotate(225 50 50)" >
    <path d="M41 20L44 6H56L59 20Z" fill="url(#cut-metal)" stroke="url(#cut-pearl)" stroke-width="1.9"/>
    </g>
    <g transform="rotate(270 50 50)" >
    <path d="M41 20L44 6H56L59 20Z" fill="url(#cut-metal)" stroke="url(#cut-pearl)" stroke-width="1.9"/>
    </g>
    <g transform="rotate(315 50 50)" >
    <path d="M41 20L44 6H56L59 20Z" fill="url(#cut-metal)" stroke="url(#cut-pearl)" stroke-width="1.9"/>
    </g>
    <ellipse cx="50" cy="50" rx="32" ry="32" fill="url(#cut-metal)" stroke="url(#cut-pearl)" stroke-width="2.4"/>
    <ellipse cx="50" cy="50" rx="23" ry="23" fill="url(#cut-graphite)" stroke="url(#cut-ice)" stroke-width="3"/>
    <ellipse cx="50" cy="50" rx="13" ry="13" fill="url(#cut-silk)" stroke="url(#cut-pearl)" stroke-width="4.5"/>
    <ellipse cx="48" cy="48" rx="6.7" ry="6.7" fill="url(#cut-graphite)"/>
    </g>
    </g>`,
  suite4: `
    <rect x="1.3" y="1.3" width="97.4" height="97.4" rx="26" fill="url(#cut-graphite)" stroke="url(#cut-metal)" stroke-width="2.1"/>
    <rect x="4" y="4" width="92" height="92" rx="23.5" fill="url(#cut-tile)" stroke="#08080c" stroke-width="1.4"/>
    <path d="M18 6Q22 3 32 3H68Q77 3 83 7" fill="none" stroke="url(#cut-chamfer)" stroke-width="1.4"/>
    <ellipse cx="50" cy="67" rx="46" ry="30" fill="url(#cut-aura)" opacity=".25"/>
    <g transform="translate(8 8) scale(.84)" >
    <path d="M25 15H75L87 46V57H13V46Z" fill="url(#cut-bezel)" stroke="url(#cut-pearl)" stroke-width="4.5"/>
    <path d="M30 22H70" fill="none" stroke="url(#cut-metal)" stroke-width="3"/>
    <rect x="13" y="41" width="74" height="23" rx="8" fill="url(#cut-graphite)" stroke="url(#cut-pearl)" stroke-width="4.2"/>
    <g data-part="led">
    <ellipse cx="73" cy="52" rx="10" ry="10" fill="url(#cut-spot)"/>
    <ellipse cx="73" cy="52" rx="4" ry="4" fill="#95ffce"/>
    </g>
    <g data-part="bar" style="--order:0">
    <rect x="18" y="80" width="6.4" height="8" rx="3" fill="url(#cut-jade)"/>
    </g>
    <g data-part="bar" style="--order:1">
    <rect x="30" y="74" width="6.4" height="14" rx="3" fill="url(#cut-jade)"/>
    </g>
    <g data-part="bar" style="--order:2">
    <rect x="42" y="68" width="6.4" height="20" rx="3" fill="url(#cut-jade)"/>
    </g>
    <rect x="58" y="81" width="25" height="6.5" rx="3" fill="url(#cut-bezel)"/>
    </g>`,
  suite5: `
    <rect x="1.3" y="1.3" width="97.4" height="97.4" rx="26" fill="url(#cut-graphite)" stroke="url(#cut-metal)" stroke-width="2.1"/>
    <rect x="4" y="4" width="92" height="92" rx="23.5" fill="url(#cut-tile)" stroke="#08080c" stroke-width="1.4"/>
    <path d="M18 6Q22 3 32 3H68Q77 3 83 7" fill="none" stroke="url(#cut-chamfer)" stroke-width="1.4"/>
    <ellipse cx="50" cy="67" rx="46" ry="30" fill="url(#cut-aura)" opacity=".25"/>
    <g transform="translate(8 8) scale(.84)" >
    <path d="M13 40H27L48 21Q51 19 51 24V76Q51 81 48 79L27 60H13Z" fill="url(#cut-pearl)" stroke="url(#cut-ice)" stroke-width="2.8"/>
    <path d="M28 41L48 24L47 74L28 59Z" fill="url(#cut-silk)"/>
    <path d="M28 41V59" fill="none" stroke="#fff" stroke-width="2.2"/>
    <g data-part="sound" style="--order:0">
    <path d="M62 34Q77 50 62 66" fill="none" stroke="url(#cut-ice)" stroke-width="6.4"/>
    </g>
    <g data-part="sound" style="--order:1">
    <path d="M75 21Q100 50 75 79" fill="none" stroke="url(#cut-ice)" stroke-width="6.4"/>
    </g>
    </g>`,
  suite6: `
    <rect x="1.3" y="1.3" width="97.4" height="97.4" rx="26" fill="url(#cut-graphite)" stroke="url(#cut-metal)" stroke-width="2.1"/>
    <rect x="4" y="4" width="92" height="92" rx="23.5" fill="url(#cut-tile)" stroke="#08080c" stroke-width="1.4"/>
    <path d="M18 6Q22 3 32 3H68Q77 3 83 7" fill="none" stroke="url(#cut-chamfer)" stroke-width="1.4"/>
    <ellipse cx="50" cy="67" rx="46" ry="30" fill="url(#cut-aura)" opacity=".25"/>
    <g transform="translate(8 8) scale(.84)" >
    <rect x="12" y="12" width="76" height="76" rx="15" fill="url(#cut-globe)" stroke="url(#cut-rim)" stroke-width="2"/>
    <path d="M14 57Q31 36 50 44T85 21V70Q85 86 70 86H28Q14 86 14 71Z" fill="url(#cut-bounce)"/>
    <path d="M14 62Q53 39 86 57V70Q86 86 70 86H28Q14 86 14 71Z" fill="url(#cut-graphite)"/>
    <g transform="translate(27 53)" >
    <g transform="scale(1 0.43)" data-part="eq" style="--order:0">
    <rect x="-3.5" y="-19" width="7" height="38" rx="3.5" fill="url(#cut-ice)"/>
    </g>
    </g>
    <g transform="translate(38.5 53)" >
    <g transform="scale(1 0.82)" data-part="eq" style="--order:1">
    <rect x="-3.5" y="-19" width="7" height="38" rx="3.5" fill="url(#cut-pearl)"/>
    </g>
    </g>
    <g transform="translate(50 53)" >
    <g transform="scale(1 1.2)" data-part="eq" style="--order:2">
    <rect x="-3.5" y="-19" width="7" height="38" rx="3.5" fill="url(#cut-ice)"/>
    </g>
    </g>
    <g transform="translate(61.5 53)" >
    <g transform="scale(1 0.67)" data-part="eq" style="--order:3">
    <rect x="-3.5" y="-19" width="7" height="38" rx="3.5" fill="url(#cut-pearl)"/>
    </g>
    </g>
    <g transform="translate(73 53)" >
    <g transform="scale(1 0.92)" data-part="eq" style="--order:4">
    <rect x="-3.5" y="-19" width="7" height="38" rx="3.5" fill="url(#cut-ice)"/>
    </g>
    </g>
    </g>`,
  suite7: `
    <rect x="1.3" y="1.3" width="97.4" height="97.4" rx="26" fill="url(#cut-graphite)" stroke="url(#cut-metal)" stroke-width="2.1"/>
    <rect x="4" y="4" width="92" height="92" rx="23.5" fill="url(#cut-tile)" stroke="#08080c" stroke-width="1.4"/>
    <path d="M18 6Q22 3 32 3H68Q77 3 83 7" fill="none" stroke="url(#cut-chamfer)" stroke-width="1.4"/>
    <ellipse cx="50" cy="67" rx="46" ry="30" fill="url(#cut-aura)" opacity=".25"/>
    <g transform="translate(8 8) scale(.84)" >
    <g transform="translate(7 7) scale(.86)" >
    <rect x="4" y="12" width="92" height="76" rx="13" fill="url(#cut-graphite)" stroke="url(#cut-rim)" stroke-width="2.2"/>
    <rect x="9" y="18" width="82" height="64" rx="8" fill="#090813" stroke="url(#cut-bezel)" stroke-width="1.4"/>
    <rect x="22" y="21" width="56" height="58" rx="5" fill="url(#cut-lens)" stroke="url(#cut-wing)" stroke-width="1.7"/>
    <rect x="11" y="24" width="6" height="8" rx="1.6" fill="url(#cut-metal)"/>
    <rect x="11" y="39" width="6" height="8" rx="1.6" fill="url(#cut-metal)"/>
    <rect x="11" y="54" width="6" height="8" rx="1.6" fill="url(#cut-metal)"/>
    <rect x="11" y="69" width="6" height="8" rx="1.6" fill="url(#cut-metal)"/>
    <rect x="83" y="24" width="6" height="8" rx="1.6" fill="url(#cut-metal)"/>
    <rect x="83" y="39" width="6" height="8" rx="1.6" fill="url(#cut-metal)"/>
    <rect x="83" y="54" width="6" height="8" rx="1.6" fill="url(#cut-metal)"/>
    <rect x="83" y="69" width="6" height="8" rx="1.6" fill="url(#cut-metal)"/>
    <path d="M4 37V23Q4 13 14 13H28" fill="none" stroke="url(#cut-pearl)" stroke-width="5"/>
    <g transform="translate(100 100) rotate(180)" >
    <path d="M4 37V23Q4 13 14 13H28" fill="none" stroke="url(#cut-pearl)" stroke-width="5"/>
    </g>
    <g data-part="bloom">
    <ellipse cx="50" cy="50" rx="34" ry="34" fill="url(#cut-aura)"/>
    </g>
    <g transform="translate(25 23) scale(.54)" >
    <path d="M28 7Q24 4 21 9V91Q22 96 28 93L93 54Q99 50 93 46Z" fill="url(#cut-pearl)" stroke="#fff" stroke-width="1.8"/>
    <path d="M24 11L46 50L24 89Z" fill="url(#cut-ice)"/>
    <path d="M24 11L92 49L46 50Z" fill="url(#cut-pearl)"/>
    <path d="M24 89L46 50L92 49Z" fill="url(#cut-silk)"/>
    <path d="M25 13L45 49L88 49" fill="none" stroke="#fff" stroke-width="2.4"/>
    <path d="M24 12L49 27L30 23L24 51Z" fill="#fff" opacity=".81"/>
    </g>
    <path d="M34 86H64" fill="none" stroke="url(#cut-chamfer)" stroke-width="1.5"/>
    </g>
    </g>`,
  }
  artwork.dictate = artwork.suite0
  artwork.capture = artwork.suite1
  artwork.search = artwork.suite2
  artwork.settings = artwork.suite3
</script>
<script lang="ts">
  let { name, size = 24, active = false }: { name: string; size?: number; active?: boolean } = $props()
</script>

<svg class="cut {name}" class:active aria-hidden="true" width={size} height={name === 'badge' ? size * 14 / 44 : size}
  viewBox={name === 'badge' ? '0 0 44 14' : '0 0 100 100'} stroke-linecap="round" stroke-linejoin="round">
  {@html artwork[name]}
</svg>

<style>
  .active :global([data-part=sun]) {transform-origin:50px 50px;transform:rotate(18deg)}
  .active :global([data-part=moon]) {transform-origin:50px 50px;transform:rotate(-7deg)}
  .active :global([data-part=vapor]) {animation:vapor 2.1s ease-in-out infinite alternate}
  @keyframes vapor {from {transform:translateX(-3px)} to {transform:translateX(3px)}}
  .cut { display:block; flex:none; overflow:visible }
  .cut :global([data-part]) {transition:transform var(--tempo) cubic-bezier(.21,.94,.25,1.12), opacity var(--tempo)}
  .cut :global(:is([data-part=gear],[data-part=radar])) { transform-origin:50px 50px }
  .cut :global([data-part=lens]) { transform-origin:47px 47px }
  .cut :global([data-part=iris]) { transform-origin:50px 13.6px }
  .cut :global([data-part=clock]) {transform-origin:50px 50px; transform:rotate(84deg)}
  .cut :global([data-part=bloom]) {opacity:.46}
  .cut :global([data-part=sheen]) {opacity:0}
  .cut :global([data-part=glint]) {opacity:.32}
  .cut :global([data-part=led]) {opacity:.68}
  .cut :global([data-part=halo]) {opacity:.41}
  .cut :global([data-part=caustic]) {opacity:.12}
  :global(.light) .cut :global([data-part=petal] path) {stroke:var(--cut-deep); stroke-width:2.4}
  :global(.light) .ears :global(rect) {stroke:var(--cut-deep); stroke-width:1.8}
  .active :global([data-part=arm]) {transform:translate(5.7px,5.7px)}
  .active :global([data-part=glint]) {transform:translate(9px,-1.3px); opacity:1}
  .active :global([data-part=lens]) {transform:rotate(-12deg)}
  .active :global([data-part=reflection]) {transform:translate(12px,-10px)}
  .active :global([data-part=gear]) {transform:rotate(45deg)}
  .active :global([data-part=bloom]) {opacity:1}
  .active :global(:is([data-part=r],[data-part=eq],[data-part=f])) {animation:wave calc(var(--tempo) * 2.1) ease-in-out calc(var(--order) * -127ms) infinite}
  .active :global(:is([data-part=led],[data-part=bar])) {animation:light calc(var(--tempo) * 2.6) ease-in-out calc(var(--order,0) * -140ms) infinite alternate}
  .active :global([data-part=sound]) {animation:spread calc(var(--tempo) * 1.9) ease-in-out infinite alternate}
  .active :global([data-part=petal]) {animation:petals calc(var(--tempo) * 3) ease-in-out infinite alternate}
  .active :global([data-part=radar]) {animation:orbit calc(var(--tempo) * 13.57) linear infinite}
  .active :global([data-part=halo]) {animation:light 635ms ease-in-out 2 alternate}
  .active :global([data-part=caustic]) {animation:glint 1.27s ease-out both}
  .active :global([data-part=sheen]) {animation:sheen 1s ease-in-out both}
  .active :global([data-part=iris]) {animation:lock 357ms ease-out, breathe 1s 357ms ease-in-out infinite alternate}
  .active :global([data-part=clock]) {animation:orbit 60s linear infinite}
  @keyframes orbit {to{rotate:360deg}}
  @keyframes lock {from{rotate:-5deg}}
  @keyframes breathe {from{rotate:-1.55deg}to{rotate:1.55deg}}
  @keyframes wave {0%,100%{scale:1 .68}50%{scale:1 1.15}}
  @keyframes light {from{opacity:.45}to{opacity:1}}
  @keyframes spread {to{translate:calc((1 + var(--order)) * 3px) 0}}
  @keyframes petals {from{translate:5px;opacity:.65}to{translate:-3px;opacity:.98}}
  @keyframes glint {from{translate:-14px}50%{opacity:.72}to{translate:9px}}
  @keyframes sheen {from{transform:translateX(0)}50%{opacity:1}to{transform:translateX(24px)}}
</style>
