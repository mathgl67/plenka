// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

// The filters run on the graphics card (`gpu/mod.rs`): one value per
// invocation, over a band of `w` x `h` pixels. Within the downlevel
// limits: four storage buffers (three read, one written), f32 only.

struct Params {
    w: u32,
    h: u32,
    // A window's or a kernel's radius.
    r: u32,
    _pad: u32,
    eps: f32,
    max_ratio: f32,
    floor: f32,
    _pad2: f32,
}

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> x: array<f32>;
@group(0) @binding(2) var<storage, read> y: array<f32>;
@group(0) @binding(3) var<storage, read> z: array<f32>;
@group(0) @binding(4) var<storage, read_write> out: array<f32>;

fn at(id: vec3<u32>) -> i32 {
    if (id.x >= p.w || id.y >= p.h) {
        return -1;
    }
    return i32(id.y * p.w + id.x);
}

// The mean of `x` over the window of side 2r + 1 along the row, what is
// inside it.
@compute @workgroup_size(16, 16)
fn box_h(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = at(id);
    if (i < 0) { return; }
    let a = max(i32(id.x) - i32(p.r), 0);
    let b = min(i32(id.x) + i32(p.r) + 1, i32(p.w));
    let row = i32(id.y * p.w);
    var s = 0.0;
    for (var k = a; k < b; k++) { s += x[row + k]; }
    out[i] = s / f32(b - a);
}

// The same along the column.
@compute @workgroup_size(16, 16)
fn box_v(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = at(id);
    if (i < 0) { return; }
    let a = max(i32(id.y) - i32(p.r), 0);
    let b = min(i32(id.y) + i32(p.r) + 1, i32(p.h));
    var s = 0.0;
    for (var k = a; k < b; k++) { s += x[k * i32(p.w) + i32(id.x)]; }
    out[i] = s / f32(b - a);
}

// The convolution by the kernel `z` (2r + 1 weights) along the row, edges
// clamped.
@compute @workgroup_size(16, 16)
fn conv_h(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = at(id);
    if (i < 0) { return; }
    let row = i32(id.y * p.w);
    var s = 0.0;
    for (var j = 0; j < i32(2u * p.r + 1u); j++) {
        let k = clamp(i32(id.x) + j - i32(p.r), 0, i32(p.w) - 1);
        s += z[j] * x[row + k];
    }
    out[i] = s;
}

// The same along the column.
@compute @workgroup_size(16, 16)
fn conv_v(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = at(id);
    if (i < 0) { return; }
    var s = 0.0;
    for (var j = 0; j < i32(2u * p.r + 1u); j++) {
        let k = clamp(i32(id.y) + j - i32(p.r), 0, i32(p.h) - 1);
        s += z[j] * x[k * i32(p.w) + i32(id.x)];
    }
    out[i] = s;
}

// out = x * y.
@compute @workgroup_size(16, 16)
fn mul(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = at(id);
    if (i < 0) { return; }
    out[i] = x[i] * y[i];
}

// The guided filter's slope: out holds the mean of I², x the mean of I, y
// that of p, z that of I p.
@compute @workgroup_size(16, 16)
fn guided_a(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = at(id);
    if (i < 0) { return; }
    let var_i = max(out[i] - x[i] * x[i], 0.0);
    out[i] = (z[i] - x[i] * y[i]) / (var_i + p.eps);
}

// Its offset: out = mean of p - a mean of I (x the mean of I, y that of
// p, z the slope).
@compute @workgroup_size(16, 16)
fn guided_b(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = at(id);
    if (i < 0) { return; }
    out[i] = y[i] - z[i] * x[i];
}

// out = x * y + z.
@compute @workgroup_size(16, 16)
fn a_g_b(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = at(id);
    if (i < 0) { return; }
    out[i] = x[i] * y[i] + z[i];
}

// Richardson-Lucy's start: out = max(x, floor).
@compute @workgroup_size(16, 16)
fn rl_init(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = at(id);
    if (i < 0) { return; }
    out[i] = max(x[i], p.floor);
}

// The ratio of the scan `x` to the estimate `y`, bounded.
@compute @workgroup_size(16, 16)
fn rl_ratio(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = at(id);
    if (i < 0) { return; }
    out[i] = clamp(max(x[i], p.floor) / max(y[i], p.floor), 1.0 / p.max_ratio, p.max_ratio);
}

// The estimate `out` corrected by `y`, held within the range `z` (low and
// high of each pixel, interleaved).
@compute @workgroup_size(16, 16)
fn rl_update(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = at(id);
    if (i < 0) { return; }
    let c = clamp(y[i], 1.0 / p.max_ratio, p.max_ratio);
    out[i] = clamp(out[i] * c, max(z[2 * i], p.floor), max(z[2 * i + 1], p.floor));
}
