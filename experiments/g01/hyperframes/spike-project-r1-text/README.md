# G01 HyperFrames R1 text-probe project

Minimal local HyperFrames composition implementing
`experiments/g01/render-spec-r1-text-probe.json` for the S0 G01 renderer
feasibility spike. Experimental evidence only; not production code and not
importable by production crates.

Mapping from the RenderSpec:

| Spec | Implementation |
|---|---|
| 1920x1080, 30fps, 10.0s, background `#102030` | `#root`, `html`, `body` 1920x1080, root `data-duration="10"`, `data-fps="30"`, background `#102030` |
| `wrap` text x=120,y=150, 72px Noto Sans SC, white, `max_width: 1300` | `#wrap` absolute at `left:120px; top:150px; max-width:1300px; white-space:normal; overflow-wrap:break-word; font-size:72px; line-height:1.2` |
| `emoji` text x=120,y=620, 72px, white | `#emoji` absolute at `left:120px; top:620px`, same fallback text stack |
| `mover` red 240x120 x 180→1500 over 0..10s linear, y=800 | `#mover` GSAP `fromTo(x:180 → x:1500, duration:10, ease:"none")`, `background:#E04040` |
| `overlay` black 390x330 at x=1410,y=560, opacity 0.5 | `#overlay` at `left:1410px; top:560px; width:390px; height:330px; background:#000000; opacity:0.5` |
| deterministic seek | paused GSAP timeline registered as `window.__timelines["root"]`; no text animation |

CSS font stack follows the spec fallback order:
`"Noto Sans SC", "Segoe UI Symbol", "Segoe UI Emoji", sans-serif`.

Local assets (copied from the host; fonts ignored by `.gitignore`):

- `assets/gsap.min.js` — vendored GSAP 3.15.0 (GreenSock Standard License), SHA-256 `92BB9A96476F983D212A2BC4F54C889039C1696DD4461D40A736860938570FBB`.
- `assets/fonts/NotoSansSC-VF.ttf` — SHA-256 `763146584CF0710223441356B4395E279021B0806C196614377A7A0174AE074A`, OFL (license-compatible CJK).
- `assets/fonts/seguisym.ttf` — SHA-256 `A4A35DCC62CD30E1A6C97B695ECEF83E59D2B149E3AF834F6A49F11851D56B37`, Windows Segoe UI Symbol (system font, not redistributable).
- `assets/fonts/seguiemj.ttf` — SHA-256 `451DF9BB5546055AF625FF86AA72695DF43E8E170B4C6C1316FE44E9C7A22F7C`, Windows Segoe UI Emoji (system font, not redistributable).

No remote images/videos/fonts/scripts, analytics, or AI services are used by
the composition.

Auxiliary A/B probes (different font stacks, missing glyphs, emoji ordering)
live in `../r1-text-probes/` so this project keeps exactly one root
`index.html` with `data-composition-id`. See the report for the fallback-order
finding (Segoe UI Symbol before Segoe UI Emoji renders emoji monochrome).
