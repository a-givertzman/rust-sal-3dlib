use crate::{
    calculate_strength_bounded, calculate_strength_full,
    io::trimesh::*,
    tests::local_cache::{DisplacementBoundCache, DisplacementCache, LocalCache},
};
use parry3d_f64::math::Vec3;
use sal_3dlib_core::math::Bounds;
use sal_core::dbg::Dbg;
use std::{path::Path, sync::Arc, time::Instant};

const SOFIA_FRAMES: [f64; 196] = [
    -3.6, -3.0, -2.4, -1.8, -1.2, -0.6, 0.0, 0.6, 1.2, 1.8, 2.4, 3.0, 3.6, 4.2, 4.8, 5.4, 6.0,
    6.7, 7.4, 8.1, 8.8, 9.5, 10.2, 10.9, 11.6, 12.3, 13.0, 13.7, 14.4, 15.1, 15.8, 16.5, 17.2,
    17.9, 18.6, 19.34, 20.08, 20.82, 21.56, 22.3, 23.04, 23.78, 24.52, 25.26, 26.0, 26.74,
    27.48, 28.22, 28.96, 29.7, 30.44, 31.18, 31.92, 32.66, 33.4, 34.14, 34.88, 35.62, 36.36,
    37.1, 37.84, 38.58, 39.32, 40.06, 40.80, 41.54, 42.28, 43.02, 43.76, 44.5, 45.24, 45.98,
    46.72, 47.46, 48.2, 48.94, 49.68, 50.42, 51.16, 51.9, 52.64, 53.38, 54.12, 54.86, 55.6,
    56.34, 57.08, 57.82, 58.56, 59.30, 60.04, 60.78, 61.52, 62.26, 63.0, 63.74, 64.48, 65.22,
    65.96, 66.7, 67.44, 68.18, 68.92, 69.66, 70.4, 71.14, 71.88, 72.62, 73.36, 74.1, 74.84,
    75.58, 76.32, 77.06, 77.8, 78.54, 79.28, 80.02, 80.76, 81.5, 82.24, 82.98, 83.72, 84.46,
    85.2, 85.94, 86.68, 87.42, 88.16, 88.9, 89.64, 90.38, 91.12, 91.86, 92.6, 93.34, 94.08,
    94.82, 95.56, 96.3, 97.04, 97.78, 98.52, 99.26, 100.0, 100.74, 101.48, 102.22, 102.96,
    103.7, 104.44, 105.18, 105.92, 106.66, 107.4, 108.14, 108.88, 109.62, 110.36, 111.1,
    111.84, 112.58, 113.32, 114.06, 114.8, 115.54, 116.28, 117.02, 117.76, 118.5, 119.24,
    119.98, 120.72, 121.46, 122.2, 122.94, 123.68, 124.42, 125.16, 125.9, 126.5, 127.1, 127.7,
    128.3, 128.9, 129.5, 130.1, 130.7, 131.3, 131.9, 132.5, 133.1, 133.7, 134.3, 134.9, 135.5,
];

#[test]
pub fn strength_sofia_full() {
    let path = "src/tests/assets/hull.stl";
    let dbg = Dbg::new("test", "strength_sofia_full");
    let mesh = load(Path::new(&path), 1000.).unwrap();
    let draughts: Vec<_> = (200..=1200).map(|v| (v as f64) * 0.01).collect();
    let t = Instant::now();
    let result = calculate_strength_full(Arc::new(mesh), &SOFIA_FRAMES, &draughts);
    let elapsed = t.elapsed();
    let mut cache = DisplacementCache::new(&dbg, "src/tests/assets/displacement_cache_hull".into());
    cache.init().unwrap();
    for (draught, result_volume) in &result {
        let target = cache.get_from_level(0., 0., *draught);
        println!(
            "{:.3} result:{:.3} target:{:.3} delta:{}",
            draught,
            result_volume,
            target.volume,
            (result_volume - target.volume).abs()
        );
    }
    println!("{:?}", elapsed);
    let check = |draught: f64, target: f64, epsilon: f64| {
        let result = result.iter().filter(|v| v.0 == draught).next().unwrap().1;
        assert!(
            (target - result).abs() <= epsilon,
            "target={:?} result={:?}",
            target,
            result
        );
    };
    check(9.670, 17018.841, 10.);
    check(10.920, 19369.986, 10.);
    check(11.930, 21093.705, 10.);
}

