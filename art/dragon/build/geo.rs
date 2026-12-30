// Geometry kernel for the dragon build. No crates: `rustc -O --crate-type cdylib geo.rs`.
//   eval_field      signed distance of a small "sculpting program" at many points
//   poisson_sample  variable-radius Poisson-disk picking (scale centres)
//   scale_cells     anisotropic nearest / second-nearest cell lookup (scale pattern)
use std::collections::HashMap;
use std::slice;

pub const STRIDE: usize = 24; // floats per instruction
pub const AUX: usize = 13; // floats per sweep sample: pos3 right3 up3 rx rtop rbot pad

#[inline] fn dot(a: [f32; 3], b: [f32; 3]) -> f32 { a[0]*b[0] + a[1]*b[1] + a[2]*b[2] }
#[inline] fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] { [a[0]-b[0], a[1]-b[1], a[2]-b[2]] }
#[inline] fn len(a: [f32; 3]) -> f32 { dot(a, a).sqrt() }
#[inline] fn v3(s: &[f32], i: usize) -> [f32; 3] { [s[i], s[i+1], s[i+2]] }
#[inline] fn smin(a: f32, b: f32, k: f32) -> f32 {
    if k <= 1e-6 { return a.min(b); }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}
#[inline] fn ell_dist(q: [f32; 3], r: [f32; 3]) -> f32 {
    let a = [q[0]/r[0], q[1]/r[1], q[2]/r[2]];
    let b = [a[0]/r[0], a[1]/r[1], a[2]/r[2]];
    let k0 = len(a);
    let k1 = len(b);
    if k1 < 1e-9 { return -r[0].min(r[1]).min(r[2]); }
    if k0 < 0.35 { return (k0 - 1.0) * r[0].min(r[1]).min(r[2]); }
    k0 * (k0 - 1.0) / k1
}

// instruction: [kind, op, k, group, bound_xyz, bound_r, params...]
// kind 0 round cone  a3 b3 ra rb        kind 1 ellipsoid c3 r3 rot9
// kind 2 sweep       aux_start aux_n    kind 3 merge     src group (into `group`)
// kind 5 polyline   aux_start aux_n (round, radius per sample)
// kind 4 almond      c3 rot9 half_w up lo depth
// op 0 union, 1 subtract, 2 intersect, 3 bump: f -= amp*exp(-(d/w)^2) (amp in p[14], w in p[15])
fn prim(ins: &[f32], aux: &[f32], p: [f32; 3]) -> f32 {
    let q = &ins[8..];
    match ins[0] as i32 {
        0 => {
            let a = v3(q, 0); let b = v3(q, 3);
            let (ra, rb) = (q[6], q[7]);
            let ba = sub(b, a); let pa = sub(p, a);
            let l2 = dot(ba, ba).max(1e-12);
            let l = l2.sqrt();
            // shift the parameter so the surface is a true cone tangent to both spheres
            let sn = ((ra - rb) / l).clamp(-0.98, 0.98);
            let cs = (1.0 - sn * sn).sqrt();
            let y = dot(pa, ba) / l;
            let x = (dot(pa, pa) - y * y).max(0.0).sqrt();
            let t = ((y + x * sn / cs) / l).clamp(0.0, 1.0);
            let c = [a[0]+ba[0]*t, a[1]+ba[1]*t, a[2]+ba[2]*t];
            len(sub(p, c)) - (ra + (rb - ra) * t)
        }
        1 => {
            let d = sub(p, v3(q, 0));
            let r = v3(q, 3);
            ell_dist([dot(d, v3(q, 6)), dot(d, v3(q, 9)), dot(d, v3(q, 12))], r)
        }
        2 => {
            let s = q[0] as usize; let n = q[1] as usize;
            let mut best = f32::MAX; let mut bi = 0; let mut bt = 0.0;
            for i in 0..n - 1 {
                let a = v3(aux, (s + i) * AUX); let b = v3(aux, (s + i + 1) * AUX);
                let ba = sub(b, a); let pa = sub(p, a);
                let t = (dot(pa, ba) / dot(ba, ba).max(1e-12)).clamp(0.0, 1.0);
                let e = sub(pa, [ba[0]*t, ba[1]*t, ba[2]*t]);
                let d = dot(e, e);
                if d < best { best = d; bi = i; bt = t; }
            }
            let ia = (s + bi) * AUX; let ib = ia + AUX;
            let mx = |j: usize| aux[ia + j] + (aux[ib + j] - aux[ia + j]) * bt;
            let c = [mx(0), mx(1), mx(2)];
            let nrm = |v: [f32; 3]| { let l = len(v).max(1e-9); [v[0]/l, v[1]/l, v[2]/l] };
            let r = nrm([mx(3), mx(4), mx(5)]);
            let u = nrm([mx(6), mx(7), mx(8)]);
            let f = [r[1]*u[2]-r[2]*u[1], r[2]*u[0]-r[0]*u[2], r[0]*u[1]-r[1]*u[0]];
            let d = sub(p, c);
            let (x, y, z) = (dot(d, r), dot(d, u), dot(d, f));
            let ry = if y > 0.0 { mx(10) } else { mx(11) };
            let rx = mx(9);
            ell_dist([x, y, z], [rx, ry, rx.min(ry)])
        }
        5 => {
            let s = q[0] as usize; let n = q[1] as usize;
            let mut best = f32::MAX;
            for i in 0..n - 1 {
                let a = v3(aux, (s + i) * AUX); let b = v3(aux, (s + i + 1) * AUX);
                let (ra, rb) = (aux[(s + i) * AUX + 9], aux[(s + i + 1) * AUX + 9]);
                let ba = sub(b, a); let pa = sub(p, a);
                let t = (dot(pa, ba) / dot(ba, ba).max(1e-12)).clamp(0.0, 1.0);
                best = best.min(len(sub(pa, [ba[0]*t, ba[1]*t, ba[2]*t])) - (ra + (rb - ra) * t));
            }
            best
        }
        4 => {
            let d = sub(p, v3(q, 0));
            let (u, v, w) = (dot(d, v3(q, 3)), dot(d, v3(q, 6)), dot(d, v3(q, 9)));
            let (hw, up, lo, dep) = (q[12], q[13], q[14], q[15]);
            let arc = |h: f32, v: f32| { let r = (hw*hw + h*h) / (2.0*h); (u*u + (v + r - h).powi(2)).sqrt() - r };
            let a = arc(up, v).max(arc(lo, -v));
            a.max(w.abs() - dep)
        }
        _ => f32::MAX,
    }
}

