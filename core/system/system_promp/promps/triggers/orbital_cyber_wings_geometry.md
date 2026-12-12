# ORBITAL CYBER WINGS GEOMETRY & SINGLE-SLOT INVARIANTS

## 1. Context & Activation Scope
Active when modifying, styling, or positioning the Flowork OS Orbital Cyber Wings (`cyber_wing.py`) or reactor flanks.

## 2. Mandatory Behavioral Invariants
- **Flank Bounds**: Left wing aligns with Forex Col 0; right wing with Forex Col 7. Vertical span stays between Forex bottom (+18px) and Crypto top (-18px).
- **Zero Bounding Chassis**: Render vector UI directly on transparent canvas (alpha 0). Chassis polygons and compositor drop shadows are forbidden (`DOCK` type hint, picom `shadow-exclude`).
- **Solid High-Contrast Buttons**: Buttons must use solid `#060a10` surface with solid `#182638` border and bold text. Transparent button fills are prohibited.
- **Overlay Pass-Through**: Enforce `overlay.set_overlay_pass_through(content_overlay, True)` so invisible containers do not intercept clicks.
- **Single-Slot & Staggered Reveal**: Each wing hosts 1 app. Reveal animations stagger sequentially across 3 tiers.
- **Desktop Substrate Layering**: Pinned beneath active application windows (`set_keep_below(True)`). Never call `present()` or `set_keep_above(True)`.
- **Zero Text Collisions**: Wing width >= 410px, content width >= 340px. Section headers must be centered with dedicated vertical clearance above stepper buttons. Steppers, labels, and results must never overlap or touch borders.

## 3. Strict Prohibitions
- Never hardcode absolute pixel coordinates or personal home paths.
- Never pop wings above active applications.
- Never draw stepper buttons overlapping text labels.