#[test]
fn strength_sofia_bounded() {
    let path = "src/tests/assets/hull.stl";
    let mesh = load(Path::new(path), 1000.).unwrap();
    let dx = 65.25;
    let draughts: Vec<_> = (200..=1200).map(|v| (v as f64) * 0.01).collect();
    let t = Instant::now();
    let result = calculate_strength_bounded(Arc::new(mesh), &SOFIA_FRAMES, &draughts);
    let elapsed = t.elapsed();
    let bounds = Bounds::from_array(&SOFIA_FRAMES, 0.).unwrap();
    let cache = DisplacementBoundCache::new(
        &Dbg::new("test", "strength_sofia"),
        "src/tests/assets/disp_bounded_hull".into(),
        dx,
        bounds.clone(),
    );
    cache.init().unwrap();
    println!("{:?}", elapsed);
    let check = |draught: f64, epsilon: f64| {
        let result: Vec<_> = result
            .iter()
            .map(|v| v.iter().filter(|v| v.0 == draught).next().unwrap().1)
            .collect();
        let target = cache.get(0., draught).unwrap();
        let res = result.iter().zip(target.iter());
        res.enumerate().for_each(|(i, (r, t))| {
            let delta = (t - r).abs();
            if delta > epsilon {
                println!(
                    "draught:{draught} frame:{i} x:({:.3}, {:.3}) target={:?} result={:?}",
                    SOFIA_FRAMES[i],
                    SOFIA_FRAMES[i + 1],
                    t,
                    r
                );
            }
            /*    assert!(
                (t - r).abs() <= epsilon,
                "draught:{draught} frame:{i} x:({:.3}, {:.3}) target={:?} result={:?}",
                SOFIA_FRAMES[i], SOFIA_FRAMES[i+1], t, r
            )*/
        });
    };
    (2..=12).for_each(|d| check(d as f64, 1.));
}

#[cfg(test)]
mod comparison {
    use super::*;
    use crate::{calculate_hydrostatic, calculate_hydrostatic_steps, HullSlicer, Slice};
    use parry3d_f64::shape::{Cuboid, TriMesh};
    use std::time::Duration;

    // Ошибка старого отсечения: грань z == hi входит и в слой, и в транзит.
    // Считаем ожидаемое отклонение независимо, вне замеров.
    fn compare_rows(
        slice: &Slice, old: &[(f64, f64)], new: &[(f64, f64)], frame: usize,
        base_shift: f64, output: impl Fn(f64) -> f64,
    ) -> usize {
        assert_eq!(old.len(), new.len(), "frame={frame}");
        let mut excess = vec![0.; old.len()];
        for range in &slice.poly_ranges {
            let poly = &slice.points[range.clone()];
            let p = poly[0];
            if poly.iter().all(|v| v.z == p.z) {
                let i = old.partition_point(|&(z, _)| z < p.z);
                if i > 0 && i < old.len() && old[i].0 == p.z {
                    for pair in poly[1..].windows(2) {
                        let (q, r) = (pair[0], pair[1]);
                        let s = (q - p).cross(r - p).z * 0.5;
                        excess[i] += s * (p.z - old[i - 1].0);
                    }
                }
            }
        }
        let mut correction = 0.;
        let mut changed = 0;
        for ((&(z, raw), &(level, after)), extra) in old.iter().zip(new).zip(excess) {
            assert_eq!(z, level, "frame={frame}");
            correction += extra;
            // На заданной сетке max(0) теряет отрицательный вклад днища.
            // Сначала исправляем накопитель, затем применяем правило выдачи.
            let before = output(raw);
            let corrected = raw + base_shift - correction;
            let expected = corrected.abs();
            let limit = 1e-6_f64.max(expected.abs() * 1e-9);
            assert!(raw.is_finite() && corrected.is_finite() && after.is_finite()
                && (expected - after).abs() <= limit,
                "frame={frame} z={z} raw={raw} old={before} new={after} base_shift={base_shift} excess={correction} expected={expected}");
            changed += ((before - after).abs() > limit) as usize;
        }
        changed
    }

