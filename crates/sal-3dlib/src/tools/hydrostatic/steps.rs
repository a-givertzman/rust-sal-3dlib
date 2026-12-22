//! Последовательные параллельные сечения в неподвижной повёрнутой системе.
use super::{position, Hydrostatics};
use super::plane::{waterline_offset, ABOVE_EPS};
use super::sliced_mesh::WaterlineMoments;
use parry3d_f64::{math::Vec3, shape::TriMesh};
use rustc_hash::FxHashMap;
use std::collections::hash_map::Entry;

type Edge = (u32, u32);

// Поправки к призме и характеристики верхней ватерлинии одного слоя.
#[derive(Default)]
struct Layer {
    hi: f64,
    dz: f64,
    // Числители поправок до деления на 3 (V), 12 (X, Y) и 24 (Z относительно hi).
    dv: f64,
    dm: Vec3,
    line: WaterlineMoments,
    endpoint_sum: Vec3,
    segment_count: usize,
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

/// Одна серия для фиксированной пары углов. Уровни подаются по возрастанию
/// осадки, проекция на нормаль должна быть неубывающей.
/// Каждая грань учитывается один раз за каждое её вхождение в сетку.
/// Выдаёт индекс уровня, гидростатику, (площадь, центр), инерции и габариты.
/// Центры возвращаются в системе модели с тем же знаком Y, что у одиночных вызовов.
/// WITH_SIZE включается для прямой ватерлинии корпуса. В остальных
/// сериях габариты не накапливаются, в последнем аргументе передаётся (0, 0).
pub fn calculate_hydrostatic_steps<const WITH_SIZE: bool>(
    mesh: &TriMesh,
    center: Vec3,
    heel: f64,
    trim: f64,
    levels: &[f64],
    mut emit: impl FnMut(usize, Hydrostatics, (f64, Vec3), (f64, f64), (f64, f64)),
) {
    let pose = position(&center, heel, trim, 0.);
    let axis = pose.transform_vector(Vec3::Z);
    // На первом уровне нет нижних пересечений и площадь предыдущего
    // сечения равна нулю. Весь первый объём дают сами фрагменты граней.
    let mut previous_hi = 0.;
    let mut layers: Vec<_> = levels.iter().map(|&level| {
        let hi = level * axis.z;
        let dz = hi - previous_hi;
        previous_hi = hi;
        Layer {
            hi, dz,
            min_x: f64::INFINITY,
            min_y: f64::INFINITY,
            max_x: f64::NEG_INFINITY,
            max_y: f64::NEG_INFINITY,
            ..Layer::default()
        }
    }).collect();
    let points: Vec<_> = mesh.vertices().iter().map(|&v| {
        let p = pose.transform_point(v);
        // Первый уровень, на котором вершина уже не выше плоскости.
        // Для точки выше всей сетки индекс равен числу уровней.
        let first = layers.partition_point(|layer| p.z - layer.hi > ABOVE_EPS);
        (p, first)
    }).collect();

    let mut offsets = FxHashMap::<Edge, usize>::default();
    // Высота общего пересечения задана уровнем, храним только XY.
    let mut hits = Vec::<[f64; 2]>::new();
    for &ids in mesh.indices() {
        let [(a, ka), (b, kb), (c, kc)] = ids.map(|id| points[id as usize]);
        let first = ka.min(kb).min(kc);
        // Последний фрагмент грани даёт поправку даже без верхнего отрезка.
        let last = ka.max(kb).max(kc);
        let end = (last + 1).min(layers.len());
        let k = [ka, kb, kc];
        let p = [a, b, c];

        // Ребро пересекает уровни [start, stop). Первая грань заполняет
        // диапазон по мере отсечения, соседние читают те же точки.
        let edges = [(0usize, 1usize), (1, 2), (2, 0)].map(|(i, j)| {
            let start = k[i].min(k[j]);
            let stop = k[i].max(k[j]);
            let (offset, fill) = if start == stop {
                (0, false)
            } else {
                let key = (ids[i].min(ids[j]), ids[i].max(ids[j]));
                match offsets.entry(key) {
                    Entry::Occupied(entry) => (*entry.get(), false),
                    Entry::Vacant(entry) => {
                        let offset = hits.len();
                        hits.resize(offset + (stop - start), [0.; 2]);
                        entry.insert(offset);
                        (offset, true)
                    }
                }
            };
            (i, j, start, offset, fill)
        });

        // До первого слоя все вершины выше нижней границы, пересечений нет.
        let mut above = [true; 3];
        let mut ends = [Vec3::ZERO; 2];
        for (step, layer) in layers[first..end].iter_mut().enumerate() {
            let index = first + step;
            let hi = layer.hi;
            // k < index равносильно !(k > index - 1). Сохраняем оба конца
            // до перезаписи: одно ребро может пересекать обе границы слоя.
            let prev_above = above;
            let [prev_from, prev_to] = ends;
            above = k.map(|level| level > index);
            // В полигоне Z отсчитывается от верхней плоскости слоя.
            // Одно и то же расстояние используется в отсечении и интегралах.
            let distances = p.map(|v| {
                let d = v.z - hi;
                d - waterline_offset(d)
            });

            // Треугольник, ограниченный двумя параллельными плоскостями,
            // имеет не более пяти вершин. Сохраняем исходный порядок обхода.
            let mut poly = [Vec3::ZERO; 5];
            let mut len = 0usize;
            for &(i, j, start, offset, fill) in &edges {
                if k[i] == index {
                    poly[len] = Vec3::new(p[i].x, p[i].y, distances[i]);
                    len += 1;
                }
                if !prev_above[i] && prev_above[j] {
                    poly[len] = Vec3::new(prev_to.x, prev_to.y, -layer.dz);
                    len += 1;
                }
                if above[i] != above[j] {
                    let slot = offset + (index - start);
                    if fill {
                        // Один конец выше допуска, второй на плоскости или ниже.
                        // Поэтому |di - dj| > ABOVE_EPS и t уже лежит в [0, 1].
                        let t = distances[i] / (distances[i] - distances[j]);
                        hits[slot] = [
                            p[i].x + (p[j].x - p[i].x) * t,
                            p[i].y + (p[j].y - p[i].y) * t,
                        ];
                    }
                    let [x, y] = hits[slot];
                    let hit = Vec3::new(x, y, 0.);
                    poly[len] = hit;
                    len += 1;
                    ends[above[j] as usize] = hit;
                }
                if prev_above[i] && !prev_above[j] {
                    poly[len] = Vec3::new(prev_from.x, prev_from.y, -layer.dz);
                    len += 1;
                }
            }

            // На [first, last) есть ровно два перехода между сторонами
            // плоскости, даже если при касании их точки совпадают.
            if index < last {
                let [from, to] = ends;
                layer.line.add(from, to);
                layer.endpoint_sum += from + to;
                layer.segment_count += 1;
                if WITH_SIZE {
                    layer.min_x = layer.min_x.min(from.x).min(to.x);
                    layer.min_y = layer.min_y.min(from.y).min(to.y);
                    layer.max_x = layer.max_x.max(from.x).max(to.x);
                    layer.max_y = layer.max_y.max(from.y).max(to.y);
                }
            }

            // Поправка к призме предыдущего сечения относительно верхней
            // плоскости. Интегралы линейной высоты и её первых моментов.
            for pair in poly[1..len].windows(2) {
                let (p, q, r) = (poly[0], pair[0], pair[1]);
                let s = ((q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x)) * 0.5;
                let (d, e, f) = (p.z, q.z, r.z);
                let sum = d + e + f;
                layer.dv += s * sum;
                // По Z те же веса дают sum² + d² + e² + f² относительно hi.
                layer.dm += (p * (sum + d) + q * (sum + e) + r * (sum + f)) * s;
            }
        }
    }
    drop(offsets);
    drop(hits);
    drop(points);

    let mut volume = 0.0_f64;
    let mut moment = Vec3::ZERO;
    let mut area = 0.0_f64;
    let mut centroid = Vec3::ZERO;
    let mut lo = 0.;
    // Начальные объём и моменты нулевые. Призму предыдущего сечения
    // добавляем при выдаче, когда известны все поправки текущего слоя.
    for (index, (layer, &level)) in layers.into_iter().zip(levels).enumerate() {
        let Layer {
            hi, dz, dv, dm, line, endpoint_sum, segment_count, min_x, min_y, max_x, max_y,
        } = layer;
        // Перенос момента по Z от верхней плоскости слоя к началу координат.
        let dv = dv / 3.;
        let dm = Vec3::new(dm.x / 12., dm.y / 12., hi * dv + dm.z / 24.);
        let prism = area * dz;
        volume += prism + dv;
        moment += Vec3::new(centroid.x, centroid.y, (lo + hi) * 0.5) * prism + dm;
        let buoyancy = if volume.abs() > f64::EPSILON {
            pose.inverse_transform_point(moment / volume)
        } else {
            Vec3::ZERO
        };
        // Как у SlicedMesh: при касании центр вырожденного контура
        // определяется по его концам. Пустая ватерлиния обработана ниже.
        let (signed_area, local, inertia) = line.finish(|| {
            endpoint_sum / (2 * segment_count.max(1)) as f64
        });
        area = signed_area;
        centroid = local;
        let wl = if segment_count == 0 {
            center + Vec3::Z * level
        } else {
            pose.inverse_transform_point(Vec3::new(local.x, local.y, hi))
        };
        let size = if WITH_SIZE {
            ((max_x - min_x).max(0.), (max_y - min_y).max(0.))
        } else {
            (0., 0.)
        };
        emit(
            index,
            Hydrostatics {
                volume: volume.abs(),
                center_of_buoyancy: Vec3::new(buoyancy.x, -buoyancy.y, buoyancy.z),
            },
            (area.abs(), Vec3::new(wl.x, -wl.y, wl.z)),
            inertia,
            size,
        );
        lo = hi;
    }
}
