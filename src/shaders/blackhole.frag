// Schwarzschild black-hole ray marcher.
//
// Every pixel traces a photon backwards from the eye along its null geodesic.
// Units: Schwarzschild radius r_s = 1, so the horizon is at r = 1, the photon
// sphere at r = 1.5 and the innermost stable circular orbit (ISCO) at r = 3.
// The geodesic is integrated in Binet form as a central acceleration
//     a = -1.5 h^2 r / |r|^5,   h = |r x v| (conserved along the ray).
//
// The #version line (GL 3.3 core or GLES 3.0) is prepended by the renderer.

in vec2 vNdc;
out vec4 fragColor;

uniform vec3 uEye;      // camera position
uniform vec3 uForward;  // unit view direction
uniform vec3 uRight;    // unit right * tan(fov / 2) * aspect
uniform vec3 uUp;       // unit up * tan(fov / 2)
uniform float uTime;    // simulation time, seconds
uniform int uSteps;     // integration steps per ray

const float TAU = 6.28318531;

// ---- Spacetime and integrator ------------------------------------------------
const float RS = 1.0;                  // Schwarzschild radius (event horizon)
const float PHOTON_SPHERE = 1.5;
const float B_CRIT2 = 6.75;            // squared critical impact parameter, (3*sqrt(3)/2)^2
const float ESCAPE = 60.0;             // bending beyond this sphere is neglected
const float STEP_SCALE = 0.09;         // step = STEP_SCALE * r, ...
const float STEP_MAX = 0.5;            // ... at most STEP_MAX inside the medium
const float MIN_TRANSMITTANCE = 0.02;  // a ray this occluded stops

// ---- Accretion disk ----------------------------------------------------------
const float DISK_IN = 3.0;             // inner edge at the ISCO
const float DISK_OUT = 11.0;
const float DISK_H0 = 0.040;           // scale height of the thick flow:
const float DISK_H1 = 0.018;           //   H(r) = DISK_H0 + DISK_H1 * r
const float DISK_SLAB = 3.0 * (DISK_H0 + DISK_H1 * DISK_OUT);  // |y| beyond which it is empty
const float BETA_MAX = 0.86;           // cap on the orbital speed v/c
const float DISK_SPIN = 2.4;           // texture swirl rate per unit Keplerian angular speed
const float FLOW_PERIOD = 20.0;        // seconds each texture layer is advected (see Flow)
const float THIN_GAIN = 1.38;          // emission of the luminous mid-plane
const float VOLUME_GAIN = 0.34;        // emission of the thick flow per unit length
const float VOLUME_OPACITY = 0.105;    // optical depth per unit density and length
const float THIN_NOISE_PERIOD = 20.0;  // noise cells around the ring; integers keep it seamless
const float VOLUME_NOISE_PERIOD = 23.0;

// ---- Polar jets --------------------------------------------------------------
const float JET_BASE = 1.25;           // launch height above the mid-plane
const float JET_TOP = 30.0;
const float JET_NOZZLE = 0.10;         // cone radius at y = 0
const float JET_OPENING = 0.0962890;   // tan(5.5 degrees)
const float JET_EDGE = 1.75;           // sheath extent in cone radii
const float JET_SPECTRAL_INDEX = 0.65; // synchrotron alpha: intensity ~ delta^(3 + alpha)
const float JET_GAIN = 0.72;
const float JET_OPACITY = 0.115;
const float JET_NOISE_PERIOD = 19.0;   // noise cells around the axis

// Sphere enclosing the disk and the jets; outside it rays take long strides.
// JET_TOP + R^2 / (2 JET_TOP) is an upper bound of |(JET_TOP, R)|.
const float JET_RADIUS_MAX = JET_EDGE * (JET_NOZZLE + JET_OPENING * JET_TOP);
const float MEDIUM_RADIUS = JET_TOP + JET_RADIUS_MAX * JET_RADIUS_MAX / (2.0 * JET_TOP);

// ---- Hashing and noise -------------------------------------------------------

