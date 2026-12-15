<script lang="ts"></script>
<!-- One gradient library for every Stage and Settings instance. -->
<svg aria-hidden="true" width="0" height="0" style="position:absolute;overflow:hidden">
  <defs>
    <radialGradient id="cut-solar" cx=".32" cy=".19" r=".87">
      <stop stop-color="#fffee4"/><stop offset=".29" stop-color="#ffe390"/><stop offset=".65" stop-color="#ffae3e"/><stop offset="1" stop-color="#c65722"/>
    </radialGradient>
    <linearGradient id="cut-vapor" x2=".12" y2="1">
      <stop stop-color="#fbfdff"/><stop offset=".31" stop-color="#cde9ff"/><stop offset=".62" stop-color="#8c9dcc"/><stop offset=".89" stop-color="#535584"/><stop offset="1" stop-color="#978ad2"/>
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
    <linearGradient id="cut-bounce" x2="0.95" y2="0.65" >
      <stop offset="0" stop-color="var(--cut-deep)" stop-opacity="1"/>
      <stop offset="0.3333333333333333" stop-color="var(--cut-violet)" stop-opacity="1"/>
      <stop offset="0.6666666666666666" stop-color="var(--cut-hot)" stop-opacity="1"/>
      <stop offset="1" stop-color="#fff2dd" stop-opacity="1"/></linearGradient>
    <linearGradient id="cut-frost" x2="0.82" y2="1" >
      <stop offset="0" stop-color="#ffffff" stop-opacity="1"/>
      <stop offset="0.3333333333333333" stop-color="var(--cut-cold)" stop-opacity="1"/>
      <stop offset="0.6666666666666666" stop-color="var(--cut-light)" stop-opacity="1"/>
      <stop offset="1" stop-color="var(--cut-violet)" stop-opacity="1"/></linearGradient>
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
    <linearGradient id="cut-jade" x2="0" y2="1" >
      <stop offset="0" stop-color="#e0fff7" stop-opacity="1"/>
      <stop offset="0.5" stop-color="#69fbcc" stop-opacity="1"/>
      <stop offset="1" stop-color="#159675" stop-opacity="1"/></linearGradient>
    <radialGradient id="cut-aura" cx="0.5" cy="0.5" r="0.5">
      <stop offset="0" stop-color="var(--cut-violet)" stop-opacity=".75"/>
      <stop offset="0.5" stop-color="var(--cut-violet)" stop-opacity=".27"/>
      <stop offset="1" stop-color="var(--cut-violet)" stop-opacity="0"/></radialGradient>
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
    <radialGradient id="cut-globe" cx="0.31" cy="0.21" r="0.82">
      <stop offset="0" stop-color="var(--cut-light)" stop-opacity="1"/>
      <stop offset="0.25" stop-color="var(--cut-violet)" stop-opacity="1"/>
      <stop offset="0.5" stop-color="var(--cut-deep)" stop-opacity="1"/>
      <stop offset="0.75" stop-color="#171630" stop-opacity="1"/>
      <stop offset="1" stop-color="#080915" stop-opacity="1"/></radialGradient>
    <radialGradient id="cut-lens" cx="0.28" cy="0.12" r="0.88">
      <stop offset="0" stop-color="#8185a4" stop-opacity="1"/>
      <stop offset="0.3333333333333333" stop-color="#3d3869" stop-opacity="1"/>
      <stop offset="0.6666666666666666" stop-color="#1a1933" stop-opacity="1"/>
      <stop offset="1" stop-color="#090914" stop-opacity="1"/></radialGradient>
    <radialGradient id="cut-tile" cx="0.35" cy="0.04" r="0.94">
      <stop offset="0" stop-color="#343441" stop-opacity="1"/>
      <stop offset="0.5" stop-color="#1a1925" stop-opacity="1"/>
      <stop offset="1" stop-color="#0c0c12" stop-opacity="1"/></radialGradient>
  </defs>
</svg>
