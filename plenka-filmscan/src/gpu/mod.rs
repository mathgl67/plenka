// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The slow filters on the graphics card (wgpu: Vulkan on Linux and
//! Windows, Metal on macOS, DirectX 12 on Windows; Intel, AMD, Nvidia and
//! Apple alike), for the screen: the guided filter (grain, color noise),
//! the blur (sharpening) and Richardson-Lucy (deblur), in `kernels.wgsl`.
//!
//! [`Gpu`] is an [`Accel`]: a [`crate::Stop`] carrying one has these filters
//! run here, within a small tolerance of the processor's (sums in single
//! precision, in another order). Within the downlevel limits (4 storage
//! buffers, the buffers' largest size): a frame goes in bands of rows,
//! each with the rows around it its filter reads. Any error (too little
//! memory, a lost device) gives None, and the processor's filter runs.
//!
//! The device is its own, not the interface's (egui's): an error here
//! never reaches the window, and the interface may draw through OpenGL,
//! whose limits have no room for these filters.

use crate::stop::Accel;
use std::sync::atomic::{AtomicBool, Ordering};
use wgpu::util::DeviceExt;

/// The kernels, by entry point.
const ENTRIES: [&str; 11] = ["box_h", "box_v", "conv_h", "conv_v", "mul", "guided_a", "guided_b", "a_g_b", "rl_init", "rl_ratio", "rl_update"];

/// Most pixels in a band: its buffers stay within a few hundred megabytes
/// of the card's memory (an integrated card shares the system's).
const BAND_PIXELS: usize = 8 << 20;

/// The graphics card, its kernels ready.
pub struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    layout: wgpu::BindGroupLayout,
    pipes: Vec<wgpu::ComputePipeline>,
    /// Bound where a kernel reads nothing.
    dummy: wgpu::Buffer,
    /// Most pixels in a band (two values per pixel for the deblur's range).
    band: usize,
    name: String,
    /// The filters it runs, by [`FILTERS`]: all until [`Gpu::choose`] has
    /// kept those it runs faster than the processor.
    runs: [AtomicBool; 3],
}

/// The filters the card may run, in the order of [`Gpu::runs`]: the guided
/// filter (grain, color noise), the blur (sharpening), Richardson-Lucy
/// (deblur).
pub const FILTERS: [&str; 3] = ["guided", "blur", "deblur"];

/// Whether an adapter is a real graphics card (not a software one, such as
/// llvmpipe, slower than the processor's own filters) through Vulkan,
/// Metal or DirectX 12.
pub fn usable(info: &wgpu::AdapterInfo) -> bool {
    info.device_type != wgpu::DeviceType::Cpu && wgpu::Backends::PRIMARY.contains(info.backend.into())
}

/// Whether a device's limits have room for the kernels.
fn roomy(limits: &wgpu::Limits) -> bool {
    limits.max_storage_buffers_per_shader_stage >= 4 && limits.max_compute_invocations_per_workgroup >= 256 && limits.max_storage_buffer_binding_size >= 16 << 20
}

/// An adapter's name for the report and the statistics.
pub fn describe(info: &wgpu::AdapterInfo) -> String {
    format!("{} ({:?})", info.name, info.backend)
}

/// The parameters of a kernel (`Params` in `kernels.wgsl`).
#[derive(Clone, Copy, Default)]
struct Params {
    w: u32,
    h: u32,
    r: u32,
    eps: f32,
    max_ratio: f32,
    floor: f32,
}

impl Params {
    fn bytes(&self) -> [u8; 32] {
        let mut b = [0u8; 32];
        let words: [[u8; 4]; 8] = [
            self.w.to_le_bytes(),
            self.h.to_le_bytes(),
            self.r.to_le_bytes(),
            [0; 4],
            self.eps.to_le_bytes(),
            self.max_ratio.to_le_bytes(),
            self.floor.to_le_bytes(),
            [0; 4],
        ];
        for (k, w) in words.iter().enumerate() {
            b[4 * k..4 * k + 4].copy_from_slice(w);
        }
        b
    }
}

/// The rows of a band: those read (`from..to`), and those it gives (`core`).
struct Band {
    from: usize,
    to: usize,
    core: std::ops::Range<usize>,
}