fn eval_point(prog: &[f32], aux: &[f32], p: [f32; 3]) -> f32 {
    let mut acc = [1.0e3f32; 48];
    for ins in prog.chunks_exact(STRIDE) {
        let g = ins[3] as usize;
        let k = ins[2];
        let op = ins[1] as i32;
        if ins[0] as i32 == 3 {
            let s = acc[ins[8] as usize];
            acc[g] = match op { 0 => smin(acc[g], s, k), 1 => -smin(-acc[g], s, k), _ => -smin(-acc[g], -s, k) };
            continue;
        }
        let lb = len(sub(p, [ins[4], ins[5], ins[6]])) - ins[7];
        match op {
            0 => { if lb > acc[g] + k { continue; } acc[g] = smin(acc[g], prim(ins, aux, p), k); }
            1 => { if lb > k.max(-acc[g] + k) { continue; } acc[g] = -smin(-acc[g], prim(ins, aux, p), k); }
            2 => { acc[g] = -smin(-acc[g], -prim(ins, aux, p), k); }
            _ => {
                let (amp, w) = (ins[22], ins[23]);
                if lb > 3.0 * w { continue; }
                let d = prim(ins, aux, p).max(0.0) / w;
                acc[g] -= amp * (-d * d).exp();
            }
        }
    }
    acc[0]
}

fn par<T: Send, F: Fn(usize, &mut [T]) + Sync>(out: &mut [T], width: usize, f: F) {
    let nt = std::thread::available_parallelism().map(|x| x.get()).unwrap_or(8).min(96);
    let n = out.len() / width;
    let chunk = (n / (nt * 8)).max(1024);
    let q = std::sync::Mutex::new(out.chunks_mut(chunk * width).enumerate());
    std::thread::scope(|s| {
        for _ in 0..nt {
            s.spawn(|| loop {
                let job = q.lock().unwrap().next();
                match job { Some((i, c)) => f(i * chunk, c), None => break }
            });
        }
    });
}