    fn report(path: &str, kind: &str, old: Duration, new: Duration) {
        println!("{path} {kind} old={:.6}s new={:.6}s speedup={:.3}x",
            old.as_secs_f64(), new.as_secs_f64(), old.as_secs_f64() / new.as_secs_f64());
    }

    fn compare_sofia(path: &str) {
        let mesh = Arc::new(load(Path::new(path), 1000.).unwrap());
        let levels: Vec<_> = (200..=1200).map(|i| i as f64 * 0.01).collect();
        let slices = HullSlicer::new(Arc::clone(&mesh)).slice(&SOFIA_FRAMES);
        assert_eq!(slices.len(), SOFIA_FRAMES.len() - 1);
        let mut total = vec![0.; levels.len()];
        let (mut old_fixed, mut new_fixed) = (Duration::ZERO, Duration::ZERO);
        let (mut old_auto, mut new_auto) = (Duration::ZERO, Duration::ZERO);
        let mut changed = 0;
        let mut adaptive_points = 0;
        let mut reversed_bases = 0;
        for (frame, slice) in slices.iter().enumerate() {
            let t = Instant::now();
            let (old, shift) = slice.previous_displacements_raw(&levels);
            old_fixed += t.elapsed();
            reversed_bases += (shift < -1e-6) as usize;
            let t = Instant::now();
            let new = slice.calculate_displacements(&levels);
            new_fixed += t.elapsed();
            assert_eq!(new.len(), levels.len());
            changed += compare_rows(slice, &old, &new, frame, shift, |v| v.max(0.));
            for (sum, &(_, v)) in total.iter_mut().zip(&new) {
                *sum += v;
            }

            let t = Instant::now();
            let new = slice.calculate_displacements_by_steps(0.1);
            let elapsed = t.elapsed();
            if new.is_empty() {
                assert!(slice.points.is_empty());
                continue;
            }
            assert_eq!(new[0], (f64::MIN, 0.));
            let end = new.len() - 1;
            assert_eq!(new[end], (f64::MAX, new[end - 1].1));
            if end == 2 {
                // На плоской шпации прежняя версия вызывает assert!(lo < hi).
                assert!(slice.points.iter().all(|p| p.z == new[1].0));
                assert_eq!(new[1].1, 0.);
                continue;
            }
            let t = Instant::now();
            let old = slice.previous_displacements_by_steps(0.1);
            old_auto += t.elapsed();
            new_auto += elapsed;
            assert_eq!(old.len(), new.len());
            changed += compare_rows(slice, &old[1..end], &new[1..end], frame, 0., |v| v);
            adaptive_points += end - 1;
        }
        assert!(adaptive_points > 0);
        report(path, "strength fixed", old_fixed, new_fixed);
        report(path, "strength adaptive", old_auto, new_auto);
        println!("{path} frames={} fixed={} adaptive={adaptive_points} corrected={changed} reversed_bases={reversed_bases}",
            slices.len(), levels.len() * slices.len());

        // Единая сетка для суммы по шпациям и двух независимых путей гидростатики.
        let center = Vec3::new(65.25, 0., 0.);
        let t = Instant::now();
        let old: Vec<_> = levels.iter()
            .map(|&z| calculate_hydrostatic(&mesh, center, 0., 0., z).0)
            .collect();
        let old_time = t.elapsed();
        let mut new = Vec::with_capacity(levels.len());
        let t = Instant::now();
        calculate_hydrostatic_steps::<false>(&mesh, center, 0., 0., &levels,
            |_, hydro, _, _, _| new.push(hydro.volume));
        report(path, "hydrostatic volume", old_time, t.elapsed());
        assert_eq!(new.len(), levels.len());
        for (i, &z) in levels.iter().enumerate() {
            let (a, b, v) = (old[i], new[i], total[i]);
            let limit = 1e-6_f64.max(a.abs() * 1e-9);
            assert!(a.is_finite() && b.is_finite() && v.is_finite()
                && (a - b).abs() <= limit && (v - a).abs() <= limit && (v - b).abs() <= limit,
                "{path} z={z} old hydro={a} new hydro={b} strength={v} limit={limit}");
        }
    }