/// `h` rows in bands of at most `rows` rows, each with `margin` rows more
/// on both sides (within the frame). None: not even one row fits.
fn bands(h: usize, margin: usize, rows: usize) -> Option<Vec<Band>> {
    let core = rows.checked_sub(2 * margin).filter(|&c| c > 0)?;
    Some(
        (0..h)
            .step_by(core)
            .map(|c0| {
                let c1 = (c0 + core).min(h);
                Band { from: c0.saturating_sub(margin), to: (c1 + margin).min(h), core: c0..c1 }
            })
            .collect(),
    )
}

impl Gpu {
    /// The kernels on `device`; None if they cannot be made there.
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, name: String) -> Option<Gpu> {
        if !roomy(&device.limits()) {
            return None;
        }
        // Errors are caught by scopes: never a panic (wgpu's default).
        device.on_uncaptured_error(std::sync::Arc::new(|e| eprintln!("plenka: graphics card: {e}")));
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("plenka filters"), source: wgpu::ShaderSource::Wgsl(include_str!("kernels.wgsl").into()) });
        let storage = |binding: u32, read_only: bool| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only }, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let uniform = wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("plenka filters"), entries: &[uniform, storage(1, true), storage(2, true), storage(3, true), storage(4, false)] });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("plenka filters"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let pipes = ENTRIES
            .iter()
            .map(|e| {
                device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(e),
                    layout: Some(&pipeline_layout),
                    module: &module,
                    entry_point: Some(e),
                    compilation_options: Default::default(),
                    cache: None,
                })
            })
            .collect();
        let dummy = device.create_buffer(&wgpu::BufferDescriptor { label: Some("unused"), size: 16, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
        let limits = device.limits();
        let largest = limits.max_storage_buffer_binding_size.min(limits.max_buffer_size) as usize;
        let band = BAND_PIXELS.min(largest / 8);
        if pollster::block_on(scope.pop()).is_some() {
            return None;
        }
        Some(Gpu { device, queue, layout, pipes, dummy, band, name, runs: [(); 3].map(|_| AtomicBool::new(true)) })
    }

    /// A graphics card of its own (the command line, the tests): the most
    /// powerful one, if it is a real one.
    pub fn open() -> Option<Gpu> {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
        desc.backends = wgpu::Backends::from_env().unwrap_or(wgpu::Backends::PRIMARY);
        let instance = wgpu::Instance::new(desc);
        let options = wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::from_env().unwrap_or(wgpu::PowerPreference::HighPerformance), ..Default::default() };
        let adapter = pollster::block_on(instance.request_adapter(&options)).ok()?;
        let info = adapter.get_info();
        if !usable(&info) {
            return None;
        }
        let desc = wgpu::DeviceDescriptor { label: Some("plenka"), required_limits: adapter.limits(), ..Default::default() };
        let (device, queue) = pollster::block_on(adapter.request_device(&desc)).ok()?;
        Gpu::new(device, queue, describe(&info))
    }

    /// Run each filter once on a small frame: the driver's first-use work
    /// (shaders compiled, memory set up) is then done before a render
    /// waits on it. False: they failed, the card is not to be used.
    pub fn warm(&self) -> bool {
        let (w, h) = (512, 512);
        let v: Vec<f32> = (0..w * h).map(|i| (i % 97) as f32 / 97.0).collect();
        let k = [0.25, 0.5, 0.25];
        self.guided(&v, &v, w, h, 2, 0.01).is_some() && self.blur(&v, w, h, &k).is_some() && self.richardson_lucy(&v, &v, &v, w, h, &k, 1, 4.0, 1e-6).is_some()
    }

    /// The card's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Time each filter on the processor and on the card (a frame of 4 Mpx,
    /// the best of three each, in turn), and keep the card for those it
    /// runs at least a tenth faster. Since the processor's filters were
    /// made fast, a processor of many cores often beats the card (the
    /// transfers): the card then runs none. Takes about a second.
    pub fn choose(&self) {
        let (w, h) = (2048, 2048);
        let frame = |seed: usize| -> Vec<f32> { (0..w * h).map(|i| 0.5 + 0.3 * (((i * 2654435761 + seed) % 1000) as f32 / 1000.0 - 0.5) + 0.2 * ((i % w) as f32 / w as f32)).collect() };
        let (i, p) = (frame(1), frame(7));
        let card = crate::stop::Stop::NEVER.with(Some(self as &dyn Accel));
        let filters: [&dyn Fn(crate::stop::Stop); 3] = [
            &|s| drop(crate::filter::guided_until(&i, &p, w, h, 6, 0.0004, s)),
            &|s| drop(crate::sharpen::blur_until(&i, w, h, 2.5, s)),
            &|s| { let _ = crate::deblur::deblur_until(&mut [i.clone()], w, h, 2800.0, 6.0, s); },
        ];
        let time = |f: &dyn Fn(crate::stop::Stop), s: crate::stop::Stop| {
            let t = std::time::Instant::now();
            f(s);
            t.elapsed().as_secs_f64()
        };
        for (k, f) in filters.iter().enumerate() {
            self.runs[k].store(true, Ordering::Relaxed);
            let (mut cpu, mut gpu) = (f64::MAX, f64::MAX);
            for _ in 0..3 {
                cpu = cpu.min(time(*f, crate::stop::Stop::NEVER));
                gpu = gpu.min(time(*f, card));
            }
            self.runs[k].store(gpu < 0.9 * cpu, Ordering::Relaxed);
        }
    }

    /// The filters it runs ([`FILTERS`]' names).
    pub fn runs(&self) -> Vec<&'static str> {
        FILTERS.iter().zip(&self.runs).filter(|(_, r)| r.load(Ordering::Relaxed)).map(|(n, _)| *n).collect()
    }

    fn upload(&self, data: &[f32]) -> wgpu::Buffer {
        self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(data), usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC })
    }

    fn scratch(&self, n: usize) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (n.max(1) * 4) as u64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false })
    }

    /// Kernel `entry` over `p.w` x `p.h`, reading `x`, `y`, `z`, writing `out`.
    fn pass(&self, enc: &mut wgpu::CommandEncoder, entry: &str, p: Params, ins: [Option<&wgpu::Buffer>; 3], out: &wgpu::Buffer) {
        let k = ENTRIES.iter().position(|e| *e == entry).expect("a kernel");
        let params = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &p.bytes(), usage: wgpu::BufferUsages::UNIFORM });
        let [x, y, z] = ins.map(|b| b.unwrap_or(&self.dummy));
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: params.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: x.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: y.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: z.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: out.as_entire_binding() },
            ],
        });
        let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some(entry), timestamp_writes: None });
        cp.set_pipeline(&self.pipes[k]);
        cp.set_bind_group(0, &group, &[]);
        cp.dispatch_workgroups(p.w.div_ceil(16), p.h.div_ceil(16), 1);
    }

    /// Rows `rows` (of a band `w` wide) of `buf`, read back.
    fn read(&self, mut enc: wgpu::CommandEncoder, buf: &wgpu::Buffer, w: usize, rows: std::ops::Range<usize>) -> Option<Vec<f32>> {
        let size = ((rows.end - rows.start) * w * 4) as u64;
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        enc.copy_buffer_to_buffer(buf, (rows.start * w * 4) as u64, &staging, 0, size);
        self.queue.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        staging.map_async(wgpu::MapMode::Read, .., move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(wgpu::PollType::wait_indefinitely()).ok()?;
        rx.recv().ok()?.ok()?;
        let view = staging.get_mapped_range(..).ok()?;
        let out = bytemuck::cast_slice::<u8, f32>(&view).to_vec();
        drop(view);
        staging.unmap();
        Some(out)
    }

    /// `band(rows, w)` on each band of a frame `w` x `h` (`margin` rows
    /// around each), the bands' cores put together; any error: None.
    fn by_bands(&self, w: usize, h: usize, margin: usize, band: impl Fn(&Band) -> Option<Vec<f32>>) -> Option<Vec<f32>> {
        let bands = bands(h, margin, self.band / w.max(1))?;
        let scopes = [self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory), self.device.push_error_scope(wgpu::ErrorFilter::Validation)];
        let mut out = Vec::with_capacity(w * h);
        let mut failed = false;
        for b in bands {
            match band(&b) {
                Some(v) => out.extend(v),
                None => {
                    failed = true;
                    break;
                }
            }
        }
        // Popped in the reverse order.
        let [oom, validation] = scopes;
        let errors = [validation.pop(), oom.pop()].map(pollster::block_on);
        (!failed && errors.iter().all(Option::is_none) && out.len() == w * h).then_some(out)
    }

    /// The box mean of radius `r` of `src` (`w` x `rows`) into `out`, `tmp` between.
    fn box_mean(&self, enc: &mut wgpu::CommandEncoder, p: Params, src: &wgpu::Buffer, tmp: &wgpu::Buffer, out: &wgpu::Buffer) {
        self.pass(enc, "box_h", p, [Some(src), None, None], tmp);
        self.pass(enc, "box_v", p, [Some(tmp), None, None], out);
    }
}