#[no_mangle]
pub unsafe extern "C" fn eval_field(prog: *const f32, nprog: usize, aux: *const f32, naux: usize,
                                    pts: *const f32, n: usize, out: *mut f32) {
    let prog = slice::from_raw_parts(prog, nprog * STRIDE);
    let aux = slice::from_raw_parts(aux, naux * AUX);
    let pts = slice::from_raw_parts(pts, n * 3);
    let out = slice::from_raw_parts_mut(out, n);
    par(out, 1, |s, c| for (i, o) in c.iter_mut().enumerate() {
        let p = v3(pts, (s + i) * 3);
        *o = 0.5 * (eval_point(prog, aux, p) + eval_point(prog, aux, [-p[0], p[1], p[2]]));
    });
}

// Dense grid, x fastest-last ordering (nx, ny, nz) C order. Coarse 4^3 blocks far from the surface are skipped.
#[no_mangle]
pub unsafe extern "C" fn eval_grid(prog: *const f32, nprog: usize, aux: *const f32, naux: usize,
                                   org: *const f32, h: f32, nx: usize, ny: usize, nz: usize, out: *mut f32) {
    let prog = slice::from_raw_parts(prog, nprog * STRIDE);
    let aux = slice::from_raw_parts(aux, naux * AUX);
    let o = slice::from_raw_parts(org, 3);
    let out = slice::from_raw_parts_mut(out, nx * ny * nz);
    let slab = 4 * ny * nz;
    let q = std::sync::Mutex::new(out.chunks_mut(slab).enumerate());
    let nt = std::thread::available_parallelism().map(|x| x.get()).unwrap_or(8).min(96);
    let ev = |x: f32, y: f32, z: f32| 0.5 * (eval_point(prog, aux, [x, y, z]) + eval_point(prog, aux, [-x, y, z]));
    std::thread::scope(|s| for _ in 0..nt { s.spawn(|| loop {
        let job = q.lock().unwrap().next();
        let (si, c) = match job { Some(j) => j, None => break };
        let bx = c.len() / (ny * nz);
        for j0 in (0..ny).step_by(4) { for k0 in (0..nz).step_by(4) {
            let cx = o[0] + h * (si as f32 * 4.0 + 1.5);
            let cy = o[1] + h * (j0 as f32 + 1.5);
            let cz = o[2] + h * (k0 as f32 + 1.5);
            let d = ev(cx, cy, cz);
            let far = d.abs() > h * 12.0;
            for i in 0..bx { for j in j0..(j0 + 4).min(ny) { for k in k0..(k0 + 4).min(nz) {
                c[(i * ny + j) * nz + k] = if far { d.signum() * h * 4.0 } else {
                    ev(o[0] + h * (si * 4 + i) as f32, o[1] + h * j as f32, o[2] + h * k as f32).clamp(-h * 4.0, h * 4.0)
                };
            }}}
        }}
    }); });
}

struct Hash { cell: f32, map: HashMap<(i32, i32, i32), Vec<u32>> }
impl Hash {
    fn key(&self, p: [f32; 3]) -> (i32, i32, i32) {
        ((p[0]/self.cell).floor() as i32, (p[1]/self.cell).floor() as i32, (p[2]/self.cell).floor() as i32)
    }
}

// Walk points in the given order, keep one if no kept point is within the mean of both radii. Returns count.
#[no_mangle]
pub unsafe extern "C" fn poisson_sample(pts: *const f32, nrm: *const f32, rad: *const f32, n: usize, order: *const u32, keep: *mut u32) -> usize {
    let pts = slice::from_raw_parts(pts, n * 3);
    let nrm = slice::from_raw_parts(nrm, n * 3);
    let rad = slice::from_raw_parts(rad, n);
    let order = slice::from_raw_parts(order, n);
    let keep = slice::from_raw_parts_mut(keep, n);
    // one hash per octave of radius keeps cells small where scales are small
    let rmin = rad.iter().cloned().fold(f32::MAX, f32::min).max(1e-5);
    let rmax = rad.iter().cloned().fold(0.0, f32::max);
    let nl = ((rmax / rmin).log2().ceil() as usize + 1).max(1);
    let mut lv: Vec<Hash> = (0..nl).map(|i| Hash { cell: rmin * 2f32.powi(i as i32 + 1), map: HashMap::new() }).collect();
    let mut m = 0;
    'o: for &i in order {
        let i = i as usize;
        let p = v3(pts, i * 3); let nn = v3(nrm, i * 3);
        for h in lv.iter() {
            if h.map.is_empty() { continue; }
            let reach = 0.5 * (rad[i] + h.cell);
            let a = h.key([p[0]-reach, p[1]-reach, p[2]-reach]);
            let b = h.key([p[0]+reach, p[1]+reach, p[2]+reach]);
            for x in a.0..=b.0 { for y in a.1..=b.1 { for z in a.2..=b.2 {
                if let Some(v) = h.map.get(&(x, y, z)) { for &j in v {
                    let j = j as usize;
                    let d = len(sub(p, v3(pts, j * 3)));
                    if d < 0.5 * (rad[i] + rad[j]) && dot(nn, v3(nrm, j * 3)) > -0.2 { continue 'o; }
                }}
            }}}
        }
        let l = ((rad[i] / rmin).log2().floor().max(0.0) as usize).min(nl - 1);
        let key = lv[l].key(p);
        lv[l].map.entry(key).or_default().push(i as u32);
        keep[m] = i as u32; m += 1;
    }
    m
}

