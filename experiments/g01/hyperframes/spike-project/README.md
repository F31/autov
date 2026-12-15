# G01 HyperFrames spike project

Minimal local HyperFrames composition implementing `experiments/g01/render-spec-spike.json`
for the S0 G01 renderer feasibility spike. This directory is experimental evidence only;
it is not production code and must not be imported by production crates.

Mapping from the spike RenderSpec:

| Spec | Implementation |
|---|---|
| 640x360, 30fps, 2.0s, background `#102030` | `#root` and `html/body` 640x360, root `data-duration="2"`, `data-fps="30"`, background `#102030` |
| Font SimHei 36px | `@font-face` serving a local copy of `C:/Windows/Fonts/simhei.ttf` (SHA-256 `9B1959DB3B3ABEB7EFDAEC26EDF7DFE871A6039DE8D614AF7248575207BE629E`); spike-only font, proprietary and not redistributable |
| `title` lines `自动视频 · 精确时间` / `Frame 30fps 测试` at x=40, y=50 | `#title` positioned `left:40px; top:50px; font-size:36px; line-height:1.2; color:#FFFFFF`; Chinese and English on separate block lines |
| `mover` red 80x40 rect, x 60→500 over 0..2s linear, y=220 | `#mover` positioned `top:220px; width:80px; height:40px; background:#E04040`; paused GSAP timeline tween `fromTo(x:60 → x:500, duration:2, ease:"none")` |
| `overlay` black 130x110 at x=470,y=20 opacity 0.5 | `#overlay` positioned `left:470px; top:20px; width:130px; height:110px; background:#000000; opacity:0.5` |
| deterministic seek | `window.__timelines["root"] = gsap.timeline({ paused: true })`, per HyperFrames docs and source conventions |

Assets are local only: GSAP 3.15.0 copied from `hyperframes@0.10.46`
`dist/vendor/npm/gsap@3.15.0/dist/gsap.min.js`, and the spike font copied from the host.
No remote images, video, fonts, scripts, analytics, or AI services are used by the composition.

Neither the GSAP copy nor the SimHei font is committed: GSAP is under the GreenSock
Standard License and SimHei is a proprietary Windows font. After `npm install`, prepare
the local assets with:

```powershell
New-Item -ItemType Directory -Force spike-project/assets/fonts | Out-Null
Copy-Item node_modules/hyperframes/dist/vendor/npm/gsap@3.15.0/dist/gsap.min.js spike-project/assets/gsap.min.js
Copy-Item C:\Windows\Fonts\simhei.ttf spike-project/assets/fonts/simhei.ttf
```

The committed `samples/` frames and the report hashes record the actual spike output.