    #[test]
    fn strength_hydrostatic_sofia1() {
        compare_sofia("src/tests/assets/hull.stl");
    }

    #[test]
    fn strength_hydrostatic_sofia2() {
        compare_sofia("src/tests/assets/Sofiya_4work.stl");
    }

    fn box_slices(reverse: bool) -> Vec<Slice> {
        let (mut vertices, mut indices) = Cuboid::new(Vec3::new(5., 2., 2.)).to_trimesh();
        for p in &mut vertices {
            p.z += 7.;
        }
        if reverse {
            for face in &mut indices {
                face.swap(1, 2);
            }
        }
        let mesh = Arc::new(TriMesh::new(vertices, indices).unwrap());
        let slices = HullSlicer::new(mesh).slice(&[-5., 0., 5.]);
        assert_eq!(slices.len(), 2);
        slices
    }

    #[test]
    fn strength_reversed_winding() {
        for slice in box_slices(true) {
            let levels = [6., 7., 8., 9., 10.];
            let (old, shift) = slice.previous_displacements_raw(&levels);
            let new = slice.calculate_displacements(&levels);
            // R75 теряет знак базы и на втором уровне получает 20 - 20.
            assert!((shift + 40.).abs() < 1e-9);
            assert!(old[1].1.abs() < 1e-9);
            compare_rows(&slice, &old, &new, 0, shift, |v| v.max(0.));
            for (z, v) in new.into_iter().chain(slice.calculate_displacements_by_steps(0.5)) {
                assert!((v - 20. * (z - 5.).clamp(0., 4.)).abs() < 1e-9, "z={z} v={v}");
            }
        }
    }

    #[test]
    fn strength_horizontal_faces() {
        for slice in box_slices(false) {
            // Нижний уровень ниже днища. В точке касания старая выдача
            // равна нулю, хотя сам накопитель отрицателен.
            let contact = [4., 5., 5.5, 6., 7.];
            let (raw, shift) = slice.previous_displacements_raw(&contact);
            let actual = slice.calculate_displacements(&contact);
            assert!((raw[1].1 + 20.).abs() < 1e-9);
            assert_eq!(actual[1].1, 0.);
            assert!((actual[2].1 - 10.).abs() < 1e-9);
            compare_rows(&slice, &raw, &actual, 0, shift, |v| v.max(0.));

            let levels = [5., 6., 7., 8., 9., 10.];
            let (old, shift) = slice.previous_displacements_raw(&levels);
            let new = slice.calculate_displacements(&levels);
            compare_rows(&slice, &old, &new, 0, shift, |v| v.max(0.));
            assert!((old[4].1 - 100.).abs() < 1e-9);
            assert!((new[4].1 - 80.).abs() < 1e-9);
            for (z, v) in new.into_iter()
                .chain(slice.calculate_displacements(&[6., 6., 7.5, 9.]))
                .chain(slice.calculate_displacements_by_steps(0.5))
            {
                assert!((v - 20. * (z - 5.).clamp(0., 4.)).abs() < 1e-9, "z={z} v={v}");
            }
        }
    }
}