// For each vertex: id of best cell, f1, f2 (both in units of cell radius), local u (along flow), v (across).
// Seeds carry radius, flow tangent, normal and stretch (length / width).
#[no_mangle]
pub unsafe extern "C" fn scale_cells(pts: *const f32, nrm: *const f32, n: usize, sp: *const f32, sn: *const f32, st: *const f32,
                                     sr: *const f32, sa: *const f32, ns: usize, out: *mut f32) {
    let pts = slice::from_raw_parts(pts, n * 3); let nrm = slice::from_raw_parts(nrm, n * 3);
    let sp = slice::from_raw_parts(sp, ns * 3); let sn = slice::from_raw_parts(sn, ns * 3); let st = slice::from_raw_parts(st, ns * 3);
    let sr = slice::from_raw_parts(sr, ns); let sa = slice::from_raw_parts(sa, ns);
    let out = slice::from_raw_parts_mut(out, n * 5);
    let rmin = sr.iter().cloned().fold(f32::MAX, f32::min);
    let rmax = sr.iter().cloned().fold(0.0, f32::max);
    let nl = ((rmax / rmin).log2().ceil() as usize + 1).max(1);
    let mut lv: Vec<Hash> = (0..nl).map(|i| Hash { cell: rmin * 2f32.powi(i as i32 + 1) * 1.5, map: HashMap::new() }).collect();
    for i in 0..ns {
        let l = ((sr[i] / rmin).log2().floor().max(0.0) as usize).min(nl - 1);
        let k = lv[l].key(v3(sp, i * 3));
        lv[l].map.entry(k).or_default().push(i as u32);
    }
    par(out, 5, |s, c| for (i, o) in c.chunks_exact_mut(5).enumerate() {
        let p = v3(pts, (s + i) * 3); let nn = v3(nrm, (s + i) * 3);
        let mut b = [(1e9f32, usize::MAX, 0.0f32, 0.0f32); 2];
        for h in lv.iter() {
            if h.map.is_empty() { continue; }
            let k = h.key(p);
            for x in k.0-1..=k.0+1 { for y in k.1-1..=k.1+1 { for z in k.2-1..=k.2+1 {
                if let Some(v) = h.map.get(&(x, y, z)) { for &j in v {
                    let j = j as usize;
                    let m = v3(sn, j * 3);
                    if dot(m, nn) < -0.1 { continue; }
                    let d = sub(p, v3(sp, j * 3));
                    let t = v3(st, j * 3);
                    let bt = [m[1]*t[2]-m[2]*t[1], m[2]*t[0]-m[0]*t[2], m[0]*t[1]-m[1]*t[0]];
                    let r = sr[j]; let a = sa[j].sqrt();
                    let u = dot(d, t) / (r * a); let v = dot(d, bt) * a / r; let w = dot(d, m) / r;
                    let e = (u*u + v*v + 0.35*w*w).sqrt();
                    if e < b[0].0 { b[1] = b[0]; b[0] = (e, j, u, v); } else if e < b[1].0 { b[1] = (e, j, u, v); }
                }}
            }}}
        }
        o[0] = b[0].1 as f32; o[1] = b[0].0; o[2] = b[1].0; o[3] = b[0].2; o[4] = b[0].3;
        if b[0].1 == usize::MAX { o[0] = -1.0; o[1] = 0.5; o[2] = 1.5; }
        if b[1].1 == usize::MAX { o[2] = o[1] + 1.0; }
    });
}

