//! Matrices and Euler angles, bit by bit.

use crate::common::{assert_same_text, has_same_math, parse_f32, text, Rng};
use crate::dump;
use sb_fbx::euler;
use sb_fbx::interchange::{InterchangeHandedness, InterchangeJoint, InterchangeSkeleton, InterchangeTransform};
use sb_io::{Matrix4x4, Quaternion, Vector3, Vector4};

struct Tokens<'a>(std::str::Split<'a, char>);

impl<'a> Tokens<'a> {
    fn new(line: &'a str) -> Self {
        Self(line.split(' '))
    }

    fn word(&mut self) -> &'a str {
        self.0.next().unwrap()
    }

    fn vector(&mut self) -> Vector3 {
        let [x, y, z] = [(); 3].map(|()| parse_f32(self.word()));
        Vector3::new(x, y, z)
    }

    fn quaternion(&mut self) -> Quaternion {
        let [x, y, z, w] = [(); 4].map(|()| parse_f32(self.word()));
        Quaternion::new(x, y, z, w)
    }

    fn transform(&mut self) -> InterchangeTransform {
        InterchangeTransform { translation: self.vector(), rotation: self.quaternion(), scale: self.vector() }
    }

    fn rest(self) -> String {
        self.0.collect::<Vec<_>>().join(" ")
    }
}

/// As C# gives it: all NaN where there is none.
fn inverse(matrix: &Matrix4x4) -> Matrix4x4 {
    matrix.invert().unwrap_or(Matrix4x4::from_rows([Vector4::splat(f32::NAN); 4]))
}

/// These need no function of the system, so they are exact everywhere.
#[test]
fn matrices_have_the_same_bits() {
    for line in text("numerics.txt").lines() {
        let mut tokens = Tokens::new(line);
        let (first, second) = (tokens.transform(), tokens.transform());
        let matrix = first.to_matrix();
        let product = matrix * second.to_matrix();
        let actual = [matrix, product, inverse(&product)].map(|m| dump::matrix(&m)).join(" ");
        assert_eq!(actual, tokens.rest(), "{line}");
    }
}

#[test]
fn matrices_of_any_numbers_have_the_same_bits() {
    let mut rng = Rng(4);
    for line in text("matrices.txt").lines() {
        let [a, b] = [(); 2].map(|()| {
            Matrix4x4::from_rows([(); 4].map(|()| {
                let [x, y, z, w] = [(); 4].map(|()| rng.float(2.0));
                Vector4::new(x, y, z, w)
            }))
        });
        assert_eq!([a * b, inverse(&a)].map(|m| dump::matrix(&m)).join(" "), line);
    }
}

#[test]
fn euler_angles_have_the_same_bits() {
    let expected = text("euler.txt");
    let mut actual = String::new();
    for line in expected.lines() {
        let mut tokens = Tokens::new(line);
        if tokens.word() == "from" {
            let (degrees, order) = (tokens.vector(), tokens.word().parse().unwrap());
            let rotation = euler::from_degrees(degrees, order);
            actual += &format!("from {} {order} {}\n", dump::vector(degrees), dump::quaternion(rotation));
        } else {
            let (rotation, previous) = (tokens.quaternion(), tokens.vector());
            let (angles, near) = (euler::to_degrees(rotation), euler::to_degrees_near(rotation, previous));
            let [rotation, previous, angles, near] =
                [dump::quaternion(rotation), dump::vector(previous), dump::vector(angles), dump::vector(near)];
            actual += &format!("to {rotation} {previous} {angles} {near}\n");
        }
    }
    if has_same_math() {
        assert_same_text("euler.txt", &actual, &expected);
        return;
    }
    // Close to 180 degrees, another last bit can give the other sign, so only half of it is compared: the rotations
    let rotations =
        |text: &str| text.lines().filter(|l| l.starts_with("from")).map(|l| format!("{l}\n")).collect::<String>();
    assert_same_text("euler.txt", &rotations(&actual), &rotations(&expected));
}

#[test]
fn mirrors_negate_one_axis() {
    let (v, q) = (Vector3::new(1.0, 2.0, 3.0), Quaternion::new(1.0, 2.0, 3.0, 4.0));
    let mirrored = |by: InterchangeHandedness| (by.mirror_vector(v), by.mirror_rotation(q));
    let x = (Vector3::new(-1.0, 2.0, 3.0), Quaternion::new(1.0, -2.0, -3.0, 4.0));
    let z = (Vector3::new(1.0, 2.0, -3.0), Quaternion::new(-1.0, -2.0, 3.0, 4.0));
    assert_eq!(mirrored(InterchangeHandedness::FlipX), x);
    assert_eq!(mirrored(InterchangeHandedness::FlipZ), z);
}

fn joint(parent: Option<usize>, x: f32) -> InterchangeJoint {
    let rest = InterchangeTransform { translation: Vector3::new(x, 0.0, 0.0), ..InterchangeTransform::IDENTITY };
    InterchangeJoint { name: format!("joint {x}"), parent, rest }
}

#[test]
fn rest_poses_follow_parents_in_any_order() {
    let x_of = |joints: Vec<InterchangeJoint>| {
        let world = InterchangeSkeleton { joints, ..Default::default() }.rest_world();
        world.map(|world| world.iter().map(|m| m.m41).collect::<Vec<_>>()).ok()
    };
    assert_eq!(x_of(vec![]), Some(vec![]));
    assert_eq!(x_of(vec![joint(Some(2), 1.0), joint(None, 2.0), joint(Some(1), 4.0)]), Some(vec![7.0, 2.0, 6.0]));
    // C# gives a joint in a circle no place at all
    assert_eq!(x_of(vec![joint(Some(0), 1.0)]), None);
    assert_eq!(x_of(vec![joint(None, 1.0), joint(Some(2), 1.0), joint(Some(1), 1.0)]), None);
    assert_eq!(x_of(vec![joint(Some(1), 1.0)]), None);
    // A chain far deeper than a stack
    let chain = (0..200_000usize).map(|i| joint(if i == 199_999 { None } else { Some(i + 1) }, 1.0)).collect();
    assert_eq!(x_of(chain).unwrap()[0], 200_000.0);
}
