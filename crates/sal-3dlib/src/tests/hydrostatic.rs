use baby_shark::algo::utils::min;
use parry3d_f64::{glamx::prelude::Pose3, math::Vec3};
use sal_core::dbg::Dbg;
use truck_stepio::r#in::ruststep::itertools::Itertools;
use std::{path::Path, time::{Duration, Instant}};
use crate::{io::trimesh::*, tools::*};

#[test]
fn hydrostatic_waterline_inertia_sofia1() {
    compare_hydrostatic_steps("src/tests/assets/hull.stl");
}

#[test]
fn hydrostatic_waterline_inertia_sofia2() {
    compare_hydrostatic_steps("src/tests/assets/Sofiya_4work.stl");
}

fn compare_hydrostatic_steps(path: &str) {
    let mesh = load(Path::new(path), 1000.).unwrap();
    let heel_steps = vec![
        -60., -50., -45., -40., -35., -30., -25., -20., -15., -10., -5., -2., -1., -0.5, -0.2, 0.,
        0.2, 0.5, 1., 2., 5., 10., 15., 20., 25., 30., 35., 40., 45., 50., 60.,
    ];
    let trim_steps = vec![
        -40., -30., -25., -20., -15., -12.5, -10., -7.5, -5., -3., -2., -1., -0.5, -0.2, 0., 0.2,
        0.5, 1., 2., 3., 5., 7.5, 10., 12.5, 20., 25., 30., 40.,
    ];
    let draught_steps: Vec<_> = (1..=28).map(|v| (v as f64) * 0.5).collect();
    compare_grid(path, &mesh, &heel_steps, &trim_steps, &draught_steps);
}

// Обе сетки содержат по одному нулевому углу для проверки габаритов.
pub(super) fn compare_grid(path: &str, mesh: &parry3d_f64::shape::TriMesh,
                           heel_steps: &[f64], trim_steps: &[f64], draught_steps: &[f64]) {
    let origin = Vec3::new(65.25, 0., 0.);
    const FIELDS: [&str; 15] = [
        "area", "center.x", "center.y", "center.z", "ix", "iy",
        "volume", "V*Xc", "V*Yc", "V*Zc", "Xc", "Yc", "Zc", "length", "width",
    ];
    let mut checked = [0usize; FIELDS.len()];
    let mut failures = [0usize; FIELDS.len()];
    let mut worst = [0.0_f64; FIELDS.len()];
    let mut details: [String; FIELDS.len()] = Default::default();
    let mut old_time = Duration::ZERO;
    let mut new_time = Duration::ZERO;
    for &heel in heel_steps {
        for &trim in trim_steps {
            let upright = heel == 0. && trim == 0.;
            // Учитываем подготовку серии, интервалы между вызовами compare
            // и завершение серии. Внутри compare новый расчёт приостановлен.
            let mut resumed = Instant::now();
            let compare = |index: usize, hydro: Hydrostatics, (area, center): (f64, Vec3),
                           (ix, iy): (f64, f64), size: (f64, f64)| {
                let entered = Instant::now();
                new_time += entered.duration_since(resumed);
                let draught = draught_steps[index];
                let old_start = Instant::now();
                // Одно независимое рассечение на все характеристики уровня.
                let inverse = position(&origin, heel, trim, draught).inverse();
                let plane = Plane::from_point_and_normal(
                    inverse.transform_point(Vec3::ZERO),
                    inverse.transform_vector(Vec3::Z).normalize(),
                );
                let mut cut = plane.slice_mesh(mesh);
                // До преобразования рёбер: hydrostatics использует точку
                // ватерлинии и треугольники в одной системе координат.
                let old = cut.hydrostatics();
                let c = old.center_of_buoyancy;
                let old_c = Vec3::new(c.x, -c.y, c.z);
                let pose = inverse.inverse();
                for edge in &mut cut.waterline_edges {
                    *edge = [pose.transform_point(edge[0]), pose.transform_point(edge[1])];
                }
                let (old_area, local) = cut.calculate_waterline_properties();
                let old_center = pose.inverse_transform_point(local);
                let (old_ix, old_iy) = cut.inertia();
                let old_size = upright.then(|| cut.waterline_size());
                drop(cut);
                old_time += old_start.elapsed();

                // Восстановление статических моментов из результатов обоих
                // методов относится к проверке и исключено из обоих замеров.
                let new_c = hydro.center_of_buoyancy;
                let old_m = old_c * old.volume;
                let new_m = new_c * hydro.volume;

                let mut check = |field: usize, old: f64, new: f64, abs_tol: f64, rel_tol: f64| {
                    checked[field] += 1;
                    let delta = (new - old).abs();
                    let limit = abs_tol.max(rel_tol * old.abs());
                    let ratio = if old.is_finite() && new.is_finite() {
                        delta / limit
                    } else {
                        f64::INFINITY
                    };
                    if ratio > 1. {
                        failures[field] += 1;
                    }
                    if ratio > worst[field] {
                        worst[field] = ratio;
                        details[field] = format!(
                            "heel={heel} trim={trim} draught={draught} old={old} new={new} delta_abs={delta} limit={limit}"
                        );
                    }
                };
                check(0, old_area, area, 10., 0.001);
                check(1, old_center.x, center.x, 0.01, 0.001);
                check(2, -old_center.y, center.y, 0.01, 0.001);
                check(3, old_center.z, center.z, 0.01, 0.001);
                check(4, old_ix, ix, 10., 0.001);
                check(5, old_iy, iy, 0.01, 0.001);
                check(6, old.volume, hydro.volume, 1e-6, 1e-9);
                check(7, old_m.x, new_m.x, 1e-6, 1e-9);
                check(8, old_m.y, new_m.y, 1e-6, 1e-9);
                check(9, old_m.z, new_m.z, 1e-6, 1e-9);
                check(10, old_c.x, new_c.x, 0.01, 0.001);
                check(11, old_c.y, new_c.y, 0.01, 0.001);
                check(12, old_c.z, new_c.z, 0.01, 0.001);
                if let Some((length, width)) = old_size {
                    check(13, length, size.0, 1e-8, 1e-9);
                    check(14, width, size.1, 1e-8, 1e-9);
                }
                resumed = Instant::now();
            };
            if upright {
                calculate_hydrostatic_steps::<true>(mesh, origin, heel, trim, draught_steps, compare);
            } else {
                calculate_hydrostatic_steps::<false>(mesh, origin, heel, trim, draught_steps, compare);
            }
            new_time += resumed.elapsed();
        }
    }
    let old_s = old_time.as_secs_f64();
    let new_s = new_time.as_secs_f64();
    println!("{path} points={} old={old_s:.6}s new={new_s:.6}s speedup={:.3}x",
             checked[6], old_s / new_s);
    for (field, name) in FIELDS.iter().enumerate() {
        let expected = if field < 13 { heel_steps.len() * trim_steps.len() * draught_steps.len() } else { draught_steps.len() };
        assert_eq!(checked[field], expected, "{path} {name}");
        println!(
            "{path} new/old {name} outside={}/{} max_delta_over_limit={} {}",
            failures[field], checked[field], worst[field], details[field]
        );
    }
    assert_eq!(failures, [0usize; FIELDS.len()], "{path} outside tolerance");
}

