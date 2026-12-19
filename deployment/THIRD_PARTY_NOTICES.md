# Third-Party Notices

This deployment package contains third-party open-source Rust crates. The desktop shell depends transitively on the following Mozilla Public License 2.0 components:

| Crate | Version | License | Upstream source |
|---|---:|---|---|
| cssparser | 0.38.0 | MPL-2.0 | https://github.com/servo/rust-cssparser |
| cssparser-macros | 0.7.1 | MPL-2.0 | https://github.com/servo/rust-cssparser |
| dtoa-short | 0.3.5 | MPL-2.0 | https://github.com/upsuper/dtoa-short |
| option-ext | 0.2.0 | MPL-2.0 | https://github.com/soc/option-ext |
| selectors | 0.41.0 | MPL-2.0 | https://github.com/servo/stylo |

The full Mozilla Public License 2.0 text is included in `licenses/MPL-2.0.txt`. The exact locked dependency graph is included as `desktop-cargo.lock`; corresponding crate archives and source are available from https://crates.io and the upstream URLs above. No changes were made to these upstream crates by this project.

The root project license is in `LICENSE`. A CycloneDX SBOM is included as `sbom.cdx.json` and the desktop dependency SBOM is included as `sbom-desktop.cdx.json`.
