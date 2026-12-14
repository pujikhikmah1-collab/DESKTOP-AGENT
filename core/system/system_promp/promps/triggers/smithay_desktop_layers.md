# Flowork Smithay Desktop Layer Guidelines

Flowork's Smithay desktop uses the Rust `flowork-desktop-hub` for desktop
artwork and hover glows. Canonical assets live in
`core/engine/flowork-desktop-hub/assets/tengah-desktop/`, described by
`manifest.json`.

- Do not recreate Cinnamon, Lapis widgets/cables, Flowork-OS or Flowork-Quantum-Glass themes, the old Python desktop, or the unified theme engine.
- Keep GTK applications on Adwaita; GTK styling is not the desktop artwork.
- There is no desktop theme-generation step. The ISO builder must not copy host `.themes`; it should package the Flowork Smithay compositor and canonical Tengah layers.
- Plymouth splash assets are separate static boot branding and do not define or generate the desktop.
- Keep the network status panel local and lightweight. Do not add crypto, remote feeds, or unrelated system telemetry to desktop startup.
- Preserve alpha hit-testing and the artwork-shaped input region. Redraw only when a layer hover target or sampled network status changes.
- For visual changes, edit the canonical Tengah sprites/manifest and the Rust renderer; do not add an alternate renderer or theme registry.