#[test]
fn hydrostatic_waterline_sofia2() {
    let dbg = Dbg::new("test", "hydrostatic_waterline_sofia2");
    let path = "src/tests/assets/Sofiya_4work.stl";
    let mesh = load(Path::new(path), 1000.).unwrap();
    let dx = 65.25;
    /*  let heel_steps = vec![
        -60., -50., -45., -40., -35., -30., -25., -20., -15., -10., -5., -2., -1., -0.5, -0.2, 0.,
        0.2, 0.5, 1., 2., 5., 10., 15., 20., 25., 30., 35., 40., 45., 50., 60.,
    ];
    let trim_steps = vec![
        -40., -30., -25., -20., -15., -12.5, -10., -7.5, -5., -3., -2., -1., -0.5, -0.2, 0., 0.2,
        0.5, 1., 2., 3., 5., 7.5, 10., 12.5, 20., 25., 30., 40.,
    ];
    let draught_steps: Vec<_> = (1..=28).map(|v| (v as f64) * 0.5).collect();*/
    let heel_steps = vec![
        -20., 0., 20.,
        //        0.,
    ];
    let trim_steps = vec![
        -20., 0., 20.,
        //         0.,
    ];
    let draught_steps: Vec<_> = (4..=10).map(|v| v as f64).collect();
    for &heel in &heel_steps {
        for &trim in &trim_steps {
            for &draught in &draught_steps {
                let (area, center) = calculate_waterline(&mesh, Vec3::new(dx, 0., 0.), heel, trim, draught);
                println!(
                    "{:.3} {:.3} {:.3}: area:{:.3} x:{:.3} y:{:.3} z:{:.3}",
                    heel, trim, draught, area, center.x, center.y, center.z,
                );
            }
        }
    }
}

