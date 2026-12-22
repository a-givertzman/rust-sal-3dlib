use parry3d_f64::math::Vec3;
use std::ops::Range;

/// Представляет собой геометрию корпуса в границах одной шпации
pub struct Slice {
    pub x_start: f64,
    pub x_end: f64,
    pub points: Vec<Vec3>,
    pub poly_ranges: Vec<Range<usize>>,
}

impl Slice {
    /// Объёмы шпации для заданных неубывающих уровней Z.
    pub fn calculate_displacements(&self, z_levels: &[f64]) -> Vec<(f64, f64)> {
        if z_levels.is_empty() {
            return Vec::new();
        }
        let mut results = vec![(0., 0.); z_levels.len()];
        self.calculate_layers(z_levels, &mut results);
        results
    }

    /// Адаптивная сетка с крайними точками для интерполяции.
    pub fn calculate_displacements_by_steps(&self, step: f64) -> Vec<(f64, f64)> {
        if step <= 0. || self.points.is_empty() {
            return Vec::new();
        }
        let (draught_min, draught_max) = self.points.iter().fold(
            (f64::MAX, f64::MIN),
            |(lo, hi), p| (lo.min(p.z), hi.max(p.z)),
        );
        let mut levels = Vec::new();
        let mut results = vec![(f64::MIN, 0.)];
        let mut current_step = step / 30.;
        let mut draught = draught_min;
        let mut next_draught = draught + current_step;
        // Как в исходной сетке, два первых интервала имеют одинаковый шаг.
        while draught < draught_max {
            levels.push(draught);
            results.push((0., 0.));
            assert!(next_draught > draught);
            draught = next_draught;
            next_draught = draught + current_step;
            current_step = (current_step * 1.5).min(step);
        }
        levels.push(draught_max);
        results.push((0., 0.));
        let full_volume = self.calculate_layers(&levels, &mut results[1..]);
        results.push((f64::MAX, full_volume));
        results
    }

    // До сборки в каждой паре хранятся ориентированная площадь проекции
    // фрагментов слоя и утроенная поправка объёма относительно его верха.
    fn calculate_layers(&self, levels: &[f64], layers: &mut [(f64, f64)]) -> f64 {
        let mut indices = [0usize; 16];
        let mut buf_in = [Vec3::ZERO; 16];
        for range in &self.poly_ranges {
            let poly = &self.points[range.clone()];
            let mut first = levels.len();
            let mut last = 0;
            for (i, p) in poly.iter().enumerate() {
                let k = levels.partition_point(|&z| z < p.z);
                indices[i] = k;
                first = first.min(k);
                last = last.max(k);
            }

            // Выпуклый фрагмент после отсечения по X имеет два перехода
            // через ватерлинию. В первом слое нижних пересечений ещё нет.
            let mut ends = [Vec3::ZERO; 2];
            let mut lo = levels[0];
            let end = (last + 1).min(levels.len());
            for index in first..end {
                let hi = levels[index];
                let lower = lo - hi;
                let [prev_from, prev_to] = ends;
                let mut len = 0;
                for i in 0..poly.len() {
                    let j = (i + 1) % poly.len();
                    let (ki, kj) = (indices[i], indices[j]);
                    let a = poly[i];
                    // Интервал (lo, hi] относит горизонтальную грань к одному слою.
                    if ki == index {
                        buf_in[len] = Vec3::new(a.x, a.y, a.z - hi);
                        len += 1;
                    }
                    if ki < index && kj >= index {
                        buf_in[len] = Vec3::new(prev_to.x, prev_to.y, lower);
                        len += 1;
                    }
                    if (ki > index) != (kj > index) {
                        let b = poly[j];
                        let t = ((hi - a.z) / (b.z - a.z)).clamp(0., 1.);
                        let hit = Vec3::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, 0.);
                        ends[(kj > index) as usize] = hit;
                        buf_in[len] = hit;
                        len += 1;
                    }
                    if ki >= index && kj < index {
                        buf_in[len] = Vec3::new(prev_from.x, prev_from.y, lower);
                        len += 1;
                    }
                }

                let (area_delta, volume_delta) = &mut layers[index];
                let p = buf_in[0];
                for pair in buf_in[1..len].windows(2) {
                    let (q, r) = (pair[0], pair[1]);
                    let s = ((q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x)) * 0.5;
                    *area_delta += s;
                    *volume_delta += s * (p.z + q.z + r.z);
                }
                lo = hi;
            }
        }

        // Первый уровень включает всю нижнюю часть шпации. На дне объём
        // равен нулю, но площадь уже нужна для призмы следующего слоя.
        let mut area = -layers[0].0;
        // При смене обхода граней база и приращения меняют знак вместе.
        // Как в гидростатике, модуль берём только при выдаче объёма.
        let mut volume = layers[0].1 / 3.;
        let mut lo = levels[0];
        layers[0] = (lo, volume.abs());
        for (&hi, layer) in levels[1..].iter().zip(&mut layers[1..]) {
            volume += area * (hi - lo) + layer.1 / 3.;
            area -= layer.0;
            *layer = (hi, volume.abs());
            lo = hi;
        }
        layers[layers.len() - 1].1
    }
}