float hash12(vec2 p) {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

float hash13(vec3 p) {
    return fract(sin(dot(p, vec3(127.1, 311.7, 74.7))) * 43758.5453);
}

// Wraps an integer-valued x into [0, period), robust to rounding in the division.
float wrap(float x, float period) {
    return x - period * floor((x + 0.5) / period);
}

// Value noise, periodic in x with an integer period.
float noise(vec2 p, float period) {
    vec2 cell = floor(p);
    vec2 f = p - cell;
    vec2 u = f * f * (3.0 - 2.0 * f);
    float x0 = wrap(cell.x, period);
    float x1 = wrap(cell.x + 1.0, period);
    float a = hash12(vec2(x0, cell.y));
    float b = hash12(vec2(x1, cell.y));
    float c = hash12(vec2(x0, cell.y + 1.0));
    float d = hash12(vec2(x1, cell.y + 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// Four octaves of value noise, periodic in x.
float fbm(vec2 p, float period) {
    float sum = 0.0;
    float amplitude = 0.5;
    for (int i = 0; i < 4; ++i) {
        sum += amplitude * noise(p, period);
        p *= 2.0;
        period *= 2.0;
        amplitude *= 0.5;
    }
    return sum;
}

float pow5(float x) {
    float x2 = x * x;
    return x2 * x2 * x;
}

// ---- Shared physics ----------------------------------------------------------

// Gravitational redshift of a static emitter at radius r seen from infinity.
float gravityShift(float r) {
    return sqrt(max(1.0 - RS / r, 0.0));
}

// Doppler factor 1 / (gamma (1 - beta mu)); mu is the cosine between the
// emitter's velocity and the direction the light travels.
float dopplerFactor(float beta, float mu) {
    return sqrt(max(1.0 - beta * beta, 1e-5)) / (1.0 - beta * mu);
}

// Speed of a circular geodesic orbit as measured by a static observer:
// v = sqrt(M / (r - 2M)) with M = r_s / 2, capped for a stable image.
float orbitalBeta(float r) {
    return min(sqrt(0.5 / max(r - RS, 0.05)), BETA_MAX);
}

// Disk tint shifted by the frequency ratio g: redder below 1, bluer above.
vec3 colorShift(float g) {
    return vec3(1.0 / pow(max(g, 0.55), 0.85), 1.0, pow(g, 0.85));
}

// Radial temperature gradient; t runs from 0 at the inner edge to 1 at the rim.
vec3 diskPalette(float t, vec3 inner, vec3 mid, vec3 outer) {
    return mix(mix(inner, mid, smoothstep(0.0, 0.45, t)), outer, smoothstep(0.45, 1.0, t));
}

// ---- Disk texture flow -------------------------------------------------------
// Keplerian rotation shears any texture without limit: within minutes it
// would wind into aliased rings. The disk texture is therefore built from two
// layers, each advected for at most FLOW_PERIOD seconds and then restarted
// with fresh random offsets, cross-faded half a period apart.

struct Flow {
    vec2 age;      // seconds since each layer restarted
    vec2 angle;    // random azimuthal offset of each layer
    vec2 shift;    // random noise offset of each layer
    float weight;  // blend weight of layer 1; 0 when it restarts, 1 when layer 0 does
};

Flow diskFlow(float time) {
    vec2 cycle = time / FLOW_PERIOD + vec2(0.0, 0.5);
    vec2 index = floor(cycle);
    Flow flow;
    flow.age = (cycle - index) * FLOW_PERIOD;
    flow.angle = fract(index * 0.6180340) * TAU;
    flow.shift = fract(index * 0.7548777) * 16.0;
    flow.weight = abs(1.0 - 2.0 * fract(cycle.x));
    return flow;
}

// Swirl phase offsets of both layers at Keplerian angular speed omega. The
// pattern turns towards -phi, the direction of the orbital velocity below.
vec2 flowDrift(Flow flow, float omega) {
    return 2.0 * flow.angle + DISK_SPIN * omega * flow.age;
}

// Cross-fades two independent layers without the contrast dip of a plain mix.
float flowBlend(float a, float b, float w) {
    const float MEAN = 0.5;
    float norm = inversesqrt(w * w + (1.0 - w) * (1.0 - w));
    return max(MEAN + (mix(a, b, w) - MEAN) * norm, 0.0);
}

// ---- Accretion disk ----------------------------------------------------------

// One texture layer of the luminous mid-plane.
float diskLayer(float ang, float r, float drift, float shift) {
    float swirl = 2.0 * ang + drift;
    float bands = 0.5 + 0.5 * sin(3.0 * swirl);
    float n = fbm(vec2(swirl * (THIN_NOISE_PERIOD / (2.0 * TAU)), 0.9 * r + shift), THIN_NOISE_PERIOD);
    return (0.35 + 0.65 * n) * mix(bands, 1.0, 0.5);
}

// Emission (rgb) and opacity (a) of the mid-plane where the ray, travelling
// along v, crosses y = 0.
vec4 diskSample(vec3 hit, vec3 v, Flow flow) {
    float r = length(hit.xz);
    if (r < DISK_IN || r > DISK_OUT) return vec4(0.0);
    float t = (r - DISK_IN) / (DISK_OUT - DISK_IN);
    float ang = atan(hit.z, hit.x);

    vec2 drift = flowDrift(flow, inversesqrt(r * r * r));
    float density = flowBlend(diskLayer(ang, r, drift.x, flow.shift.x),
                              diskLayer(ang, r, drift.y, flow.shift.y), flow.weight);
    density *= pow(1.0 - smoothstep(0.0, 1.0, t), 0.6) + 0.08;  // fades towards the rim
    density *= smoothstep(0.0, 0.10, t);                         // soft inner edge

    vec3 col = diskPalette(t, vec3(0.75, 0.85, 1.05), vec3(1.0, 0.86, 0.55), vec3(1.0, 0.42, 0.16));
    vec3 orbit = vec3(hit.z, 0.0, -hit.x) / r;  // direction of the orbital motion
    vec3 photon = -normalize(v);                // direction the light travels
    float g = clamp(gravityShift(r) * dopplerFactor(orbitalBeta(r), dot(orbit, photon)), 0.24, 2.05);
    vec3 emit = col * colorShift(g) * (density * pow(g, 4.2) * THIN_GAIN);  // bolometric ~ g^4
    return vec4(emit, min(density * 1.18, 1.0) * 0.76);
}

// One texture layer of the thick flow.
float diskVolumeLayer(float ang, float rc, float y, float drift, float shift) {
    float swirl = 2.0 * ang + drift;
    float bands = 0.5 + 0.5 * sin(3.0 * swirl + 2.0 * y);
    float n = fbm(vec2(swirl * (VOLUME_NOISE_PERIOD / (2.0 * TAU)), 0.8 * rc + 1.7 * y + shift),
                  VOLUME_NOISE_PERIOD);
    return (0.30 + 0.70 * n) * mix(bands, 1.0, 0.55);
}

// Emission and opacity of the finite-thickness flow over a ray segment of
// length ds at p (r = |p|). It adds self-absorption and soft, lensed upper and
// lower edges to the thin mid-plane.
vec4 diskVolumeSample(vec3 p, float r, vec3 v, Flow flow, float ds) {
    float y = abs(p.y);
    if (y > DISK_SLAB) return vec4(0.0);
    float rc = length(p.xz);
    if (rc < DISK_IN || rc > DISK_OUT) return vec4(0.0);
    float height = DISK_H0 + DISK_H1 * rc;
    if (y > 3.0 * height) return vec4(0.0);

    float t = (rc - DISK_IN) / (DISK_OUT - DISK_IN);
    float ang = atan(p.z, p.x);
    vec2 drift = flowDrift(flow, inversesqrt(rc * rc * rc));
    float density = exp(-(y * y) / (height * height))
                  * flowBlend(diskVolumeLayer(ang, rc, p.y, drift.x, flow.shift.x),
                              diskVolumeLayer(ang, rc, p.y, drift.y, flow.shift.y), flow.weight);
    density *= pow(1.0 - smoothstep(0.0, 1.0, t), 0.75) + 0.05;
    density *= smoothstep(0.0, 0.10, t) * (1.0 - smoothstep(0.86, 1.0, t));

    vec3 col = diskPalette(t, vec3(0.78, 0.90, 1.15), vec3(1.0, 0.82, 0.48), vec3(0.95, 0.34, 0.12));
    vec3 orbit = vec3(p.z, 0.0, -p.x) / rc;
    vec3 photon = -normalize(v);
    float g = clamp(gravityShift(r) * dopplerFactor(orbitalBeta(rc), dot(orbit, photon)), 0.18, 2.75);
    vec3 emit = col * colorShift(g) * (density * pow(g, 4.2) * ds * VOLUME_GAIN);
    float alpha = min(1.0 - exp(-density * ds * VOLUME_OPACITY), 0.07);
    return vec4(emit, alpha);
}

// ---- Polar jets --------------------------------------------------------------

// Emission and opacity of the optically thin jets over a ray segment of length
// ds at p (r = |p|). The bulk outflow (beta 0.55 -> 0.94) Doppler-boosts the
// approaching jet and dims the counter-jet; the base is gravitationally redshifted.
vec4 jetSample(vec3 p, float r, vec3 v, float time, float ds) {
    float h = abs(p.y);
    if (h < JET_BASE || h > JET_TOP) return vec4(0.0);
    float q = length(p.xz) / (JET_NOZZLE + JET_OPENING * h);  // distance from the axis in cone radii
    if (q > JET_EDGE) return vec4(0.0);

    float launch = smoothstep(1.05, 1.85, h);
    float fade = exp(-h / 22.0);
    float core = exp(-3.4 * q * q);  // dense spine
    float s = (q - 0.88) / 0.34;
    float sheath = 0.60 * exp(-s * s);

    // Helical knots and shock bands drift outwards and co-rotate with the disk (-phi).
    float phi = atan(p.z, p.x);
    float twist = 0.82 * h - JET_NOISE_PERIOD / TAU * phi - mod(1.6 * time, JET_NOISE_PERIOD);
    float knots = 0.40 + 0.60 * fbm(vec2(twist, 0.42 * h - 0.55 * time), JET_NOISE_PERIOD);
    float shock = pow5(0.5 + 0.5 * sin(2.1 * h - 3.5 * time - 2.0 * phi));
    float density = launch * fade * (core + sheath) * (0.55 + 0.45 * knots) * (0.78 + 0.60 * shock);

    vec3 radial = normalize(vec3(p.x + 1e-4, 0.0, p.z));
    vec3 outflow = normalize(vec3(0.0, 0.94 * sign(p.y), 0.0) + radial * (0.55 * JET_OPENING));
    float beta = mix(0.55, 0.94, smoothstep(1.35, 10.0, h));
    float doppler = dopplerFactor(beta, dot(outflow, -normalize(v)));
    float grav = gravityShift(r);
    float g = clamp(grav * doppler, 0.05, 5.0);

    vec3 base = mix(vec3(0.24, 0.52, 1.55), vec3(0.90, 1.05, 1.35), smoothstep(0.0, 1.4, q));
    vec3 emit = base * vec3(1.0 / max(g, 0.35), 1.0, g)
              * (density * grav * pow(doppler, 3.0 + JET_SPECTRAL_INDEX) * ds * JET_GAIN);
    float alpha = min(1.0 - exp(-density * ds * JET_OPACITY), 0.26);
    return vec4(emit, alpha);
}

// ---- Sky ---------------------------------------------------------------------

// Faint nebula plus two layers of procedural stars along a unit direction.
vec3 background(vec3 dir) {
    vec3 col = mix(vec3(0.010, 0.011, 0.020), vec3(0.020, 0.018, 0.035), dir.y * 0.5 + 0.5);
    for (int layer = 0; layer < 2; ++layer) {
        // At most one star per cell of a lattice the direction is scaled into.
        vec3 p = dir * (layer == 0 ? 40.0 : 75.0);
        vec3 cell = floor(p);
        float brightness = hash13(cell + 2.0);
        if (brightness > 0.86) {
            vec3 center = vec3(hash13(cell),
                               hash13(cell + vec3(13.0, 7.0, 19.0)),
                               hash13(cell + vec3(5.0, 23.0, 11.0)));
            float s = (1.0 - smoothstep(0.0, 0.14, length(p - cell - center))) * (brightness - 0.86) / 0.14;
            vec3 tint = mix(vec3(0.7, 0.8, 1.0), vec3(1.0, 0.9, 0.8), hash13(cell + 9.0));
            col += tint * (0.9 * s);
        }
    }
    return col;
}

// ---- Ray marching ------------------------------------------------------------

// Front-to-back compositing of emission (rgb) and opacity (a).
void composite(inout vec3 col, inout float transmittance, vec4 s) {
    col += s.rgb * transmittance;
    transmittance *= 1.0 - s.a;
}

// Traces one photon backwards from the eye. Returns linear RGB.
vec3 trace(vec3 eye, vec3 dir, Flow flow, float time) {
    vec3 p = eye;
    vec3 v = dir;

    // Bending outside ESCAPE is neglected anyway, so a distant camera jumps
    // straight to that sphere, or sees only sky if the ray misses it.
    float pv = dot(p, v);
    float outside = dot(p, p) - ESCAPE * ESCAPE;
    if (outside > 0.0) {
        float disc = pv * pv - outside;
        if (pv >= 0.0 || disc <= 0.0) return background(v);
        p += v * (-pv - sqrt(disc));
    }

    vec3 l = cross(p, v);
    float h2 = dot(l, l);                // squared angular momentum
    float r2 = dot(p, p);
    float r = sqrt(r2);
    float energy = 1.0 - h2 / (r2 * r);  // |v|^2 - h^2 / r^3, i.e. |v|^2 at infinity
    vec3 a = p * (-1.5 * h2 / (r2 * r2 * r));

    vec3 col = vec3(0.0);
    float transmittance = 1.0;
    for (int i = 0; i < uSteps; ++i) {
        if (r < RS) return col;  // swallowed by the horizon
        if (r > ESCAPE && dot(p, v) > 0.0) return col + background(normalize(v)) * transmittance;

        // Short steps where the path bends hard, long strides outside the medium.
        float dt = min(STEP_SCALE * r, max(STEP_MAX, r - MEDIUM_RADIUS));

        if (r < MEDIUM_RADIUS) {
            composite(col, transmittance, diskVolumeSample(p, r, v, flow, dt));
            composite(col, transmittance, jetSample(p, r, v, time, dt));
            if (transmittance < MIN_TRANSMITTANCE) return col;
        }

        // Leapfrog (kick-drift-kick): second order for one force evaluation,
        // which is carried over to the next step.
        vec3 prev = p;
        v += a * (0.5 * dt);
        p += v * dt;
        r2 = dot(p, p);
        r = sqrt(r2);
        a = p * (-1.5 * h2 / (r2 * r2 * r));
        v += a * (0.5 * dt);

        // The luminous mid-plane: sample where the step crosses y = 0.
        if ((prev.y < 0.0) != (p.y < 0.0)) {
            vec3 hit = mix(prev, p, prev.y / (prev.y - p.y));
            composite(col, transmittance, diskSample(hit, v, flow));
            if (transmittance < MIN_TRANSMITTANCE) return col;
        }
    }

    // Out of steps. An outgoing ray outside the photon sphere always escapes,
    // and so does an ingoing one above the critical impact parameter: show
    // them the sky along the current direction rather than black.
    bool escapes = dot(p, v) > 0.0 ? r > PHOTON_SPHERE : h2 > B_CRIT2 * energy;
    return escapes ? col + background(normalize(v)) * transmittance : col;
}

void main() {
    vec3 dir = normalize(uForward + vNdc.x * uRight + vNdc.y * uUp);
    vec3 c = trace(uEye, dir, diskFlow(uTime), uTime);
    c /= c + 1.0;                                    // Reinhard tone mapping
    fragColor = vec4(pow(c, vec3(1.0 / 2.2)), 1.0);  // display gamma
}
