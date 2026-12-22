use parry3d_f64::{math::Vec3, shape::Triangle};
use std::io::Cursor;
use sal_core::error::Error;

/// Парсинг из массива бинарных данных в формате бинарного stl,
/// возвращает массив вершин + массив индексов
pub fn parse(data: &[u8]) -> Result<(Vec<[f32; 3]>, Vec<[usize; 3]>), Error> {
    let error = Error::new("io.stl", "parse");
    let cursor = Cursor::new(&data);
    let mut reader = std::io::BufReader::new(cursor);
    
    let stl_mesh = stl_io::read_stl(&mut reader)
        .map_err(|err| error.pass_with("stl_io::read_stl", err.to_string()))?;

    // 1. Выгружаем вершины
    let vertices = stl_mesh
        .vertices
        .iter()
        .map(|v| v.0)
        .collect::<Vec<_>>();

    // 2. Формируем массив индексов
    let indices = stl_mesh
        .faces
        .into_iter()
        .map(|f| f.vertices)
        .collect::<Vec<_>>();
    
    Ok((vertices, indices))
}

/// Нормаль по записываемым координатам STL после округления до f32.
/// Вычисляем её в f64, как при чтении в TriMesh. Для вырожденной грани возвращаем ноль.
pub fn facet_normal(points: [[f32; 3]; 3]) -> [f32; 3] {
    let [a, b, c] = points.map(|p| Vec3::from(p.map(f64::from)));
    Triangle::new(a, b, c).normal().unwrap_or(Vec3::ZERO).as_vec3().to_array()
}

pub(super) fn facet(points: [[f32; 3]; 3]) -> stl_io::Triangle {
    stl_io::Triangle {
        normal: stl_io::Vector(facet_normal(points)),
        vertices: points.map(stl_io::Vector),
    }
}

/// Сериализация в массив бинарных данных в формате бинарного stl
pub fn serialize(vertices: &[[f32; 3]], indices: &[[usize; 3]]) -> Result<Vec<u8>, Error> {
    let error = Error::new("io.stl", "serialize_stl");

    let mut triangles = Vec::with_capacity(indices.len());

    for idx in indices {
        // 1. Безопасно извлекаем индексы вершин (избегаем panic при некорректных данных)
        let i0 = idx[0];
        let i1 = idx[1];
        let i2 = idx[2];

        // Проверяем, что индексы не выходят за границы массива вершин
        if i0 >= vertices.len() || i1 >= vertices.len() || i2 >= vertices.len() {
            return Err(error.err(format!(
                "Index out of bounds: vertices len {}, but indices are [{}, {}, {}]",
                vertices.len(), i0, i1, i2
            )));
        }

        triangles.push(facet([vertices[i0], vertices[i1], vertices[i2]]));
    }

    // Запись в бинарный STL-формат в буфер памяти
    let mut binary_stl = Vec::new();
    stl_io::write_stl(&mut binary_stl, triangles.iter())
        .map_err(|err| error.pass_with("stl_io::write_stl", err.to_string()))?;

    Ok(binary_stl)
}