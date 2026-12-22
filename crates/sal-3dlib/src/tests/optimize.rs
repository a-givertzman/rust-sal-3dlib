#![cfg(test)]

use crate::{io::{stl, trimesh}, tools::{baby_shark_to_trimesh, properties, trimesh_to_baby_shark}};
use baby_shark::{
    decimation::{ConstantErrorDecimationCriteria, EdgeDecimator},
    mesh::corner_table::CornerTableD,
};
use parry3d_f64::{math::{Pose, Vec3}, shape::{TriMesh, Triangle}};
use std::{collections::BTreeMap, path::Path};

#[test]
fn optimize_sofia() {
    check_sofia("src/tests/assets/hull.stl");
}

#[test]
fn optimize_sofia2() {
    check_sofia("src/tests/assets/Sofiya_4work.stl");
}

// Индексы после децимации меняются. Сопоставляем только дефектные грани
// по координатам, независимо от порядка вершин и с учётом повторов.
type BadFaces = BTreeMap<[[u64; 3]; 3], usize>;

fn face_key(points: [Vec3; 3]) -> [[u64; 3]; 3] {
    let mut key = points.map(|p| p.to_array().map(|x| if x == 0. { 0 } else { x.to_bits() }));
    key.sort_unstable();
    key
}

// Переносим только известные дефекты в систему координат следующего этапа.
fn transformed(bad: &BadFaces, transform: impl Fn(Vec3) -> Vec3) -> BadFaces {
    let mut result = BadFaces::new();
    for (&face, &count) in bad {
        let points = face.map(|v| transform(Vec3::from(v.map(f64::from_bits))));
        *result.entry(face_key(points)).or_default() += count;
    }
    result
}

fn rounded(v: Vec3) -> Vec3 {
    Vec3::from(v.as_vec3().to_array().map(f64::from))
}

fn inspect(label: &str, stage: &str, faces: impl Iterator<Item = Triangle>,
           previous: &mut BadFaces) -> (usize, usize) {
    let mut current = BadFaces::new();
    let (mut total, mut bad, mut new, mut coincident) = (0usize, 0usize, 0usize, 0usize);
    for (i, t) in faces.enumerate() {
        total += 1;
        // Сравниваем в координатах данного этапа.
        if t.normal().is_some() { continue; }
        bad += 1;
        coincident += (t.a == t.b || t.b == t.c || t.c == t.a) as usize;
        let key = face_key([t.a, t.b, t.c]);
        let count = current.entry(key).or_default();
        *count += 1;
        if *count > previous.get(&key).copied().unwrap_or(0) {
            new += 1;
            if new == 1 {
                println!("{label} stage={stage} first_new_face={i} a={:?} b={:?} c={:?}", t.a, t.b, t.c);
            }
        }
    }
    println!("{label} stage={stage} faces={total} bad={bad} new={new} coincident={coincident}");
    *previous = current;
    (bad, new)
}

fn corners(table: &CornerTableD) -> impl Iterator<Item = Triangle> + '_ {
    table.faces().map(move |face| {
        let (a, b, c) = table.face_vertices(face);
        let [a, b, c] = [a, b, c].map(|id| {
            let v = table.vertex_position(id);
            Vec3::new(v.x, v.y, v.z)
        });
        Triangle::new(a, b, c)
    })
}