#[test]
fn hydrostatic_inertia_sofia2() {
    let dbg = Dbg::new("test", "hydrostatic_inertia_sofia2");
    let path = "src/tests/assets/Sofiya_4work.stl";
    let mesh = load(Path::new(path), 1000.).unwrap();
    let dx = 65.25;
    let heel_steps = vec![
        -20., 0., 20.,
        //        0.,
    ];
    let trim_steps = vec![
        -20., 0., 20.,
        //         0.,
    ];
    let draught_steps: Vec<_> = vec![4.];
    for &heel in &heel_steps {
        for &trim in &trim_steps {
            for &draught in &draught_steps {
                let (ix, iy) = calculate_inertia(&mesh, Vec3::new(dx, 0., 0.), heel, trim, draught);
                println!(
                    "{:.3} {:.3} {:.3}: ix:{:.3} iy:{:.3}",
                    heel, trim, draught, ix, iy,
                );
            }
        }
    }
}

#[test]
fn hydrostatic_waterline_size_sofia2() {
    let dbg = Dbg::new("test", "hydrostatic_waterline_size_sofia2");
    let path = "src/tests/assets/Sofiya_4work.stl";
    let mesh = load(Path::new(path), 1000.).unwrap();
    let draught_steps: Vec<_> = (1..=12).map(|v| v as f64).collect();

    for &draught in &draught_steps {
        let (dx, dy) = calculate_waterline_size(&mesh, draught);
        println!("{:.3}: dx:{:.3} dy:{:.3}", draught, dx, dy,);
    }
}

