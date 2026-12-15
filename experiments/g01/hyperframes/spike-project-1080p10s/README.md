# G01 HyperFrames 1080p30 10s spike project

Minimal local HyperFrames composition implementing
`experiments/g01/render-spec-1080p10s.json` for the S0 G01 renderer feasibility
spike follow-up. Experimental evidence only; not production code and not
importable by production crates.

Mapping from the RenderSpec:

| Spec | Implementation |
|---|---|
| 1920x1080, 30fps, 10.0s, background `#102030` | `#root`, `html`, `body` 1920x1080, root `data-duration="10"`, `data-fps="30"`, background `#102030` |
| title lines `自动视频 · 精确时间` / `Frame 30fps 测试`, x=120, y=150, 108px SimHei, white | `#title` at `left:120px; top:150px; font-size:108px; line-height:1.2; color:#FFFFFF`, two lines via `<br>` |
| mover red 240x120 rect, x 180→1500 over 0..10s linear, y=660 | `#mover` at `top:660px; width:240px; height:120px; background:#E04040`; paused GSAP timeline `fromTo(x:180 → x:1500, duration:10, ease:"none")` |
| overlay black 390x330 at x=1410,y=60, opacity 0.5 | `#overlay` at `left:1410px; top:60px; width:390px; height:330px; background:#000000; opacity:0.5` |
| deterministic seek | `window.__timelines["root"] = gsap.timeline({ paused: true })` |

Assets are local only: GSAP 3.15.0 copied from hyperframes@0.10.46
`dist/vendor/npm/gsap@3.15.0/dist/gsap.min.js` and SimHei copied from the host
`C:/Windows/Fonts/simhei.ttf` (spike-only; proprietary, not redistributable).
No remote images/videos/fonts/scripts, analytics, or AI services are used by
the composition.