fn check_path(label: &str, src: TriMesh, mut previous: BadFaces) -> bool {
    let inherited = (previous.values().sum::<usize>(), 0);
    assert_eq!(inspect(label, "input_mesh", src.triangles(), &mut previous), inherited);
    // Раскрываем optimize_trimesh для диагностики промежуточного CornerTable.
    // Децимация выполняется один раз на каждый вариант входных координат.
    let mut table = trimesh_to_baby_shark(&src);
    assert_eq!(inspect(label, "before_decimate", corners(&table), &mut previous), inherited);
    let mut decimator = EdgeDecimator::new()
        .decimation_criteria(ConstantErrorDecimationCriteria::new(0.1))
        .keep_boundary(true);
    decimator.decimate(&mut table);
    assert_eq!(inspect(label, "after_decimate", corners(&table), &mut previous), inherited);
    let opt = baby_shark_to_trimesh(&table).unwrap();
    assert_eq!(inspect(label, "before_write", opt.triangles(), &mut previous), inherited);

    // Проверяем оба пути выдачи и реальное повторное открытие _opt.stl.
    let (vertices, indices) = trimesh::data(&opt).unwrap();
    let bytes = stl::serialize(&vertices, &indices).unwrap();
    let path = std::env::temp_dir().join(format!("sal-{}-{:?}_opt.stl",
        std::process::id(), std::thread::current().id()));
    let response = trimesh::write_with_bytes(&path, &opt).unwrap();
    let file = std::fs::read(&path).unwrap();
    let restored = trimesh::load(&path, 1.).unwrap();
    std::fs::remove_file(path).unwrap();
    assert!(file == response, "{label} saved STL differs from response");
    assert!(file == bytes, "{label} STL writers differ");
    assert_eq!(bytes.len(), 84 + 50 * indices.len());
    assert_eq!(restored.indices().len(), indices.len());
    previous = transformed(&previous, rounded);
    let faces = restored.triangles().zip(indexed(&vertices, &indices))
        .zip(bytes[84..].chunks_exact(50)).map(|((t, expected), record)| {
            assert_eq!([t.a, t.b, t.c], [expected.a, expected.b, expected.c]);
            let normal: [f32; 3] = std::array::from_fn(|i|
                f32::from_le_bytes(record[4*i..4*i+4].try_into().unwrap()));
            assert_eq!(normal, expected.normal().unwrap_or(Vec3::ZERO).as_vec3().to_array());
            t
        });
    assert_eq!(inspect(label, "output_stl_f32", faces, &mut previous), inherited);

    // Высота средней вершины коллинеарной грани Софии и привязка
    // в пределах допуска. Независимые сечения служат эталоном моментов.
    let z = 5.483788013458252;
    super::hydrostatic::compare_grid(label, &restored, &[0., 15.], &[0., -5.],
        &[2., z, 10.]);
    super::hydrostatic::compare_grid(label, &restored, &[0.], &[0.], &[z + 5e-8]);

    let a = src.aabb(&Pose::identity());
    let b = opt.aabb(&Pose::identity());
    let (v0, c0) = properties(&src, 1.);
    let (v1, c1) = properties(&opt, 1.);
    let min_delta = (a.mins - b.mins).length();
    let max_delta = (a.maxs - b.maxs).length();
    let volume_delta = (v0 - v1).abs();
    let center_delta = (c0 - c1).len();
    println!("{label} min_delta={min_delta} max_delta={max_delta} volume_delta={volume_delta} center_delta={center_delta}");
    min_delta <= 0.1 && max_delta <= 0.1
        && volume_delta <= 100. && center_delta <= 0.1
}

fn indexed<'a>(vertices: &'a [[f32; 3]], indices: &'a [[usize; 3]]) -> impl Iterator<Item = Triangle> + 'a {
    indices.iter().map(move |ids| {
        let [a, b, c] = ids.map(|id| Vec3::from(vertices[id].map(f64::from)));
        Triangle::new(a, b, c)
    })
}

fn check_sofia(path: &str) {
    let (mut vertices, indices) = stl::parse(&std::fs::read(path).unwrap()).unwrap();
    let mut input = BadFaces::new();
    assert_eq!(inspect(path, "source_mm", indexed(&vertices, &indices), &mut input), (0, 0));

    let reference = check_path(
        &format!("{path} library"),
        trimesh::load(Path::new(path), 1000.).unwrap(),
        transformed(&input, |v| v * 0.001),
    );

    // init_sofia_models.py: binary STL в мм → деление в f64 → запись метров в f32.
    // Повторный разбор объединяет совпавшие вершины так же, как ParsedModel::shape.
    for v in &mut vertices {
        *v = v.map(|x| (f64::from(x) / 1000.) as f32);
    }
    let bytes = stl::serialize(&vertices, &indices).unwrap();
    let (vertices, indices) = stl::parse(&bytes).unwrap();
    let mut previous = transformed(&input, |v| rounded(v / 1000.));
    assert_eq!(inspect(path, "server_input_f32", indexed(&vertices, &indices), &mut previous), (2, 2));
    let server = check_path(
        &format!("{path} server"),
        trimesh::build(&vertices, &indices).unwrap(),
        previous,
    );
    assert!(reference && server, "{path} library_ok={reference} server_ok={server}");
}
