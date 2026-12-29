use super::{black, model::Shell};
use sb_assets::Tpf;
use sb_containers::ReadOptions;
use sb_io::{SoulsFile, Vector3};
use std::{fs, path::Path};
fn bytes(name: &str) -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/light-shell").join(name)).unwrap()
}

fn compare(case: &str, actual: &[u8]) {
    let expected = bytes(&format!("{case}.after"));
    let first = actual.iter().zip(&expected).position(|(a, b)| a != b);
    assert_eq!((first, actual.len()), (None, expected.len()), "{case}");
}

#[test]
fn flver0_flver2_legacy_and_modern_binders_match_csharp() {
    let input = [
        [-1., 4., 3.],
        [1., 4., 3.],
        [1., 2., 3.],
        [0., 1., 2.],
        [0., 1., 2.],
        [0., 1., 2.],
        [-3., 5., 3.],
        [-3., 5., 1.],
        [-3., 0., 3.],
    ]
    .map(|[x, y, z]| Vector3::new(x, y, z));
    for (case, map, plain) in [
        ("legacy", "m99_00_00_00", true),
        ("bnd3", "m30_99_00_00", false),
        ("bnd4", "m99_00_00_00", true),
        ("ds3", "m99_00_00_00", true),
        ("loose", "m30_99_00_00", false),
    ] {
        let shell = Shell::open(&bytes(&format!("{case}.before")), &ReadOptions::default()).unwrap().unwrap();
        assert_eq!(shell.plain, plain, "{case}");
        let actual = shell
            .build(
                &input,
                "m30_00_00_00_999992",
                &format!("{map}_100001"),
                "m30_00_00_00",
                map,
                (case != "bnd3").then_some("m99_light"),
            )
            .unwrap();
        compare(case, &actual);
    }
}
#[test]
fn black_texture_matches_csharp_with_and_without_a_dxt1_donor() {
    for case in ["bc1", "fallback"] {
        let input = bytes(&format!("{case}.before"));
        let donor = Tpf::from_bytes(&input).unwrap();
        let black = black::make(&[(1, None), (input.len() as u64, Some(&donor))], "m99_light").unwrap().unwrap();
        assert_eq!(black.source, 1);
        compare(case, &black.tpf.to_bytes().unwrap());
        assert_eq!(donor.to_bytes().unwrap(), input);
    }
}