impl Accel for Gpu {
    fn guided(&self, guide: &[f32], src: &[f32], w: usize, h: usize, r: usize, eps: f32) -> Option<Vec<f32>> {
        if !self.runs[0].load(Ordering::Relaxed) {
            return None;
        }
        self.by_bands(w, h, 2 * r, |b| {
            let rows = b.to - b.from;
            let n = w * rows;
            let p = Params { w: w as u32, h: rows as u32, r: r as u32, eps, ..Default::default() };
            let (i, s) = (self.upload(&guide[b.from * w..b.to * w]), self.upload(&src[b.from * w..b.to * w]));
            let [tmp, mi, mp, prod, cip, cii] = [(); 6].map(|_| self.scratch(n));
            let mut enc = self.device.create_command_encoder(&Default::default());
            self.box_mean(&mut enc, p, &i, &tmp, &mi);
            self.box_mean(&mut enc, p, &s, &tmp, &mp);
            self.pass(&mut enc, "mul", p, [Some(&i), Some(&s), None], &prod);
            self.box_mean(&mut enc, p, &prod, &tmp, &cip);
            self.pass(&mut enc, "mul", p, [Some(&i), Some(&i), None], &prod);
            self.box_mean(&mut enc, p, &prod, &tmp, &cii);
            // The slope in `cii`, the offset in `prod`.
            self.pass(&mut enc, "guided_a", p, [Some(&mi), Some(&mp), Some(&cip)], &cii);
            self.pass(&mut enc, "guided_b", p, [Some(&mi), Some(&mp), Some(&cii)], &prod);
            // Their means, then a I + b.
            self.box_mean(&mut enc, p, &cii, &tmp, &mi);
            self.box_mean(&mut enc, p, &prod, &tmp, &mp);
            self.pass(&mut enc, "a_g_b", p, [Some(&mi), Some(&i), Some(&mp)], &cip);
            self.read(enc, &cip, w, b.core.start - b.from..b.core.end - b.from)
        })
    }