#[test]
fn hydrostatic_cross_sections_sofia() {
    let dbg = Dbg::new("test", "hydrostatic_cross_sections_sofia");
    let path = "src/tests/assets/hull.stl";
    let mesh = load(Path::new(path), 1000.).unwrap();
    let dx = 65.25;
    let draught = 5.0; // Осадка 5 метров

    // Генерируем координаты шпангоутов вдоль оси X (например, от 0 до 140 метров с шагом 2 метра)
    let step_size = 0.1;
    let mut x = -3.6;
    let x_max = 135.5;
    let mut x_steps: Vec<_> = vec![];
    while x <= x_max {
        x_steps.push(x);
        x += step_size;
    }

    println!("\n--- Расчет теоретических шпангоутов (Draught: {}) ---", draught);
    println!("X_coord\t\tArea (м²)\tWidth_B (м)\tHeight_T (м)");

    let mut integrated_volume = 0.0;
    let mut last_area = 0.0;

    for (i, &x) in x_steps.iter().enumerate() {
        // Вызываем добавленную функцию верхнего уровня
        let (area, width, height) = calculate_cross_section(&mesh, x, draught);
        
        if i % 100 == 0 {
            println!("{:<12.2}\t{:<12.3}\t{:<12.3}\t{:<12.3}", x, area, width, height);
        }

        // Интегрируем площади шпангоутов по длине методом трапеций (Метод Кавальери)
        if i > 0 {
            integrated_volume += (last_area + area) * 0.5 * step_size;
        }
        last_area = area;
    }

    // Сверяем полученный объем с эталонным расчетом через тетраэдры Гаусса
    let (mesh_volume, _) = calculate_hydrostatic(&mesh, Vec3::new(dx, 0., 0.), 0., 0., draught);
    
    println!("\n--- Верификация геометрии шпангоутов ---");
    println!("Объем через 3D тетраэдры (Гаусс):       {:.3} м³", mesh_volume);
    println!("Объем через 1D интеграл шпангоутов:     {:.3} м³", integrated_volume);
    
    let delta_percent = ((mesh_volume - integrated_volume).abs() * 100.0) / mesh_volume;
    println!("Погрешность дискретизации:              {:.3}%", delta_percent);

    // Погрешность для гладкого корпуса при шаге 2м не должна превышать 0.5-1%
    assert!(delta_percent < 1.0, "Интеграл площадей шпангоутов разошелся с объемом сетки!");
}
//
#[test]
fn hydrostatic_buttocks_sofia() {
    let dbg = Dbg::new("test", "hydrostatic_buttocks_sofia");
    let path = "src/tests/assets/hull.stl";
    let mesh = load(Path::new(path), 1000.).unwrap();
    let dx = 65.25;
    // Фиксируем ту же посадку судна для проверки строевой по батоксам
    let draught = 5.0; // Осадка 5 метров

    // Генерируем координаты батоксов вдоль оси Y (от левого борта до правого)
    // Шаг 0.05 м обеспечит идеальную точность трапеций для скругленной скулы
    let step_size = 0.01;
    let mut y = -8.;
    let y_max = 8.;
    let mut y_steps: Vec<_> = vec![];
    while y <= y_max {
        y_steps.push(y);
        y += step_size;
    }

    println!("\n--- Расчет теоретических батоксов (Draught: {}) ---", draught);
    println!("Y_coord\t\tArea (м²)\tLength_L (м)\tHeight_T (м)");

    let mut integrated_volume = 0.0;
    let mut last_area = 0.0;

    for (i, &y) in y_steps.iter().enumerate() {
        // Вызываем функцию расчета продольного сечения
        let (area, length, height) = calculate_buttock_section(&mesh,  y, draught);
        
        // Выводим каждый 20-й батокс (шаг 1 метр) и диаметральную плоскость (Y = 0)
        if i % 100 == 0 || y.abs() < 0.01 {
            println!("{:<12.2}\t{:<12.3}\t{:<12.3}\t{:<12.3}", y, area, length, height);
        }

        // Интегрируем площади батоксов по ширине методом трапеций
        if i > 0 {
            integrated_volume += (last_area + area) * 0.5 * step_size;
        }
        last_area = area;
    }

    // Сверяем полученный объем с эталонным расчетом через тетраэдры Гаусса
    let (mesh_volume, _) = calculate_hydrostatic(&mesh, Vec3::new(dx, 0., 0.), 0., 0., draught);
    
    println!("\n--- Верификация геометрии батоксов ---");
    println!("Объем через 3D тетраэдры (Гаусс):       {:.3} м³", mesh_volume);
    println!("Объем через 1D интеграл батоксов:       {:.3} м³", integrated_volume);
    
    let delta_percent = ((mesh_volume - integrated_volume).abs() * 100.0) / mesh_volume;
    println!("Погрешность дискретизации:              {:.3}%", delta_percent);

    // Проверяем схождение методов
    assert!(delta_percent < 1.0, "Интеграл площадей батоксов разошелся с объемом сетки!");
}
//
#[test]
fn hydrostatic_aabb_sofia() {
    let path = "src/tests/assets/hull.stl";
    let mesh = load(Path::new(path), 1000.).unwrap();
    let pose = &parry3d_f64::math::Pose::identity();
    let mesh = match mesh.split(pose, Vec3::Z, 5., 0.00001) {
        parry3d_f64::query::SplitResult::Pair(lover, _) => lover,
        parry3d_f64::query::SplitResult::Negative => panic!(),
        parry3d_f64::query::SplitResult::Positive => panic!(),
    };
    let dx = 65.25;
    let draught = 5.0; 
    let (rdx, rdy, rdz) = calculate_aabb(&mesh, Vec3::new(dx, 0., 0.), 0., 0., draught);
    let aabb = mesh.aabb(&parry3d_f64::math::Pose::identity());
    let (tdx, tdy, tdz) = (aabb.maxs.x - aabb.mins.x, aabb.maxs.y - aabb.mins.y, aabb.maxs.z - aabb.mins.z);

    println!("\n--- Верификация aabb ---");
    println!("результат: {:.3} {:.3} {:.3} м", rdx, rdy, rdz);
    println!("цель: {:.3} {:.3} {:.3} м", tdx, tdy, tdz);
    
    let delta_percent_x = ((tdx - rdx).abs() * 100.0) / tdx;
    let delta_percent_y = ((tdx - rdx).abs() * 100.0) / tdx;
    let delta_percent_z = ((tdx - rdx).abs() * 100.0) / tdx;
    let delta_percent = delta_percent_x.max(delta_percent_y).max(delta_percent_z);
    println!("Погрешность:  {:.3}%", delta_percent);

    // Проверяем схождение методов
    assert!(delta_percent < 1.0, "расчет aabb разошелся с целевым!");
}

#[test]
fn hydrostatic_cross_sofia() {
    let path = "src/tests/assets/Sofiya_4work.stl";
    let mesh = load(Path::new(path), 1000.).unwrap();
    let x = 65.25;
    let draught = 8.;    
    let plane = Plane::from_point_and_normal(Vec3::new(0.0, 0.0, draught), Vec3::new(0.0, 0.0, 1.0));
    let sliced = plane.slice_mesh(&mesh);
    let res = get_cross(Vec3::new(x, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0), &sliced.waterline_edges);
    let result = res.iter().map(|v| v.y).sorted_by(|a, b| PartialOrd::partial_cmp(&b, &a).unwrap()).next().unwrap();
    let (_, target, _) = calculate_cross_section(&mesh, x, draught);
    assert_eq!(result, target/2.);
}