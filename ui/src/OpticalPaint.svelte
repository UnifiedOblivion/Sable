<script lang="ts"></script>
<!-- One gradient library for every Stage and Settings instance. -->
<svg aria-hidden="true" width="0" height="0" style="position:absolute;overflow:hidden">
  <defs>
    <linearGradient id="connector-face" x2=".22" y2="1">
      <stop stop-color="#e7feff"/><stop offset=".3333" stop-color="white"/><stop offset=".6667" stop-color="#d6ceff"/><stop offset="1" stop-color="#9c86fc"/>
    </linearGradient>
    <linearGradient id="connector-plume" x2=".26" y2="1">
      <stop stop-color="#fffdf7"/><stop offset=".25" stop-color="#e0d0ff"/><stop offset=".5" stop-color="#a38aff"/><stop offset=".75" stop-color="#5640b8"/><stop offset="1" stop-color="#191832"/>
    </linearGradient>
    <linearGradient id="cut-gold_cut" x2=".4" y2="1"><stop offset="0" stop-color="#fffce2" stop-opacity="1"/><stop offset="0.25" stop-color="#ffdb88" stop-opacity="1"/><stop offset="0.5" stop-color="#ffad34" stop-opacity="1"/><stop offset="0.75" stop-color="#be5711" stop-opacity="1"/><stop offset="1" stop-color="#ffbb4a" stop-opacity="1"/></linearGradient>
    <radialGradient id="cut-amber_cut" cx="0.33" cy="0.05" r="1"><stop offset="0" stop-color="#cd7213" stop-opacity="1"/><stop offset="0.3333333333333333" stop-color="#763600" stop-opacity="1"/><stop offset="0.6666666666666666" stop-color="#3f1b06" stop-opacity="1"/><stop offset="1" stop-color="#1b0d03" stop-opacity="1"/></radialGradient>
    <linearGradient id="cut-jade_cut" x2=".4" y2="1"><stop offset="0" stop-color="#e0fff7" stop-opacity="1"/><stop offset="0.25" stop-color="#69fbcc" stop-opacity="1"/><stop offset="0.5" stop-color="#16c491" stop-opacity="1"/><stop offset="0.75" stop-color="#076551" stop-opacity="1"/><stop offset="1" stop-color="#5bf1bb" stop-opacity="1"/></linearGradient>
    <radialGradient id="cut-pine_cut" cx="0.32" cy="0.08" r="1"><stop offset="0" stop-color="#148e76" stop-opacity="1"/><stop offset="0.3333333333333333" stop-color="#075544" stop-opacity="1"/><stop offset="0.6666666666666666" stop-color="#05392e" stop-opacity="1"/><stop offset="1" stop-color="#041914" stop-opacity="1"/></radialGradient>
    <radialGradient id="cut-garnet_cut" cx="0.3" cy="0.12" r="1"><stop offset="0" stop-color="#cc234c" stop-opacity="1"/><stop offset="0.3333333333333333" stop-color="#85092f" stop-opacity="1"/><stop offset="0.6666666666666666" stop-color="#580722" stop-opacity="1"/><stop offset="1" stop-color="#280819" stop-opacity="1"/></radialGradient>
    <radialGradient id="cut-heat_cut" cx="0.5" cy="0.5" r="0.5"><stop offset="0" stop-color="#ffd579" stop-opacity="1"/><stop offset="0.5" stop-color="#ffb03d" stop-opacity="0.5882352941176471"/><stop offset="1" stop-color="#ff9300" stop-opacity="0"/></radialGradient>
    <radialGradient id="cut-bloom_cut" cx="0.5" cy="0.5" r="0.5"><stop offset="0" stop-color="#edfff8" stop-opacity="1"/><stop offset="0.5" stop-color="#52ffbf" stop-opacity="0.6196078431372549"/><stop offset="1" stop-color="#08e19c" stop-opacity="0"/></radialGradient>
    <!-- The tile under a provider's mark, as `tiles::brand_tile` has it: glass with its lamp off. -->
    <linearGradient id="cut-tile" x2="0" y2="1"><stop stop-color="#373741"/><stop offset=".5" stop-color="#1d1d24"/><stop offset="1" stop-color="#15151b"/></linearGradient>
    <linearGradient id="cut-lip" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="0" y2="100"><stop stop-color="#fff" stop-opacity=".44"/><stop offset=".22" stop-color="#fff" stop-opacity=".14"/><stop offset=".8" stop-color="#fff" stop-opacity=".07"/><stop offset="1" stop-color="#fff" stop-opacity=".26"/></linearGradient>
    <linearGradient id="cut-sunlit" x2=".35" y2="1">
      <stop stop-color="#fff7b4"/><stop offset=".53" stop-color="#ffc150"/><stop offset="1" stop-color="#f88821"/>
    </linearGradient>
    <radialGradient id="cut-solar" cx=".38" cy=".24" r=".79">
      <stop stop-color="#fffee0"/><stop offset=".32" stop-color="#ffdf72"/><stop offset=".62" stop-color="#ffa327"/><stop offset=".88" stop-color="#e75a12"/><stop offset="1" stop-color="#ffb74e"/>
    </radialGradient>
    <linearGradient id="cut-vapor" x2=".12" y2="1">
      <stop stop-color="#ffffff"/><stop offset=".3" stop-color="#e2f7ff"/><stop offset=".58" stop-color="#b5d1f4"/><stop offset=".86" stop-color="#7686bb"/><stop offset="1" stop-color="var(--cut-light)"/>
    </linearGradient>
    <linearGradient id="cut-water" x2=".42" y2="1">
      <stop stop-color="#e4fbff"/><stop offset=".43" stop-color="#82e0ff"/><stop offset="1" stop-color="#4877df"/>
    </linearGradient>
    <linearGradient id="cut-rim" x2="0.42" y2="1" >
      <stop offset="0" stop-color="#fdfbff" stop-opacity="1"/>
      <stop offset=".14" stop-color="var(--cut-cold)" stop-opacity="1"/>
      <stop offset=".32" stop-color="#a19dbd" stop-opacity="1"/>
      <stop offset=".49" stop-color="#494959" stop-opacity="1"/>
      <stop offset=".61" stop-color="#242233" stop-opacity="1"/>
      <stop offset=".82" stop-color="var(--cut-violet)" stop-opacity="1"/>
      <stop offset="1" stop-color="#fff4e8" stop-opacity="1"/></linearGradient>
    <linearGradient id="cut-graphite" x2="0.34" y2="1" >
      <stop offset="0" stop-color="#777c90" stop-opacity="1"/>
      <stop offset="0.25" stop-color="#292b3e" stop-opacity="1"/>
      <stop offset="0.5" stop-color="#0d0d16" stop-opacity="1"/>
      <stop offset="0.75" stop-color="#0a0911" stop-opacity="1"/>
      <stop offset="1" stop-color="#302c44" stop-opacity="1"/></linearGradient>
    <linearGradient id="cut-bezel" x2="0.25" y2="1" >
      <stop offset="0" stop-color="#d4d7eb" stop-opacity="1"/>
      <stop offset="0.2" stop-color="#5d6176" stop-opacity="1"/>
      <stop offset="0.4" stop-color="#2c2d3d" stop-opacity="1"/>
      <stop offset="0.6" stop-color="#141420" stop-opacity="1"/>
      <stop offset="0.8" stop-color="#08080c" stop-opacity="1"/>
      <stop offset="1" stop-color="#515267" stop-opacity="1"/></linearGradient>
    <linearGradient id="cut-inset" x2="0.26" y2="1" >
      <stop offset="0" stop-color="#040409" stop-opacity="1"/>
      <stop offset="0.5" stop-color="#141423" stop-opacity="1"/>
      <stop offset="1" stop-color="#35334a" stop-opacity="1"/></linearGradient>
    <linearGradient id="cut-chamfer" x2="1" y2="0.16" >
      <stop offset="0" stop-color="#161522" stop-opacity="1"/>
      <stop offset="0.25" stop-color="#6c6b82" stop-opacity="1"/>
      <stop offset="0.5" stop-color="#f7f6ff" stop-opacity="1"/>
      <stop offset="0.75" stop-color="#a4a0c3" stop-opacity="1"/>
      <stop offset="1" stop-color="#303144" stop-opacity="1"/></linearGradient>
    <linearGradient id="cut-pearl" x2="0.25" y2="1" >
      <stop offset="0" stop-color="#fffff8" stop-opacity="1"/>
      <stop offset="0.3333333333333333" stop-color="#fffaff" stop-opacity="1"/>
      <stop offset="0.6666666666666666" stop-color="var(--cut-light)" stop-opacity="1"/>
      <stop offset="1" stop-color="var(--cut-violet)" stop-opacity="1"/></linearGradient>
    <linearGradient id="cut-ice" x2="0.3" y2="1" >
      <stop offset="0" stop-color="var(--cut-cold)" stop-opacity="1"/>
      <stop offset="0.25" stop-color="#fff" stop-opacity="1"/>
      <stop offset="0.5" stop-color="var(--cut-light)" stop-opacity="1"/>
      <stop offset="0.75" stop-color="var(--cut-violet)" stop-opacity="1"/>
      <stop offset="1" stop-color="var(--cut-deep)" stop-opacity="1"/></linearGradient>
    <linearGradient id="cut-silk" x2="0.15" y2="1" >
      <stop offset="0" stop-color="#fff" stop-opacity="1"/>
      <stop offset="0.25" stop-color="var(--cut-light)" stop-opacity="1"/>
      <stop offset="0.5" stop-color="var(--cut-violet)" stop-opacity="1"/>
      <stop offset="0.75" stop-color="var(--cut-deep)" stop-opacity="1"/>
      <stop offset="1" stop-color="#1d153e" stop-opacity="1"/></linearGradient>
    <linearGradient id="cut-wing" x2="0.9" y2="0.72" >
      <stop offset="0" stop-color="var(--cut-light)" stop-opacity="1"/>
      <stop offset="0.3333333333333333" stop-color="var(--cut-violet)" stop-opacity="1"/>
      <stop offset="0.6666666666666666" stop-color="var(--cut-deep)" stop-opacity="1"/>
      <stop offset="1" stop-color="#1a162a" stop-opacity="1"/></linearGradient>
    <linearGradient id="cut-metal" x2="0.63" y2="1" >
      <stop offset="0" stop-color="#fefdff" stop-opacity="1"/>
      <stop offset="0.25" stop-color="#d0cced" stop-opacity="1"/>
      <stop offset="0.5" stop-color="#797992" stop-opacity="1"/>
      <stop offset="0.75" stop-color="#52526b" stop-opacity="1"/>
      <stop offset="1" stop-color="#ddd9f2" stop-opacity="1"/></linearGradient>
    <linearGradient id="cut-rose" x2="0.25" y2="1" >
      <stop offset="0" stop-color="#fff2dd" stop-opacity="1"/>
      <stop offset="0.25" stop-color="#ff9eac" stop-opacity="1"/>
      <stop offset="0.5" stop-color="#ff4066" stop-opacity="1"/>
      <stop offset="0.75" stop-color="#b50930" stop-opacity="1"/>
      <stop offset="1" stop-color="#690d30" stop-opacity="1"/></linearGradient>
    <linearGradient id="cut-ruby" x2="0.82" y2="1" >
      <stop offset="0" stop-color="#ffcfcc" stop-opacity="1"/>
      <stop offset="0.3333333333333333" stop-color="#ff5373" stop-opacity="1"/>
      <stop offset="0.6666666666666666" stop-color="#e00c49" stop-opacity="1"/>
      <stop offset="1" stop-color="#840d2d" stop-opacity="1"/></linearGradient>
    <linearGradient id="cut-shade" x2="0.25" y2="1" >
      <stop offset="0" stop-color="#ffffff" stop-opacity=".58"/>
      <stop offset="0.5" stop-color="#ffffff" stop-opacity=".1"/>
      <stop offset="1" stop-color="#ffffff" stop-opacity="0"/></linearGradient>
    <linearGradient id="cut-shine" x2="0.95" y2="0.21" >
      <stop offset="0" stop-color="#fff" stop-opacity="0"/>
      <stop offset="0.25" stop-color="#fff" stop-opacity=".04"/>
      <stop offset="0.5" stop-color="#fff" stop-opacity=".68"/>
      <stop offset="0.75" stop-color="#fff" stop-opacity=".09"/>
      <stop offset="1" stop-color="#fff" stop-opacity="0"/></linearGradient>
    <linearGradient id="cut-sweep" x2="1" y2="0.5" >
      <stop offset="0" stop-color="#ff95ac" stop-opacity=".04"/>
      <stop offset="0.5" stop-color="#ff3f63" stop-opacity="1"/>
      <stop offset="1" stop-color="#fff6eb" stop-opacity="1"/></linearGradient>
    <radialGradient id="cut-pulse" cx="0.5" cy="0.5" r="0.5">
      <stop offset="0" stop-color="#f52258" stop-opacity=".8"/>
      <stop offset="0.5" stop-color="#ed1749" stop-opacity=".28"/>
      <stop offset="1" stop-color="#ee2142" stop-opacity="0"/></radialGradient>
    <radialGradient id="cut-point" cx="0.5" cy="0.5" r="0.5">
      <stop offset="0" stop-color="#fff" stop-opacity="1"/>
      <stop offset="0.5" stop-color="var(--cut-light)" stop-opacity=".64"/>
      <stop offset="1" stop-color="var(--cut-violet)" stop-opacity="0"/></radialGradient>
    <radialGradient id="cut-spot" cx="0.5" cy="0.5" r="0.5">
      <stop offset="0" stop-color="#fff" stop-opacity="1"/>
      <stop offset="0.5" stop-color="#fff" stop-opacity=".48"/>
      <stop offset="1" stop-color="#fff" stop-opacity="0"/></radialGradient>
    <radialGradient id="cut-redpoint" cx="0.5" cy="0.5" r="0.5">
      <stop offset="0" stop-color="#fff" stop-opacity="1"/>
      <stop offset="0.5" stop-color="#ff516d" stop-opacity=".65"/>
      <stop offset="1" stop-color="#f80f3a" stop-opacity="0"/></radialGradient>
    <radialGradient id="cut-lens" cx="0.28" cy="0.12" r="0.88">
      <stop offset="0" stop-color="#8185a4" stop-opacity="1"/>
      <stop offset="0.3333333333333333" stop-color="#3d3869" stop-opacity="1"/>
      <stop offset="0.6666666666666666" stop-color="#1a1933" stop-opacity="1"/>
      <stop offset="1" stop-color="#090914" stop-opacity="1"/></radialGradient>
  </defs>
</svg>
