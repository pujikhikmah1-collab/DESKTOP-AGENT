# HOLOGRAPHIC 3D CONCAVE COCKPIT FRAME INVARIANTS

## 1. Context & Activation Scope
Active when designing, configuring, or modifying the Center Reactor HUD backdrop, holographic frames, 3D cylindrical perspective curves, anamorphic lens flares, or desktop glassmorphism cockpit layering.

## 2. Mandatory Behavioral Invariants
- **Photorealistic Anamorphic Lens Flares**: The top and bottom curve apices must feature horizontal anamorphic lens flares with white-hot cores (`#ffffff`), wide neon cyan aura beams, radial volumetric halo stars, and light spill diffusing onto the glass.
- **Continuous Breathing Pulse**: Lens flares and laser rims must breathe subtly with live trigonometric phase pulsation (`flare_pulse = 0.90 + 0.10 * sin(phase * 2.2)` and `shimmer = 0.85 + 0.15 * cos(phase * 1.8)`), animated continuously in the event loop.
- **3D Cylindrical Concave Curvature**: Symmetrical cubic Bezier paths where the top edge dips downwards to the center flare apex (`top_dip ≈ 161px`), and the bottom edge arches upwards to the bottom flare apex (`bot_arch ≈ 40px`), with subtle waist side pinch (`side_pinch ≈ 10px`).
- **5-Pass Neon Laser Border**: Multi-pass additive/over bloom passes starting from wide atmospheric cyan aura (22px, alpha 0.06) down to razor specular ice core (1.0px, alpha 0.98).
- **Zero Click Interception**: Decorative frames and lens flares MUST NOT capture mouse pointer events. Input shape masking (`win.input_shape_combine_region`) must strictly confine pointer capture to interactive nodes and radial sectors.

## 3. Strict Prohibitions
- Never render flat, lifeless, single-stroke wireframe polygons without lighting flares and bloom.
- Never block desktop window interactions or underlying clicks through HUD backdrops.
- Never use commit comment `RILIS V.X.Y.Z` (e.g. `RILIS V.1.0.0`) for regular updates (permanently reserved for golden baseline releases).
