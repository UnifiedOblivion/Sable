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
    GitHub: `<use href="#agent-frame"/><g transform="translate(18 18) scale(2.6666666666666665)">
      <path d="M12 .297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113.82-.258.82-.577 0-.285-.01-1.04-.015-2.04-3.338.724-4.042-1.61-4.042-1.61C4.422 18.07 3.633 17.7 3.633 17.7c-1.087-.744.084-.729.084-.729 1.205.084 1.838 1.236 1.838 1.236 1.07 1.835 2.809 1.305 3.495.998.108-.776.417-1.305.76-1.605-2.665-.3-5.466-1.332-5.466-5.93 0-1.31.465-2.38 1.235-3.22-.135-.303-.54-1.523.105-3.176 0 0 1.005-.322 3.3 1.23.96-.267 1.98-.399 3-.405 1.02.006 2.04.138 3 .405 2.28-1.552 3.285-1.23 3.285-1.23.645 1.653.24 2.873.12 3.176.765.84 1.23 1.91 1.23 3.22 0 4.61-2.805 5.625-5.475 5.92.42.36.81 1.096.81 2.22 0 1.606-.015 2.896-.015 3.286 0 .315.21.69.825.57C20.565 22.092 24 17.592 24 12.297c0-6.627-5.373-12-12-12" fill="#ffffff" fill-rule="evenodd"/></g>`,
    Gmail: `<use href="#agent-frame"/><g transform="translate(15.5 15.5) scale(2.875)">
      <path d="M0 5.7 4.36 9V21H1.65A1.64 1.64 0 0 1 0 19.36Z" fill="#4285f4" fill-rule="evenodd"/>
      <path d="M19.64 9 24 5.7v13.66A1.64 1.64 0 0 1 22.36 21h-2.72Z" fill="#34a853" fill-rule="evenodd"/>
      <path d="M4.36 4.63 12 10.36l7.64-5.73v5.46L12 15.82l-7.64-5.73Z" fill="#ea4335" fill-rule="evenodd"/>
      <path d="M19.64 4.63 20.08 4A2.45 2.45 0 0 1 24 5.96v.86l-4.36 3.27Z" fill="#fbbc04" fill-rule="evenodd"/>
      <path d="M0 6.82v-.86A2.45 2.45 0 0 1 3.92 4l.44.63v5.46Z" fill="#c5221f" fill-rule="evenodd"/></g>`,
    Context7: `<use href="#agent-frame"/><g transform="translate(17.5 17.5) scale(2.7083333333333335)">
      <path d="M5 0H19A5 5 0 0 1 24 5V19A5 5 0 0 1 19 24H5A5 5 0 0 1 0 19V5A5 5 0 0 1 5 0Z" fill="#008461" fill-rule="evenodd"/>
      <path d="M4 3H9V4.9H6.1Q8 7 8.1 10.6H6.15Q6.1 7.7 4 5ZM4 21H9V19.1H6.1Q8 17 8.1 13.4H6.15Q6.1 16.3 4 19ZM20 3H15V4.9H17.9Q16 7 15.9 10.6H17.85Q17.9 7.7 20 5ZM20 21H15V19.1H17.9Q16 17 15.9 13.4H17.85Q17.9 16.3 20 19Z" fill="#fff" fill-rule="evenodd"/></g>`,
    Slack: `<use href="#agent-frame"/><g transform="translate(19 19) scale(2.5833333333333335)">
      <path d="M11.2 3a2.75 2.75 0 1 0-2.75 2.75h2.75Z" fill="#36c5f0" fill-rule="evenodd"/>
      <path d="M2.8 6.56H8.65a2.55 2.55 0 0 1 0 5.1H2.8a2.55 2.55 0 0 1 0-5.1Z" fill="#36c5f0" fill-rule="evenodd"/>
      <path d="M11.2 3a2.75 2.75 0 1 0-2.75 2.75h2.75Z" fill="#2eb67d" fill-rule="evenodd" transform="rotate(90 12 12)"/>
      <path d="M2.8 6.56H8.65a2.55 2.55 0 0 1 0 5.1H2.8a2.55 2.55 0 0 1 0-5.1Z" fill="#2eb67d" fill-rule="evenodd" transform="rotate(90 12 12)"/>
      <path d="M11.2 3a2.75 2.75 0 1 0-2.75 2.75h2.75Z" fill="#ecb22e" fill-rule="evenodd" transform="rotate(180 12 12)"/>
      <path d="M2.8 6.56H8.65a2.55 2.55 0 0 1 0 5.1H2.8a2.55 2.55 0 0 1 0-5.1Z" fill="#ecb22e" fill-rule="evenodd" transform="rotate(180 12 12)"/>
      <path d="M11.2 3a2.75 2.75 0 1 0-2.75 2.75h2.75Z" fill="#e01e5a" fill-rule="evenodd" transform="rotate(270 12 12)"/>
      <path d="M2.8 6.56H8.65a2.55 2.55 0 0 1 0 5.1H2.8a2.55 2.55 0 0 1 0-5.1Z" fill="#e01e5a" fill-rule="evenodd" transform="rotate(270 12 12)"/></g>`,
    Discord: `<use href="#agent-frame"/><g transform="translate(15 15) scale(2.9166666666666665)">
      <path d="M20.317 4.3698a19.7913 19.7913 0 00-4.8851-1.5152.0741.0741 0 00-.0785.0371c-.211.3753-.4447.8648-.6083 1.2495-1.8447-.2762-3.68-.2762-5.4868 0-.1636-.3933-.4058-.8742-.6177-1.2495a.077.077 0 00-.0785-.037 19.7363 19.7363 0 00-4.8852 1.515.0699.0699 0 00-.0321.0277C.5334 9.0458-.319 13.5799.0992 18.0578a.0824.0824 0 00.0312.0561c2.0528 1.5076 4.0413 2.4228 5.9929 3.0294a.0777.0777 0 00.0842-.0276c.4616-.6304.8731-1.2952 1.226-1.9942a.076.076 0 00-.0416-.1057c-.6528-.2476-1.2743-.5495-1.8722-.8923a.077.077 0 01-.0076-.1277c.1258-.0943.2517-.1923.3718-.2914a.0743.0743 0 01.0776-.0105c3.9278 1.7933 8.18 1.7933 12.0614 0a.0739.0739 0 01.0785.0095c.1202.099.246.1981.3728.2924a.077.077 0 01-.0066.1276 12.2986 12.2986 0 01-1.873.8914.0766.0766 0 00-.0407.1067c.3604.698.7719 1.3628 1.225 1.9932a.076.076 0 00.0842.0286c1.961-.6067 3.9495-1.5219 6.0023-3.0294a.077.077 0 00.0313-.0552c.5004-5.177-.8382-9.6739-3.5485-13.6604a.061.061 0 00-.0312-.0286zM8.02 15.3312c-1.1825 0-2.1569-1.0857-2.1569-2.419 0-1.3332.9555-2.4189 2.157-2.4189 1.2108 0 2.1757 1.0952 2.1568 2.419 0 1.3332-.9555 2.4189-2.1569 2.4189zm7.9748 0c-1.1825 0-2.1569-1.0857-2.1569-2.419 0-1.3332.9554-2.4189 2.1569-2.4189 1.2108 0 2.1757 1.0952 2.1568 2.419 0 1.3332-.946 2.4189-2.1568 2.4189Z" fill="#8492ff" fill-rule="evenodd"/></g>`,
    Linear: `<use href="#agent-frame"/><g transform="translate(19.5 19.5) scale(2.5416666666666665)">
      <path d="M2.886 4.18A11.982 11.982 0 0 1 11.99 0C18.624 0 24 5.376 24 12.009c0 3.64-1.62 6.903-4.18 9.105L2.887 4.18ZM1.817 5.626l16.556 16.556c-.524.33-1.075.62-1.65.866L.951 7.277c.247-.575.537-1.126.866-1.65ZM.322 9.163l14.515 14.515c-.71.172-1.443.282-2.195.322L0 11.358a12 12 0 0 1 .322-2.195Zm-.17 4.862 9.823 9.824a12.02 12.02 0 0 1-9.824-9.824Z" fill="#b1b6ff" fill-rule="evenodd"/></g>`,
    Notion: `<use href="#agent-frame"/><g transform="translate(20 20) scale(2.5)">
      <path d="M.5 2 17 1l6.6 4.4v16L6 23.4.5 18Z" fill="white" fill-rule="evenodd"/>
      <path d="M4.459 4.208c.746.606 1.026.56 2.428.466l13.215-.793c.28 0 .047-.28-.046-.326L17.86 1.968c-.42-.326-.981-.7-2.055-.607L3.01 2.295c-.466.046-.56.28-.374.466zm.793 3.08v13.904c0 .747.373 1.027 1.214.98l14.523-.84c.841-.046.935-.56.935-1.167V6.354c0-.606-.233-.933-.748-.887l-15.177.887c-.56.047-.747.327-.747.933zm14.337.745c.093.42 0 .84-.42.888l-.7.14v10.264c-.608.327-1.168.514-1.635.514-.748 0-.935-.234-1.495-.933l-4.577-7.186v6.952L12.21 19s0 .84-1.168.84l-3.222.186c-.093-.186 0-.653.327-.746l.84-.233V9.854L7.822 9.76c-.094-.42.14-1.026.793-1.073l3.456-.233 4.764 7.279v-6.44l-1.215-.139c-.093-.514.28-.887.747-.933zM1.936 1.035l13.31-.98c1.634-.14 2.055-.047 3.082.7l4.249 2.986c.7.513.934.653.934 1.213v16.378c0 1.026-.373 1.634-1.68 1.726l-15.458.934c-.98.047-1.448-.093-1.962-.747l-3.129-4.06c-.56-.747-.793-1.306-.793-1.96V2.667c0-.839.374-1.54 1.447-1.632z" fill="#141416" fill-rule="evenodd"/></g>`,
    Calendar: `<use href="#agent-frame"/><g transform="translate(20 20) scale(2.5)">
      <path d="M2 2H21V21H2Z" fill="white" fill-rule="evenodd"/>
      <path d="M0 5V1.8Q0 0 2 0h17v5Z" fill="#4285f4" fill-rule="evenodd"/>
      <path d="M0 5h5v14H0Z" fill="#1967d2" fill-rule="evenodd"/>
      <path d="M0 19h5v5H1.8Q0 24 0 22Z" fill="#188038" fill-rule="evenodd"/>
      <path d="M5 19h14v5H5Z" fill="#34a853" fill-rule="evenodd"/>
      <path d="M19 19h5l-5 5Z" fill="#ea4335" fill-rule="evenodd"/>
      <path d="M19 0h3.2Q24 0 24 2v3h-5Z" fill="#d93025" fill-rule="evenodd"/>
      <path d="M19 5h5v14h-5Z" fill="#fbbc04" fill-rule="evenodd"/>
      <path d="M7.05 8.98Q7.6 7.55 9.3 7.55C11.8 7.55 12.55 10.75 10.24 11.7C12.77 12.35 12.02 16.32 9.28 16.32Q7.4 16.32 6.9 14.6M8.9 11.73h1.15M13.2 9.7 15.65 7.87V16.6" fill="none" fill-rule="evenodd" stroke="#1a73e8" stroke-width="1.4" stroke-linejoin="round" stroke-linecap="round"/></g>`,
    CustomMcp: `<use href="#agent-frame"/><g transform="translate(18 18) scale(2.6666666666666665)">
      <path d="M9 7V2m6 5V2M12 16v5" fill="none" fill-rule="evenodd" transform="rotate(39 12 12)" stroke="url(#connector-face)" stroke-width="2.5" stroke-linejoin="round" stroke-linecap="round"/>
      <path d="M5 7h14v2h-1v3a6 6 0 0 1-12 0V9H5Z" fill="url(#connector-plume)" fill-rule="evenodd" transform="rotate(39 12 12)" stroke="#e5daff" stroke-width="1.1" stroke-linejoin="round" stroke-linecap="round"/>
      <path d="M8 10v2q0 3 3 3" fill="none" fill-rule="evenodd" transform="rotate(39 12 12)" stroke="white" stroke-width="1.2" stroke-linejoin="round" stroke-linecap="round" opacity="0.75"/></g>`,
    Claude: `<use href="#agent-frame"/>
      <path d="m4.7144 15.9555 4.7174-2.6471.079-.2307-.079-.1275h-.2307l-.7893-.0486-2.6956-.0729-2.3375-.0971-2.2646-.1214-.5707-.1215-.5343-.7042.0546-.3522.4797-.3218.686.0608 1.5179.1032 2.2767.1578 1.6514.0972 2.4468.255h.3886l.0546-.1579-.1336-.0971-.1032-.0972L6.973 9.8356l-2.55-1.6879-1.3356-.9714-.7225-.4918-.3643-.4614-.1578-1.0078.6557-.7225.8803.0607.2246.0607.8925.686 1.9064 1.4754 2.4893 1.8336.3643.3035.1457-.1032.0182-.0728-.164-.2733-1.3539-2.4467-1.445-2.4893-.6435-1.032-.17-.6194c-.0607-.255-.1032-.4674-.1032-.7285L6.287.1335 6.6997 0l.9957.1336.419.3642.6192 1.4147 1.0018 2.2282 1.5543 3.0296.4553.8985.2429.8318.091.255h.1579v-.1457l.1275-1.706.2368-2.0947.2307-2.6957.0789-.7589.3764-.9107.7468-.4918.5828.2793.4797.686-.0668.4433-.2853 1.8517-.5586 2.9021-.3643 1.9429h.2125l.2429-.2429.9835-1.3053 1.6514-2.0643.7286-.8196.85-.9046.5464-.4311h1.0321l.759 1.1293-.34 1.1657-1.0625 1.3478-.8804 1.1414-1.2628 1.7-.7893 1.36.0729.1093.1882-.0183 2.8535-.607 1.5421-.2794 1.8396-.3157.8318.3886.091.3946-.3278.8075-1.967.4857-2.3072.4614-3.4364.8136-.0425.0304.0486.0607 1.5482.1457.6618.0364h1.621l3.0175.2247.7892.522.4736.6376-.079.4857-1.2142.6193-1.6393-.3886-3.825-.9107-1.3113-.3279h-.1822v.1093l1.0929 1.0686 2.0035 1.8092 2.5075 2.3314.1275.5768-.3218.4554-.34-.0486-2.2039-1.6575-.85-.7468-1.9246-1.621h-.1275v.17l.4432.6496 2.3436 3.5214.1214 1.0807-.17.3521-.6071.2125-.6679-.1214-1.3721-1.9246L14.38 17.959l-1.1414-1.9428-.1397.079-.674 7.2552-.3156.3703-.7286.2793-.6071-.4614-.3218-.7468.3218-1.4753.3886-1.9246.3157-1.53.2853-1.9004.17-.6314-.0121-.0425-.1397.0182-1.4328 1.9672-2.1796 2.9446-1.7243 1.8456-.4128.164-.7164-.3704.0667-.6618.4008-.5889 2.386-3.0357 1.4389-1.882.929-1.0868-.0062-.1579h-.0546l-6.3385 4.1164-1.1293.1457-.4857-.4554.0608-.7467.2307-.2429 1.9064-1.3114Z" fill-rule="evenodd" fill="#e88962" transform="translate(18 18) scale(2.6666666666666665)"/>`,
    Codex: `<use href="#agent-frame"/>
      <path d="M75.91 73.628V62.232c0-.96.36-1.68 1.199-2.16l22.912-13.194c3.119-1.8 6.838-2.639 10.676-2.639 14.394 0 23.511 11.157 23.511 23.032 0 .839 0 1.799-.12 2.758l-23.752-13.914c-1.439-.84-2.879-.84-4.318 0L75.91 73.627Zm53.499 44.383v-27.23c0-1.68-.72-2.88-2.159-3.719L97.142 69.55l9.836-5.638c.839-.48 1.559-.48 2.399 0l22.912 13.195c6.598 3.839 11.035 11.995 11.035 19.912 0 9.116-5.397 17.513-13.915 20.992v.001Zm-60.577-23.99-9.836-5.758c-.84-.48-1.2-1.2-1.2-2.16v-26.39c0-12.834 9.837-22.55 23.152-22.55 5.039 0 9.716 1.679 13.676 4.678L70.993 55.516c-1.44.84-2.16 2.039-2.16 3.719v34.787-.002Zm21.173 12.234L75.91 98.339V81.546l14.095-7.917 14.094 7.917v16.793l-14.094 7.916Zm9.056 36.467c-5.038 0-9.716-1.68-13.675-4.678l23.631-13.676c1.439-.839 2.159-2.038 2.159-3.718V85.863l9.956 5.757c.84.48 1.2 1.2 1.2 2.16v26.389c0 12.835-9.957 22.552-23.27 22.552v.001Zm-28.43-26.75L47.72 102.778c-6.599-3.84-11.036-11.996-11.036-19.913 0-9.236 5.518-17.513 14.034-20.992v27.35c0 1.68.72 2.879 2.16 3.718l29.989 17.393-9.837 5.638c-.84.48-1.56.48-2.399 0Zm-1.318 19.673c-13.555 0-23.512-10.196-23.512-22.792 0-.959.12-1.919.24-2.879l23.63 13.675c1.44.84 2.88.84 4.32 0l30.108-17.392v11.395c0 .96-.361 1.68-1.2 2.16l-22.912 13.194c-3.119 1.8-6.837 2.639-10.675 2.639Zm29.748 14.274c14.515 0 26.63-10.316 29.39-23.991 13.434-3.479 22.071-16.074 22.071-28.91 0-8.396-3.598-16.553-10.076-22.43.6-2.52.96-5.039.96-7.557 0-17.153-13.915-29.99-29.989-29.99-3.239 0-6.358.48-9.477 1.56-5.398-5.278-12.835-8.637-20.992-8.637-14.515 0-26.63 10.316-29.39 23.991-13.434 3.48-22.07 16.074-22.07 28.91 0 8.396 3.598 16.553 10.075 22.431-.6 2.519-.96 5.038-.96 7.556 0 17.154 13.915 29.989 29.99 29.989 3.238 0 6.357-.479 9.476-1.559 5.397 5.278 12.835 8.637 20.992 8.637Z" fill-rule="evenodd" fill="#fcfcff" transform="translate(2.3966942148760353 2.3966942148760353) scale(0.5289256198347108)"/>`,
    OpenCode: `<use href="#agent-frame"/>
      <path d="M6 4h12v16H6z" fill-rule="evenodd" fill="#8b8995" transform="translate(20 20) scale(2.5)"/>
      <path d="M7 4.8h10v9.6H7z" fill-rule="evenodd" fill="#101017" transform="translate(20 20) scale(2.5)"/>
      <path d="M22 24H2V0h20zM17 4.8H7v14.4h10z" fill-rule="evenodd" fill="#ffffff" transform="translate(20 20) scale(2.5)"/>`,
    Kiro: `<use href="#agent-frame"/>
      <path d="M398.554 818.914C316.315 1001.03 491.477 1046.74 620.672 940.156C658.687 1059.66 801.052 970.473 852.234 877.795C964.787 673.567 919.318 465.357 907.64 422.374C827.637 129.443 427.623 128.946 358.8 423.865C342.651 475.544 342.402 534.18 333.458 595.051C328.986 625.86 325.507 645.488 313.83 677.785C306.873 696.424 297.68 712.819 282.773 740.645C259.915 783.881 269.604 867.113 387.87 823.883L399.051 818.914H398.554Z" fill-rule="evenodd" fill="url(#cut-wing)" transform="translate(-0.375 -0.3333333333333286) scale(0.08333333333333333)"/>
      <path d="M636.123 549.353C603.328 549.353 598.359 510.097 598.359 486.742C598.359 465.623 602.086 448.977 609.293 438.293C615.504 428.852 624.697 424.131 636.123 424.131C647.555 424.131 657.492 428.852 664.447 438.541C672.398 449.474 676.623 466.12 676.623 486.742C676.623 525.998 661.471 549.353 636.375 549.353H636.123Z" fill-rule="evenodd" fill="#150d29" transform="translate(-0.375 -0.3333333333333286) scale(0.08333333333333333)"/>
      <path d="M771.24 549.353C738.445 549.353 733.477 510.097 733.477 486.742C733.477 465.623 737.203 448.977 744.41 438.293C750.621 428.852 759.814 424.131 771.24 424.131C782.672 424.131 792.609 428.852 799.564 438.541C807.516 449.474 811.74 466.12 811.74 486.742C811.74 525.998 796.588 549.353 771.492 549.353H771.24Z" fill-rule="evenodd" fill="#150d29" transform="translate(-0.375 -0.3333333333333286) scale(0.08333333333333333)"/>`,
    Cursor: `<use href="#agent-frame"/>
      <path d="M2 6 12 0 22 6 12 12Z" fill-rule="evenodd" fill="#ffffff" transform="translate(18 18) scale(2.6666666666666665)"/>
      <path d="M2 6 12 12V23L2 17Z" fill-rule="evenodd" fill="#a6a7b3" transform="translate(18 18) scale(2.6666666666666665)"/>
      <path d="M22 6 12 12V23L22 17Z" fill-rule="evenodd" fill="#e7e8ee" transform="translate(18 18) scale(2.6666666666666665)"/>
      <path d="M11.503.131 1.891 5.678a.84.84 0 0 0-.42.726v11.188c0 .3.162.575.42.724l9.609 5.55a1 1 0 0 0 .998 0l9.61-5.55a.84.84 0 0 0 .42-.724V6.404a.84.84 0 0 0-.42-.726L12.497.131a1.01 1.01 0 0 0-.996 0M2.657 6.338h18.55c.263 0 .43.287.297.515L12.23 22.918c-.062.107-.229.064-.229-.06V12.335a.59.59 0 0 0-.295-.51l-9.11-5.257c-.109-.063-.064-.23.061-.23" fill-rule="evenodd" fill="#f8f9ff" transform="translate(18 18) scale(2.6666666666666665)"/>
      <path d="M2.65 6.35H21.46L12 22.86V12Z" fill-rule="evenodd" fill="#111117" transform="translate(18 18) scale(2.6666666666666665)"/>
      <path d="M1.7 6.55 11.98 12.45V23.79L1.7 17.72Z" fill-rule="evenodd" fill="#aaadba" transform="translate(18 18) scale(2.6666666666666665)"/>`,
    T3Code: `<use href="#agent-frame"/>
      <path d="M0 5H12.4V7.7H7.9V19H4.55V7.7H0ZM13.3 5H23.1V7.1L19.9 10.7C22.5 11.1 23.8 12.6 23.8 14.8C23.8 18.2 20.6 19.5 17.9 19.5C15.6 19.5 13.7 18.9 12.6 18.1L13.95 15.55C15.2 16.35 16.2 16.62 17.7 16.62C19.6 16.62 20.44 15.88 20.44 14.68C20.44 13.55 19.48 13.13 17.8 13.13H16.3V11L19.15 7.7H13.3Z" fill-rule="evenodd" fill="#ffffff" transform="translate(16 16) scale(2.8333333333333335)"/>`,
    Orca: `<use href="#agent-frame"/>
      <path d="m 177.81,248.33 c 23.82,-41.3 40.54,-66.85 49.51,-75.67 6.82,-6.7 10.07,-8.74 20.07,-12.54 34.58,-13.17 61.05,-26.79 72.37,-37.24 9.63,-8.89 9.34,-9.01 -23.44,-9.96 -35.72,-1.04 -43.73,0.42 -62.18,11.32 -16.72,9.88 -34.2,30.11 -42.75,49.47 -2.57,5.83 -14.81,44.31 -27.96,87.91 -2.86,9.48 -3.02,11.72 -0.86,11.72 0.44,0 7.3,-11.25 15.23,-25 z m -65.15,-8.32 C 120,239.33 130.5,237.51 136,235.96 c 5.5,-1.55 12.25,-3.14 15,-3.53 2.75,-0.39 5,-0.95 5,-1.25 0,-0.3 2.15,-7.58 4.78,-16.19 8.49,-27.8 12.21,-40.42 21.14,-71.65 4.82,-16.87 11.24,-39.19 14.26,-49.6 5.13,-17.66 5.75,-23.07 2.64,-23.07 -1.85,0 -4.07,6.91 -16.72,52 -21.79,77.66 -20.81,74.74 -26.85,79.72 -7.59,6.26 -25.04,14.83 -36.11,17.73 -17.09,4.49 -33.41,3.87 -53.12,-2.02 -18.57,-5.54 -23.14,-5.8 -33.64,-1.9 -5.88,2.18 -9.86,5.04 -16.72,11.99 -4.95,5.02 -9,10.03 -9,11.13 0,1.75 5.93,2 46.33,1.96 25.48,-0.02 52.33,-0.6 59.67,-1.28 z M 252.7,104.64 c 12.18,-3.49 15.77,-7.9 9.64,-11.84 -10.19,-6.55 -36.2,-1.77 -41.19,7.56 -1.26,2.35 -0.99,3.2 1.68,5.38 2.69,2.19 4.6,2.48 12.54,1.88 5.15,-0.39 12.95,-1.73 17.33,-2.98 z" fill-rule="evenodd" fill="url(#cut-pearl)" transform="translate(10.40891399874451 8.969303201506591) scale(0.23854362837413684)"/>`,
    AgentWorking: `<ellipse cx="50" cy="50" rx="48" ry="48" fill="url(#cut-graphite)" stroke="#070611" stroke-width="4"/>
      <ellipse cx="50" cy="50" rx="45" ry="45" fill="url(#cut-lens)" stroke="url(#cut-rim)" stroke-width="4"/>
      <ellipse cx="50" cy="50" rx="38" ry="38" fill="#100d20" stroke="#05040c" stroke-width="4"/>
      <path d="M13 37C28 1 63 5 77 19C52 10 28 18 13 37Z" fill-rule="evenodd" fill="url(#cut-shine)"/>
      <g data-part="rotor"><path d="M12 58C5 23 44 -5 74 20L64 36C47 22 20 30 12 58Z" fill-rule="evenodd" fill="url(#cut-silk)"/>
      <path d="M12 58C17 25 51 11 74 20L64 36C47 22 20 30 12 58Z" fill-rule="evenodd" fill="url(#cut-ice)"/>
      <path d="M64 36L74 20L55 23Z" fill-rule="evenodd" fill="#f9f4ff"/>
      <path d="M17 43C27 19 55 13 69 20C46 16 28 26 17 43Z" fill-rule="evenodd" fill="#ffffff" opacity="0.87"/>
      <g transform="rotate(180 50 50)"><path d="M12 58C5 23 44 -5 74 20L64 36C47 22 20 30 12 58Z" fill-rule="evenodd" fill="url(#cut-silk)"/>
      <path d="M12 58C17 25 51 11 74 20L64 36C47 22 20 30 12 58Z" fill-rule="evenodd" fill="url(#cut-ice)"/>
      <path d="M64 36L74 20L55 23Z" fill-rule="evenodd" fill="#f9f4ff"/>
      <path d="M17 43C27 19 55 13 69 20C46 16 28 26 17 43Z" fill-rule="evenodd" fill="#ffffff" opacity="0.87"/>
      </g><ellipse cx="72" cy="26" rx="24" ry="24" fill="url(#cut-point)"/>
      <path d="M72 7L76 21L90 26L76 30L72 46L68 31L54 26L68 22Z" fill-rule="evenodd" fill="#ffffff" stroke="#e7daff" stroke-width="1.5"/>
      </g>`,
    AgentWaiting: `<g data-part="heat"><ellipse cx="50" cy="50" rx="77" ry="77" fill="url(#cut-heat_cut)"/>
      </g><path d="M43 3H57L97 43V57L57 97H43L3 57V43Z" fill-rule="evenodd" fill="url(#cut-graphite)" stroke="#080710" stroke-width="5"/>
      <path d="M43 3H57L97 43V57L57 97H43L3 57V43Z" fill-rule="evenodd" fill="url(#cut-gold_cut)" stroke="#ffdc86" stroke-width="2" transform="translate(3 3) scale(0.94)"/>
      <path d="M3 43L43 3H57L41 23L22 42L3 57Z" fill-rule="evenodd" fill="url(#cut-pearl)" opacity="0.68" transform="translate(3 3) scale(0.94)"/>
      <path d="M57 3L97 43V57L77 41Z M3 57L43 97H57L42 77Z" fill-rule="evenodd" fill="#8b3804" opacity="0.8" transform="translate(3 3) scale(0.94)"/>
      <path d="M57 97L97 57L75 68Z" fill-rule="evenodd" fill="#ffdc86" transform="translate(3 3) scale(0.94)"/>
      <path d="M43 3H57L97 43V57L57 97H43L3 57V43Z" fill-rule="evenodd" fill="url(#cut-amber_cut)" stroke="#0a0913" stroke-width="5" transform="translate(10.5 10.5) scale(0.79)"/>
      <path d="M43 3H57L97 43V57L57 97H43L3 57V43Z" fill-rule="evenodd" fill="none" stroke="#ffdc86" stroke-width="1.4" opacity="0.62" transform="translate(14 14) scale(0.72)"/>
      <path d="M14 46L46 14H54L39 30Z" fill-rule="evenodd" fill="#ffffff" opacity="0.26"/>
      <path d="M17 57L47 17H57L31 54Z" fill-rule="evenodd" fill="url(#cut-shine)" opacity="0.16"/>
      <path d="M24 62L46 83H54L76 62L53 86H47Z" fill-rule="evenodd" fill="#ffdc86" opacity="0.7"/>
      <path d="M42 29L50 25L58 29L55 56L50 59L45 56Z M50 63L58 70L50 77L42 70Z" fill-rule="evenodd" fill="none" stroke="#8b3804" stroke-width="3"/>
      <path d="M42 29L50 25L58 29L55 56L50 59L45 56Z M50 63L58 70L50 77L42 70Z" fill-rule="evenodd" fill="url(#cut-pearl)"/>
      <path d="M42 29L50 25L58 29L55 56L50 59L45 56Z M50 63L58 70L50 77L42 70Z" fill-rule="evenodd" fill="#ffdc86" opacity="0.22"/>
      <path d="M42 29L50 25L58 29L55 56L50 59L45 56Z M50 63L58 70L50 77L42 70Z" fill-rule="evenodd" fill="url(#cut-shine)" opacity="0.74" transform="translate(0.5 0.5) scale(0.99)"/>`,
    AgentWaitingMicro: `<g data-part="heat"><ellipse cx="50" cy="50" rx="77" ry="77" fill="url(#cut-heat_cut)"/>
      </g><path d="M43 3H57L97 43V57L57 97H43L3 57V43Z" fill-rule="evenodd" fill="url(#cut-graphite)" stroke="#080710" stroke-width="5"/>
      <path d="M43 3H57L97 43V57L57 97H43L3 57V43Z" fill-rule="evenodd" fill="url(#cut-gold_cut)" stroke="#ffdc86" stroke-width="2" transform="translate(3 3) scale(0.94)"/>
      <path d="M3 43L43 3H57L41 23L22 42L3 57Z" fill-rule="evenodd" fill="url(#cut-pearl)" opacity="0.68" transform="translate(3 3) scale(0.94)"/>
      <path d="M57 3L97 43V57L77 41Z M3 57L43 97H57L42 77Z" fill-rule="evenodd" fill="#8b3804" opacity="0.8" transform="translate(3 3) scale(0.94)"/>
      <path d="M57 97L97 57L75 68Z" fill-rule="evenodd" fill="#ffdc86" transform="translate(3 3) scale(0.94)"/>
      <path d="M43 3H57L97 43V57L57 97H43L3 57V43Z" fill-rule="evenodd" fill="url(#cut-amber_cut)" stroke="#0a0913" stroke-width="5" transform="translate(12 12) scale(0.76)"/>
      <path d="M43 3H57L97 43V57L57 97H43L3 57V43Z" fill-rule="evenodd" fill="none" stroke="#ffdc86" stroke-width="1.4" opacity="0.62" transform="translate(14 14) scale(0.72)"/>
      <path d="M41 27H59L56 56H44Z M50 61L60 70L50 79L40 70Z" fill-rule="evenodd" fill="none" stroke="#8b3804" stroke-width="3"/>
      <path d="M41 27H59L56 56H44Z M50 61L60 70L50 79L40 70Z" fill-rule="evenodd" fill="#ffffff"/>
      <path d="M41 27H59L56 56H44Z M50 61L60 70L50 79L40 70Z" fill-rule="evenodd" fill="#ffdc86" opacity="0.22"/>`,
    AgentCompleted: `<path d="M44 3H56L91 21L96 31V69L91 79L56 97H44L9 79L4 69V31L9 21Z" fill-rule="evenodd" fill="url(#cut-graphite)" stroke="#080710" stroke-width="5"/>
      <path d="M44 3H56L91 21L96 31V69L91 79L56 97H44L9 79L4 69V31L9 21Z" fill-rule="evenodd" fill="url(#cut-jade_cut)" stroke="#97ffdc" stroke-width="2" transform="translate(3 3) scale(0.94)"/>
      <path d="M4 31L9 21L44 3H56L37 22L16 38L4 69Z" fill-rule="evenodd" fill="url(#cut-pearl)" opacity="0.68" transform="translate(3 3) scale(0.94)"/>
      <path d="M56 3L91 21L96 31L78 35Z M4 69L9 79L44 97L30 78Z" fill-rule="evenodd" fill="#025a44" opacity="0.8" transform="translate(3 3) scale(0.94)"/>
      <path d="M56 97L91 79L96 69L68 77Z" fill-rule="evenodd" fill="#97ffdc" transform="translate(3 3) scale(0.94)"/>
      <path d="M44 3H56L91 21L96 31V69L91 79L56 97H44L9 79L4 69V31L9 21Z" fill-rule="evenodd" fill="url(#cut-pine_cut)" stroke="#0a0913" stroke-width="5" transform="translate(10.5 10.5) scale(0.79)"/>
      <path d="M44 3H56L91 21L96 31V69L91 79L56 97H44L9 79L4 69V31L9 21Z" fill-rule="evenodd" fill="none" stroke="#97ffdc" stroke-width="1.4" opacity="0.62" transform="translate(14 14) scale(0.72)"/>
      <path d="M14 33L46 14H54L31 28L15 52Z" fill-rule="evenodd" fill="#ffffff" opacity="0.26"/>
      <path d="M17 57L47 17H57L31 54Z" fill-rule="evenodd" fill="url(#cut-shine)" opacity="0.16"/>
      <path d="M17 66L47 82H53L82 66L52 85H48Z" fill-rule="evenodd" fill="#97ffdc" opacity="0.7"/>
      <path d="M19 51L28 42L43 56L71 28L81 37L44 75Z" fill-rule="evenodd" fill="none" stroke="#025a44" stroke-width="3"/>
      <path d="M19 51L28 42L43 56L71 28L81 37L44 75Z" fill-rule="evenodd" fill="url(#cut-pearl)"/>
      <path d="M19 51L28 42L43 56L71 28L81 37L44 75Z" fill-rule="evenodd" fill="#97ffdc" opacity="0.22"/>
      <path d="M19 51L28 42L43 56L71 28L81 37L44 75Z" fill-rule="evenodd" fill="url(#cut-shine)" opacity="0.74" transform="translate(0.5 0.5) scale(0.99)"/>`,
    AgentCompletedMicro: `<path d="M44 3H56L91 21L96 31V69L91 79L56 97H44L9 79L4 69V31L9 21Z" fill-rule="evenodd" fill="url(#cut-graphite)" stroke="#080710" stroke-width="5"/>
      <path d="M44 3H56L91 21L96 31V69L91 79L56 97H44L9 79L4 69V31L9 21Z" fill-rule="evenodd" fill="url(#cut-jade_cut)" stroke="#97ffdc" stroke-width="2" transform="translate(3 3) scale(0.94)"/>
      <path d="M4 31L9 21L44 3H56L37 22L16 38L4 69Z" fill-rule="evenodd" fill="url(#cut-pearl)" opacity="0.68" transform="translate(3 3) scale(0.94)"/>
      <path d="M56 3L91 21L96 31L78 35Z M4 69L9 79L44 97L30 78Z" fill-rule="evenodd" fill="#025a44" opacity="0.8" transform="translate(3 3) scale(0.94)"/>
      <path d="M56 97L91 79L96 69L68 77Z" fill-rule="evenodd" fill="#97ffdc" transform="translate(3 3) scale(0.94)"/>
      <path d="M44 3H56L91 21L96 31V69L91 79L56 97H44L9 79L4 69V31L9 21Z" fill-rule="evenodd" fill="url(#cut-pine_cut)" stroke="#0a0913" stroke-width="5" transform="translate(12 12) scale(0.76)"/>
      <path d="M44 3H56L91 21L96 31V69L91 79L56 97H44L9 79L4 69V31L9 21Z" fill-rule="evenodd" fill="none" stroke="#97ffdc" stroke-width="1.4" opacity="0.62" transform="translate(14 14) scale(0.72)"/>
      <path d="M16 50L28 38L43 53L71 25L84 37L43 78Z" fill-rule="evenodd" fill="none" stroke="#025a44" stroke-width="3"/>
      <path d="M16 50L28 38L43 53L71 25L84 37L43 78Z" fill-rule="evenodd" fill="#ffffff"/>
      <path d="M16 50L28 38L43 53L71 25L84 37L43 78Z" fill-rule="evenodd" fill="#97ffdc" opacity="0.22"/>`,
    AgentError: `<path d="M30 4H70L96 30V70L70 96H30L4 70V30Z" fill-rule="evenodd" fill="url(#cut-graphite)" stroke="#080710" stroke-width="5"/>
      <path d="M30 4H70L96 30V70L70 96H30L4 70V30Z" fill-rule="evenodd" fill="url(#cut-ruby)" stroke="#ff98a9" stroke-width="2" transform="translate(3 3) scale(0.94)"/>
      <path d="M4 30L30 4H70L37 18L20 36L4 70Z" fill-rule="evenodd" fill="url(#cut-pearl)" opacity="0.68" transform="translate(3 3) scale(0.94)"/>
      <path d="M70 4L96 30V70L78 43Z M4 70L30 96H70L40 80Z" fill-rule="evenodd" fill="#790824" opacity="0.8" transform="translate(3 3) scale(0.94)"/>
      <path d="M70 96L96 70L76 68Z" fill-rule="evenodd" fill="#ff98a9" transform="translate(3 3) scale(0.94)"/>
      <path d="M30 4H70L96 30V70L70 96H30L4 70V30Z" fill-rule="evenodd" fill="url(#cut-garnet_cut)" stroke="#0a0913" stroke-width="5" transform="translate(10.5 10.5) scale(0.79)"/>
      <path d="M30 4H70L96 30V70L70 96H30L4 70V30Z" fill-rule="evenodd" fill="none" stroke="#ff98a9" stroke-width="1.4" opacity="0.62" transform="translate(14 14) scale(0.72)"/>
      <path d="M14 34L34 14H66L34 23L14 51Z" fill-rule="evenodd" fill="#ffffff" opacity="0.26"/>
      <path d="M17 57L47 17H57L31 54Z" fill-rule="evenodd" fill="url(#cut-shine)" opacity="0.16"/>
      <path d="M19 66L36 82H64L81 66L65 85H35Z" fill-rule="evenodd" fill="#ff98a9" opacity="0.7"/>
      <path d="M27 42H73L78 47V53L73 58H27L22 53V47Z" fill-rule="evenodd" fill="none" stroke="#790824" stroke-width="3"/>
      <path d="M27 42H73L78 47V53L73 58H27L22 53V47Z" fill-rule="evenodd" fill="url(#cut-pearl)"/>
      <path d="M27 42H73L78 47V53L73 58H27L22 53V47Z" fill-rule="evenodd" fill="#ff98a9" opacity="0.22"/>
      <path d="M27 42H73L78 47V53L73 58H27L22 53V47Z" fill-rule="evenodd" fill="url(#cut-shine)" opacity="0.74" transform="translate(0.5 0.5) scale(0.99)"/>`,
    AgentErrorMicro: `<path d="M30 4H70L96 30V70L70 96H30L4 70V30Z" fill-rule="evenodd" fill="url(#cut-graphite)" stroke="#080710" stroke-width="5"/>
      <path d="M30 4H70L96 30V70L70 96H30L4 70V30Z" fill-rule="evenodd" fill="url(#cut-ruby)" stroke="#ff98a9" stroke-width="2" transform="translate(3 3) scale(0.94)"/>
      <path d="M4 30L30 4H70L37 18L20 36L4 70Z" fill-rule="evenodd" fill="url(#cut-pearl)" opacity="0.68" transform="translate(3 3) scale(0.94)"/>
      <path d="M70 4L96 30V70L78 43Z M4 70L30 96H70L40 80Z" fill-rule="evenodd" fill="#790824" opacity="0.8" transform="translate(3 3) scale(0.94)"/>
      <path d="M70 96L96 70L76 68Z" fill-rule="evenodd" fill="#ff98a9" transform="translate(3 3) scale(0.94)"/>
      <path d="M30 4H70L96 30V70L70 96H30L4 70V30Z" fill-rule="evenodd" fill="url(#cut-garnet_cut)" stroke="#0a0913" stroke-width="5" transform="translate(12 12) scale(0.76)"/>
      <path d="M30 4H70L96 30V70L70 96H30L4 70V30Z" fill-rule="evenodd" fill="none" stroke="#ff98a9" stroke-width="1.4" opacity="0.62" transform="translate(14 14) scale(0.72)"/>
      <path d="M25 40H75L80 45V55L75 60H25L20 55V45Z" fill-rule="evenodd" fill="none" stroke="#790824" stroke-width="3"/>
      <path d="M25 40H75L80 45V55L75 60H25L20 55V45Z" fill-rule="evenodd" fill="#ffffff"/>
      <path d="M25 40H75L80 45V55L75 60H25L20 55V45Z" fill-rule="evenodd" fill="#ff98a9" opacity="0.22"/>`,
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
  {@html (size <= 20 && artwork[name + 'Micro']) || artwork[name]}
</svg>

<style>
  .active :global([data-part=rotor]) {transform-origin:50px 50px;animation:orbit 2.9s linear infinite}
  :global([data-attention=Quiet]) .cut :global([data-part=heat]) {display:none}
  .cut :global([data-part=heat]) {opacity:.22}
  .active :global([data-part=heat]) {animation:beacon 3.6s ease-in-out infinite}
  @keyframes orbit {to {transform:rotate(360deg)}}
  @keyframes beacon {50% {opacity:.33}}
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
