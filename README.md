# Black Hole — Schwarzschild Geodesic Ray-Marcher

[![GitHub Sponsors](https://img.shields.io/github/sponsors/makarov-mm?style=flat&logo=github)](https://github.com/sponsors/makarov-mm)
[![License](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
![Rust](https://img.shields.io/badge/Rust-000000?logo=rust&logoColor=white)
![OpenGL](https://img.shields.io/badge/OpenGL-5586A4?logo=opengl&logoColor=white)
[![LinkedIn](https://img.shields.io/badge/LinkedIn-0A66C2?logo=linkedin&logoColor=white)](https://www.linkedin.com/in/makarov-mm/)
[![Threads](https://img.shields.io/badge/Threads-000000?logo=threads&logoColor=white)](https://www.threads.net/@m.m.makarov)
[![Instagram](https://img.shields.io/badge/Instagram-E4405F?logo=instagram&logoColor=white)](https://www.instagram.com/m.m.makarov/)

A real-time, physically-based black-hole renderer written from scratch in Rust
with raw OpenGL (`glow`). Every pixel traces a photon *backwards* along its bent
path through the curved spacetime around a Schwarzschild black hole. The result
is the now-iconic look: a black shadow ringed by a photon ring, with the
accretion disk lensed up and over the top and under the bottom of the hole — the
far side of the disk folded into view by gravity.

## Screenshot
![Screenshot](screenshot.png)  

## What it does

- **Gravitational lensing.** Light bending is computed by integrating the null
  geodesic, reduced to a central acceleration `a = -1.5 · h² · r / |r|⁵` (with
  the Schwarzschild radius `r_s = 1`), where `h² = |r × v|²` is the conserved
  angular momentum. A second-order leapfrog integrator keeps the shadow edge and
  the lensed images accurate at real-time step counts. Background stars are
  warped around the hole and the disk wraps over itself.
- **Photon ring & shadow.** Rays whose impact parameter drops below the critical
  `b_crit = 3√3/2 · r_s ≈ 2.598` fall through the horizon and return black,
  producing the shadow and the bright ring of nearly-trapped light around it.
- **Accretion disk** from the innermost stable circular orbit (`r = 3 r_s`)
  outward: a luminous mid-plane plus a thick, self-absorbing flow, with
  procedural turbulence, a temperature gradient (blue-white inner, orange rim)
  and Keplerian rotation.
- **Relativistic effects on the disk:** Doppler beaming and blue/redshift from
  the orbital motion (the side rotating toward you is brighter and bluer — the
  signature asymmetry) plus gravitational redshift dimming near the horizon.
- **Relativistic polar jets.** Two optically-thin synchrotron-emitting conical
  outflows are integrated volumetrically along the same bent photon path. The
  approaching jet is Doppler-boosted, the counter-jet is dimmed, and both are
  gravitationally redshifted near the hole.
- **One pass, no geometry.** The whole image is a single fullscreen triangle; the
  fragment shader does all the work. No meshes, no textures, no math crate.

## Build & run

```
cargo run --release
```

Requires Rust 1.88+ (edition 2024). The GL stack is winit 0.30, glutin 0.32 and
glow 0.18. Run it on a machine with real GPU drivers: it asks for OpenGL 3.3
core and falls back to OpenGL ES 3.0; it will not work over Remote Desktop.

## Controls

| Input | Action |
| --- | --- |
| Left-drag | Orbit the camera |
| Mouse wheel | Zoom |
| `Space` | Pause / resume the animation |
| `Up` / `Down` | Ray-march steps — quality vs. speed |
| `R` | Reset view |
| `Esc` | Quit |

The window title shows the current step count and frame rate. Keys are matched
by physical position, so they work with any keyboard layout. While paused, a
frame is drawn only when the view changes.

If it runs slowly, drop the step count with `Down` (default 400). A discrete GPU
handles 600–900 comfortably; lensing quality near the ring improves with steps.

## How it works

A photon is integrated backwards from the eye. At each step the ray feels the
central acceleration above, so straight lines curve near the hole. Three things
can end a ray:

1. it crosses the horizon (`r < r_s`) and is swallowed → black;
2. it escapes to infinity → sample the procedural starfield/nebula along the
   final (bent) direction;
3. the accumulated disk and jet opacity makes everything behind it invisible.

Along the way it crosses the equatorial plane inside the disk annulus →
accumulate the mid-plane emission (with partial transparency, so the lensed far
side shows through), and passes through the thick disk and the jets → add their
emission and absorption over each step.

The step size is adaptive — small near the hole where the path curves hard,
larger farther out, and long strides outside the sphere that encloses the disk
and jets. A camera beyond the escape radius jumps straight to it. If the step
budget runs out, rays that are still able to escape (outgoing outside the photon
sphere, or above the critical impact parameter) get the sky instead of black.

The disk colour combines a radial temperature gradient, procedural turbulence
that rotates differentially (Kepler), gravitational redshift `√(1 − r_s/r)` and a
relativistic Doppler factor `δ = 1 / (γ(1 − β·μ))`, where `β` is the speed of a
circular orbit measured by a static observer, `√(M / (r − 2M))`, and `μ` is the
cosine between the orbital velocity and the photon's local direction of travel.
The frequency ratio `g = √(1 − r_s/r) · δ` shifts the colour and boosts the
brightness as `g^4.2` (bolometric `g⁴`).

Keplerian shear winds any texture up without limit, so a naively rotating disk
turns into aliased rings within minutes. The disk texture is therefore made of
two copies, each advected for at most 20 s, restarted alternately with fresh
random offsets and cross-faded — the swirl looks the same after hours as it does
after seconds.

## Relativistic jet model

The polar jets are deliberately more than a decorative overlay. They are sampled
inside the ray-march loop, so the same Schwarzschild geodesic that bends the
disk and background also passes through the jet volume. This means the apparent
shape changes naturally with camera angle and lensing near the hole.

The model is still a compact real-time approximation, not a full GRMHD
simulation. The assumptions are explicit:

- the black hole is kept Schwarzschild (`r_s = 1`), so the jet axis is imposed as
  a fixed visual spin axis rather than derived from a Kerr metric;
- each jet is a transparent cone along `+Y` / `-Y`, launched just outside the
  horizon and fading with height;
- the plasma has a spine/sheath density profile plus procedural knots and shock
  bands to avoid a sterile smooth cone; the helical pattern drifts outward and
  co-rotates with the disk in both jets;
- the bulk flow moves outward with `β = v/c`, accelerating from about `0.55c`
  near the base to about `0.94c` farther out;
- observed emission uses the same Doppler factor form
  `δ = 1 / (γ(1 − β μ))`, where `μ` is the cosine between the local outflow
  direction and the photon's direction of travel;
- synchrotron-like optically-thin intensity is boosted approximately as
  `δ^(3+α)` with spectral index `α ≈ 0.65`;
- gravitational redshift is approximated by `g_grav = √(1 − r_s/r)`, so emission
  from the compact base is dimmed and reddened;
- the final colour shift uses `g = g_grav · δ`, so the approaching jet becomes
  brighter/bluer and the receding jet becomes dimmer/redder.

In code this lives in `jetSample()` in `src/shaders/blackhole.frag`. During each
ray step the renderer adds a small amount of jet emission and opacity before
advancing the photon. The jets are mostly transparent; opacity is only used to
give the dense base some self-occlusion and to stop infinite accumulation.

Important limitation: because the spacetime is Schwarzschild, this does not
model frame dragging, black-hole spin, Blandford-Znajek launching, magnetic
fields, polarization, or real radiative transfer. A physically deeper version
would need a Kerr geodesic integrator plus GRMHD-derived density, velocity and
magnetic-field data. This implementation is a visually serious relativistic
jet approximation that fits the current single-pass real-time renderer.

## Tuning

All tunables are named constants at the top of `src/shaders/blackhole.frag`:

- **Disk:** `DISK_IN` / `DISK_OUT` (extent), `DISK_H0` / `DISK_H1` (thickness),
  `BETA_MAX` (Doppler `β` cap), `THIN_GAIN` / `VOLUME_GAIN` (emission),
  `VOLUME_OPACITY`, `DISK_SPIN` (texture swirl speed) and `FLOW_PERIOD`
  (how long a texture layer is sheared before it restarts). The temperature
  colours are in `diskSample()` / `diskVolumeSample()`.
- **Jets:** `JET_OPENING` (cone opening, `tan` of the half-angle), `JET_BASE` /
  `JET_TOP` (launch and fade heights), `JET_SPECTRAL_INDEX`, `JET_GAIN` and
  `JET_OPACITY`; the `β` profile is in `jetSample()`.
- **Integrator:** `STEP_SCALE` / `STEP_MAX` (step size) and `ESCAPE`.

In `src/camera.rs`: starting distance, angles and field of view. Camera pitch
near the disk plane gives the most dramatic lensing; elevated angles show the
jet/counter-jet asymmetry more clearly.

## Layout

```
src/
  main.rs                  entry point
  app.rs                   event handling, controls, frame loop
  graphics.rs              window, GL context and surface (winit + glutin)
  render.rs                glow renderer: shader program and the draw call
  camera.rs                orbit camera -> eye + ray basis
  math.rs                  Vec3 (no math crate)
  shaders/fullscreen.vert  fullscreen triangle
  shaders/blackhole.frag   geodesic ray marcher: disk, jets, starfield
```

## Technical notes

- **Raw OpenGL via `glow`** — window/context through `winit` + `glutin`; the
  render is a single fullscreen-triangle fragment shader. No engine.
- **No math/physics/render crates.** Vector maths, the geodesic integrator and
  all shading are hand-written.
- **Rust**, edition 2024.

## License

MIT License

Copyright (c) 2026 Mykhailo Makarov

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## Support

If you found this project interesting or useful, you can support my work:

[![GitHub Sponsors](https://img.shields.io/github/sponsors/makarov-mm?style=flat&logo=github)](https://github.com/sponsors/makarov-mm)
