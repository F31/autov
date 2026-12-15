# G01 font license records

The spike font files themselves are read from the host and are not committed.

- `Noto Sans SC` variable font at `C:/Windows/Fonts/NotoSansSC-VF.ttf`
  (SHA-256 `763146584CF0710223441356B4395E279021B0806C196614377A7A0174AE074A`).
  Upstream is licensed under the SIL Open Font License 1.1; the license text is
  in [NotoSansSC-OFL.txt](NotoSansSC-OFL.txt), fetched from
  <https://raw.githubusercontent.com/google/fonts/main/ofl/notosanssc/OFL.txt>.
  If the font is bundled in a release, the copyright notice and OFL text must be
  included with the distribution.
- `Segoe UI Symbol` (`C:/Windows/Fonts/seguisym.ttf`, SHA-256
  `A4A35DCC62CD30E1A6C97B695ECEF83E59D2B149E3AF834F6A49F11851D56B37`) and
  `Segoe UI Emoji` (`C:/Windows/Fonts/seguiemj.ttf`, SHA-256
  `451DF9BB5546055AF625FF86AA72695DF43E8E170B4C6C1316FE44E9C7A22F7C`)
  are Windows system fallback fonts, used only for the local spike and not
  redistributed. Their fallback availability must be re-evaluated per supported
  host OS before production.
- Earlier 640x360 and 1080p10s spike slices used the Windows system `SimHei`
  (`C:/Windows/Fonts/simhei.ttf`, SHA-256
  `9B1959DB3B3ABEB7EFDAEC26EDF7DFE871A6039DE8D614AF7248575207BE629E`); that
  font is proprietary and must not be bundled or reused for the final product.