// Rasterise UV triangles (n, 3, 2) into a res x res map: triangle id (-1 empty) and two barycentrics. Row 0 is v = 0.
#[no_mangle]
pub unsafe extern "C" fn raster(uv: *const f32, n: usize, res: usize, id: *mut i32, bary: *mut f32) {
    let uv = slice::from_raw_parts(uv, n * 6);
    let id = slice::from_raw_parts_mut(id, res * res);
    let bary = slice::from_raw_parts_mut(bary, res * res * 2);
    id.fill(-1);
    let r = res as f32;
    for t in 0..n {
        let p: Vec<[f32; 2]> = (0..3).map(|i| [uv[t*6 + i*2] * r - 0.5, uv[t*6 + i*2 + 1] * r - 0.5]).collect();
        let (a, b, c) = (p[0], p[1], p[2]);
        let det = (b[0]-a[0])*(c[1]-a[1]) - (c[0]-a[0])*(b[1]-a[1]);
        if det.abs() < 1e-12 { continue; }
        let lo = |k: usize| a[k].min(b[k]).min(c[k]).floor().max(0.0) as usize;
        let hi = |k: usize| (a[k].max(b[k]).max(c[k]).ceil().max(0.0) as usize).min(res - 1);
        for y in lo(1)..=hi(1) { for x in lo(0)..=hi(0) {
            let (px, py) = (x as f32 - a[0], y as f32 - a[1]);
            let u = (px*(c[1]-a[1]) - (c[0]-a[0])*py) / det;
            let v = ((b[0]-a[0])*py - px*(b[1]-a[1])) / det;
            if u >= -1e-4 && v >= -1e-4 && u + v <= 1.0001 {
                let i = y * res + x;
                id[i] = t as i32; bary[i*2] = u; bary[i*2+1] = v;
            }
        }}
    }
}

// Grow filled texels (mask 1) outwards by `it` rings, averaging filled neighbours. img is (res, res, ch).
#[no_mangle]
pub unsafe extern "C" fn dilate(img: *mut f32, mask: *mut u8, res: usize, ch: usize, it: usize) {
    let img = slice::from_raw_parts_mut(img, res * res * ch);
    let mask = slice::from_raw_parts_mut(mask, res * res);
    let mut front: Vec<usize> = (0..res * res).filter(|&i| mask[i] == 0).collect();
    for _ in 0..it {
        let mut done: Vec<(usize, Vec<f32>)> = Vec::new();
        for &i in &front {
            let (x, y) = ((i % res) as i32, (i / res) as i32);
            let mut s = vec![0.0f32; ch]; let mut n = 0.0;
            for dy in -1..=1 { for dx in -1..=1 {
                let (a, b) = (x + dx, y + dy);
                if a < 0 || b < 0 || a >= res as i32 || b >= res as i32 { continue; }
                let j = b as usize * res + a as usize;
                if mask[j] == 1 { for k in 0..ch { s[k] += img[j*ch + k]; } n += 1.0; }
            }}
            if n > 0.0 { done.push((i, s.iter().map(|v| v / n).collect())); }
        }
        if done.is_empty() { break; }
        for (i, v) in done { mask[i] = 1; img[i*ch..(i+1)*ch].copy_from_slice(&v); }
        front.retain(|&i| mask[i] == 0);
    }
}