    fn blur(&self, v: &[f32], w: usize, h: usize, kernel: &[f32]) -> Option<Vec<f32>> {
        if !self.runs[1].load(Ordering::Relaxed) {
            return None;
        }
        let r = kernel.len() / 2;
        self.by_bands(w, h, r, |b| {
            let rows = b.to - b.from;
            let p = Params { w: w as u32, h: rows as u32, r: r as u32, ..Default::default() };
            let (src, k) = (self.upload(&v[b.from * w..b.to * w]), self.upload(kernel));
            let [tmp, out] = [(); 2].map(|_| self.scratch(w * rows));
            let mut enc = self.device.create_command_encoder(&Default::default());
            self.pass(&mut enc, "conv_h", p, [Some(&src), None, Some(&k)], &tmp);
            self.pass(&mut enc, "conv_v", p, [Some(&tmp), None, Some(&k)], &out);
            self.read(enc, &out, w, b.core.start - b.from..b.core.end - b.from)
        })
    }

    fn richardson_lucy(&self, d: &[f32], lo: &[f32], hi: &[f32], w: usize, h: usize, kernel: &[f32], iterations: usize, max_ratio: f32, floor: f32) -> Option<Vec<f32>> {
        if !self.runs[2].load(Ordering::Relaxed) {
            return None;
        }
        let r = kernel.len() / 2;
        // Each iteration reads two blurs further.
        self.by_bands(w, h, 2 * r * iterations, |b| {
            let rows = b.to - b.from;
            let n = w * rows;
            let p = Params { w: w as u32, h: rows as u32, r: r as u32, max_ratio, floor, ..Default::default() };
            let range: Vec<f32> = (b.from * w..b.to * w).flat_map(|i| [lo[i], hi[i]]).collect();
            let (scan, range, k) = (self.upload(&d[b.from * w..b.to * w]), self.upload(&range), self.upload(kernel));
            let [u, tmp, est, ratio, corr] = [(); 5].map(|_| self.scratch(n));
            let mut enc = self.device.create_command_encoder(&Default::default());
            self.pass(&mut enc, "rl_init", p, [Some(&scan), None, None], &u);
            for _ in 0..iterations {
                // An iteration a submission: no long work the system would
                // take for a hung card.
                self.queue.submit([std::mem::replace(&mut enc, self.device.create_command_encoder(&Default::default())).finish()]);
                self.pass(&mut enc, "conv_h", p, [Some(&u), None, Some(&k)], &tmp);
                self.pass(&mut enc, "conv_v", p, [Some(&tmp), None, Some(&k)], &est);
                self.pass(&mut enc, "rl_ratio", p, [Some(&scan), Some(&est), None], &ratio);
                self.pass(&mut enc, "conv_h", p, [Some(&ratio), None, Some(&k)], &tmp);
                self.pass(&mut enc, "conv_v", p, [Some(&tmp), None, Some(&k)], &corr);
                self.pass(&mut enc, "rl_update", p, [None, Some(&corr), Some(&range)], &u);
            }
            self.read(enc, &u, w, b.core.start - b.from..b.core.end - b.from)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stop::Stop;

    /// A frame of grain and edges, 0..1.
    fn frame(w: usize, h: usize, seed: u32) -> Vec<f32> {
        (0..w * h)
            .map(|i| {
                let (x, y) = ((i % w) as f32, (i / w) as f32);
                let noise = ((i as u32).wrapping_mul(2_654_435_761).wrapping_add(seed) >> 16) as f32 / 65536.0;
                (0.4 + 0.3 * (x / 37.0).sin() * (y / 23.0).cos() + if x > w as f32 / 2.0 { 0.15 } else { 0.0 } + 0.05 * noise).clamp(0.0, 1.0)
            })
            .collect()
    }

    fn largest(a: &[f32], b: &[f32]) -> f32 {
        assert_eq!(a.len(), b.len());
        a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max)
    }

    /// The filters on the graphics card give the processor's values within
    /// 1/1023 (an encoded step of 10 bits), small bands included. Without a
    /// real graphics card, nothing is checked.
    #[test]
    fn gpu_matches_cpu() {
        let Some(mut g) = Gpu::open() else {
            eprintln!("no graphics card: not checked");
            return;
        };
        assert!(g.warm());
        let (w, h) = (1200, 900);
        let (i, p) = (frame(w, h, 1), frame(w, h, 7));
        for band in [g.band, w * 64] {
            g.band = band;
            let on = Stop::NEVER.with(Some(&g));
            let tol = 1.0 / 1023.0;
            let mut seen = Vec::new();
            let cpu = crate::filter::guided_until(&i, &p, w, h, 6, 0.0004, Stop::NEVER).unwrap();
            let gpu = crate::filter::guided_until(&i, &p, w, h, 6, 0.0004, on).unwrap();
            assert!(largest(&cpu, &gpu) < tol, "guided {} ({band})", largest(&cpu, &gpu));
            seen.push(("guided", largest(&cpu, &gpu)));
            let cpu = crate::sharpen::blur_until(&i, w, h, 2.5, Stop::NEVER).unwrap();
            let gpu = crate::sharpen::blur_until(&i, w, h, 2.5, on).unwrap();
            assert!(largest(&cpu, &gpu) < tol, "blur {} ({band})", largest(&cpu, &gpu));
            seen.push(("blur", largest(&cpu, &gpu)));
            let (mut cpu, mut gpu) = (vec![i.clone()], vec![i.clone()]);
            crate::deblur::deblur_until(&mut cpu, w, h, 2540.0, 20.0, Stop::NEVER).unwrap();
            crate::deblur::deblur_until(&mut gpu, w, h, 2540.0, 20.0, on).unwrap();
            assert!(largest(&cpu[0], &gpu[0]) < tol, "deblur {} ({band})", largest(&cpu[0], &gpu[0]));
            seen.push(("deblur", largest(&cpu[0], &gpu[0])));
            let (mut cpu, mut gpu) = (vec![i.clone(), p.clone(), frame(w, h, 3)], vec![i.clone(), p.clone(), frame(w, h, 3)]);
            crate::grain::reduce_until(&mut cpu, w, h, 2400.0, 0.7, 0.8, Stop::NEVER).unwrap();
            crate::grain::reduce_until(&mut gpu, w, h, 2400.0, 0.7, 0.8, on).unwrap();
            for c in 0..3 {
                assert!(largest(&cpu[c], &gpu[c]) < tol, "grain {c} {} ({band})", largest(&cpu[c], &gpu[c]));
                seen.push(("grain", largest(&cpu[c], &gpu[c])));
            }
            eprintln!("{} ({band} pixels a band): largest differences {seen:?}", g.name());
        }
    }

    #[test]
    fn bands_cover_the_rows_once() {
        let b = bands(100, 5, 30).unwrap();
        assert_eq!(b.iter().map(|b| b.core.clone()).collect::<Vec<_>>(), [0..20, 20..40, 40..60, 60..80, 80..100]);
        assert_eq!((b[0].from, b[0].to, b[1].from, b[4].to), (0, 25, 15, 100));
        assert!(bands(100, 15, 30).is_none());
    }

    /// The filters kept on the card (`choose`): those it runs faster than
    /// the processor here, printed; a filter it does not run gives None
    /// (the processor's then works).
    #[test]
    #[ignore]
    fn the_card_keeps_what_it_runs_faster() {
        let Some(g) = Gpu::open() else { return };
        g.choose();
        let runs = g.runs();
        eprintln!("{}: runs {runs:?}", g.name());
        let (w, h) = (64, 64);
        let v = frame(w, h, 1);
        assert_eq!(g.guided(&v, &v, w, h, 2, 0.01).is_some(), runs.contains(&"guided"));
        assert_eq!(g.blur(&v, w, h, &[0.25, 0.5, 0.25]).is_some(), runs.contains(&"blur"));
    }

    /// The time of each filter on the processor and on the graphics card,
    /// on a large frame (30 Mpx), printed.
    #[test]
    #[ignore]
    fn gpu_speed() {
        let Some(g) = Gpu::open() else { return };
        let (w, h) = (6000, 5000);
        let (i, p) = (frame(w, h, 1), frame(w, h, 7));
        let time = |f: &dyn Fn()| {
            let t = std::time::Instant::now();
            f();
            t.elapsed().as_millis()
        };
        for (name, stop) in [("processor", Stop::NEVER), ("graphics card", Stop::NEVER.with(Some(&g)))] {
            let guided = time(&|| drop(crate::filter::guided_until(&i, &p, w, h, 6, 0.0004, stop).unwrap()));
            let blur = time(&|| drop(crate::sharpen::blur_until(&i, w, h, 2.5, stop).unwrap()));
            let deblur = time(&|| crate::deblur::deblur_until(&mut [i.clone()], w, h, 2800.0, 6.0, stop).unwrap());
            let grain = time(&|| crate::grain::reduce_until(&mut [i.clone(), p.clone(), i.clone()], w, h, 2400.0, 0.5, 1.0, stop).unwrap());
            eprintln!("{name}: guided {guided} ms, blur {blur} ms, deblur {deblur} ms, grain with color noise {grain} ms");
        }
        // A tile of the frame view (2048 px and its margins), radius 2.
        let (w, h) = (2100, 2100);
        let (i, p) = (frame(w, h, 1), frame(w, h, 7));
        for (name, stop) in [("processor", Stop::NEVER), ("graphics card", Stop::NEVER.with(Some(&g)))] {
            let guided = time(&|| drop(crate::filter::guided_until(&i, &p, w, h, 2, 0.0004, stop).unwrap()));
            let blur = time(&|| drop(crate::sharpen::blur_until(&i, w, h, 1.0, stop).unwrap()));
            eprintln!("{name}, a tile: guided {guided} ms, blur {blur} ms");
        }
    }
}
