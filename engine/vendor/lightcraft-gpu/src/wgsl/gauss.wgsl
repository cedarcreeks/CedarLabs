// Exact separable Gaussian with explicit taps over a one-channel plane (clamped edges); mirrors
// `lightcraft_raster::blur::gaussian_taps` (same taps, same accumulation order).
// P: w, h, r (taps has 2r+1 entries). Bindings: src, taps, dst.

@compute @workgroup_size(16, 16)
fn gauss_h(@builtin(global_invocation_id) g: vec3<u32>) {
    let w = pu(0u);
    let h = pu(1u);
    let r = i32(pu(2u));
    if (g.x >= w || g.y >= h) {
        return;
    }
    let last = i32(w) - 1;
    let row = g.y * w;
    var acc = 0.0;
    for (var k = 0; k <= 2 * r; k++) {
        acc += src[row + u32(clamp(i32(g.x) + k - r, 0, last))] * taps[u32(k)];
    }
    dst[row + g.x] = acc;
}

@compute @workgroup_size(16, 16)
fn gauss_v(@builtin(global_invocation_id) g: vec3<u32>) {
    let w = pu(0u);
    let h = pu(1u);
    let r = i32(pu(2u));
    if (g.x >= w || g.y >= h) {
        return;
    }
    let last = i32(h) - 1;
    var acc = 0.0;
    for (var k = 0; k <= 2 * r; k++) {
        acc += src[u32(clamp(i32(g.y) + k - r, 0, last)) * w + g.x] * taps[u32(k)];
    }
    dst[g.y * w + g.x] = acc;
}

// CedarLabs (T081): the same over three interleaved channels.
@compute @workgroup_size(16, 16)
fn gauss_h3(@builtin(global_invocation_id) g: vec3<u32>) {
    let w = pu(0u);
    let h = pu(1u);
    let r = i32(pu(2u));
    if (g.x >= w || g.y >= h) {
        return;
    }
    let last = i32(w) - 1;
    let row = g.y * w;
    var acc = vec3<f32>(0.0);
    for (var k = 0; k <= 2 * r; k++) {
        let j = 3u * (row + u32(clamp(i32(g.x) + k - r, 0, last)));
        acc += vec3<f32>(src[j], src[j + 1u], src[j + 2u]) * taps[u32(k)];
    }
    let j = 3u * (row + g.x);
    dst[j] = acc.x;
    dst[j + 1u] = acc.y;
    dst[j + 2u] = acc.z;
}

@compute @workgroup_size(16, 16)
fn gauss_v3(@builtin(global_invocation_id) g: vec3<u32>) {
    let w = pu(0u);
    let h = pu(1u);
    let r = i32(pu(2u));
    if (g.x >= w || g.y >= h) {
        return;
    }
    let last = i32(h) - 1;
    var acc = vec3<f32>(0.0);
    for (var k = 0; k <= 2 * r; k++) {
        let j = 3u * (u32(clamp(i32(g.y) + k - r, 0, last)) * w + g.x);
        acc += vec3<f32>(src[j], src[j + 1u], src[j + 2u]) * taps[u32(k)];
    }
    let j = 3u * (g.y * w + g.x);
    dst[j] = acc.x;
    dst[j + 1u] = acc.y;
    dst[j + 2u] = acc.z;
}
