//! Blending transforms and turning them into matrices.

use crate::{assert_same, fixture, floats, Values};
use sb_anim::QsTransform;

#[test]
fn blends_and_matrices_match() {
    let data = fixture("transforms.bin");
    let mut values = Values(&data);
    while !values.0.is_empty() {
        let (a, b, blend, weight) = (values.transform(), values.transform(), values.transform(), values.f32());
        let what = format!("{a:?}");
        assert_same(&floats(&blend), &floats(&QsTransform::lerp(weight, &a, &b)), &what);
        for matrix in [a.matrix(), a.scale_matrix()] {
            let expected: [f32; 16] = std::array::from_fn(|_| values.f32());
            assert_same(&expected, matrix.rows().map(|row| [row.x, row.y, row.z, row.w]).as_flattened(), &what);
        }
    }
}