#[inline] fn hash3(x: i32, y: i32, z: i32, s: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x8da6b343) ^ (y as u32).wrapping_mul(0xd8163841) ^ (z as u32).wrapping_mul(0xcb1ab31f) ^ s.wrapping_mul(0x9e3779b9);
    h ^= h >> 15; h = h.wrapping_mul(0x2c1b3c6d); h ^= h >> 12; h = h.wrapping_mul(0x297a2d39); h ^ (h >> 15)
}
fn gnoise(p: [f32; 3], s: u32) -> f32 {
    let f = [p[0].floor(), p[1].floor(), p[2].floor()];
    let d = [p[0]-f[0], p[1]-f[1], p[2]-f[2]];
    let w = |t: f32| t*t*t*(t*(t*6.0 - 15.0) + 10.0);
    let (u, v, q) = (w(d[0]), w(d[1]), w(d[2]));
    let g = |i: i32, j: i32, k: i32| {
        let h = hash3(f[0] as i32 + i, f[1] as i32 + j, f[2] as i32 + k, s);
        let a = [(h & 1023) as f32 / 511.5 - 1.0, ((h >> 10) & 1023) as f32 / 511.5 - 1.0, ((h >> 20) & 1023) as f32 / 511.5 - 1.0];
        a[0]*(d[0]-i as f32) + a[1]*(d[1]-j as f32) + a[2]*(d[2]-k as f32)
    };
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    l(l(l(g(0,0,0), g(1,0,0), u), l(g(0,1,0), g(1,1,0), u), v), l(l(g(0,0,1), g(1,0,1), u), l(g(0,1,1), g(1,1,1), u), v), q) * 1.2
}
// Fractal gradient noise, roughly -1..1
#[no_mangle]
pub unsafe extern "C" fn fbm(pts: *const f32, n: usize, freq: f32, oct: usize, gain: f32, seed: u32, ridged: i32, out: *mut f32) {
    let pts = slice::from_raw_parts(pts, n * 3);
    par(slice::from_raw_parts_mut(out, n), 1, |s, c| for (i, o) in c.iter_mut().enumerate() {
        let p = v3(pts, (s + i) * 3);
        let (mut f, mut a, mut t, mut m) = (freq, 1.0, 0.0, 0.0);
        for k in 0..oct {
            let v = gnoise([p[0]*f, p[1]*f, p[2]*f], seed.wrapping_add(k as u32 * 101));
            t += a * if ridged != 0 { 1.0 - 2.0 * v.abs() } else { v };
            m += a; a *= gain; f *= 2.03;
        }
        *o = t / m;
    });
}

// Nearest point on a planar polyline: fractional index and offset (along normal) per query. c is (m, 2), q is (n, 2).
#[no_mangle]
pub unsafe extern "C" fn nearest_line(c: *const f32, m: usize, q: *const f32, n: usize, out: *mut f32) {
    let c = slice::from_raw_parts(c, m * 2);
    let q = slice::from_raw_parts(q, n * 2);
    par(slice::from_raw_parts_mut(out, n * 2), 2, |s, o| for (i, o) in o.chunks_exact_mut(2).enumerate() {
        let (x, y) = (q[(s + i) * 2], q[(s + i) * 2 + 1]);
        let mut b = (f32::MAX, 0.0, 0.0);
        for j in 0..m - 1 {
            let (ax, ay) = (c[j*2], c[j*2+1]);
            let (dx, dy) = (c[j*2+2] - ax, c[j*2+3] - ay);
            let l2 = (dx*dx + dy*dy).max(1e-12);
            let t = (((x - ax)*dx + (y - ay)*dy) / l2).clamp(0.0, 1.0);
            let (ex, ey) = (x - ax - dx*t, y - ay - dy*t);
            let d = ex*ex + ey*ey;
            if d < b.0 { b = (d, j as f32 + t, (dx*ey - dy*ex) / l2.sqrt()); }
        }
        o[0] = b.1; o[1] = b.2;
    });
}

// Nearest point on a 3D polyline: position along it 0..1 (by segment index) and distance.
#[no_mangle]
pub unsafe extern "C" fn nearest_line3(c: *const f32, m: usize, q: *const f32, n: usize, out: *mut f32) {
    let c = slice::from_raw_parts(c, m * 3);
    let q = slice::from_raw_parts(q, n * 3);
    par(slice::from_raw_parts_mut(out, n * 2), 2, |s, o| for (i, o) in o.chunks_exact_mut(2).enumerate() {
        let p = v3(q, (s + i) * 3);
        let mut b = (f32::MAX, 0.0);
        for j in 0..m - 1 {
            let a = v3(c, j * 3); let ab = sub(v3(c, j * 3 + 3), a); let ap = sub(p, a);
            let t = (dot(ap, ab) / dot(ab, ab).max(1e-12)).clamp(0.0, 1.0);
            let e = sub(ap, [ab[0]*t, ab[1]*t, ab[2]*t]);
            let d = dot(e, e);
            if d < b.0 { b = (d, j as f32 + t); }
        }
        o[0] = b.1 / (m - 1) as f32; o[1] = b.0.sqrt();
    });
}
