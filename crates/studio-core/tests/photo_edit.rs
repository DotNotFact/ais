//! E01: synthetic RGBA arrays. No filesystem, decoder, UI or engines.
use std::num::NonZeroUsize;
use studio_core::photo_edit::{EditError, Mask, Photo};

fn session(w: usize, h: usize, pixels: Vec<[u8; 4]>) -> Photo {
    Photo::new(w, h, pixels, NonZeroUsize::new(2).unwrap()).unwrap()
}

#[test]
fn two_overlapping_edits_and_two_undos_are_exact() {
    let source: Vec<_> = (0..35).map(|i| [i, 255 - i, 19, i % 2 * 255]).collect();
    let mut photo = session(7, 5, source.clone());
    let mut object = vec![false; 35];
    object[16] = true;
    let first = Mask::new(7, 5, &object, 1).unwrap();
    let red = [255, 0, 0, 255];
    let blue = [0, 0, 255, 255];
    assert_eq!(photo.apply(&first, &[red; 35]), Ok(9));
    let after_first = photo.pixels().to_vec();
    assert_eq!(after_first[16], red);
    assert_eq!(after_first[15], [135, 120, 9, 255]);
    assert_eq!(after_first[8], [255, 0, 0, 128]);
    for (i, p) in source.iter().enumerate() {
        if !(1..=3).contains(&(i % 7)) || !(1..=3).contains(&(i / 7)) {
            assert_eq!(after_first[i], *p, "unexpected change at {i}");
        }
    }
    let table: Vec<_> = (0..35).map(|i| i >= 21).collect();
    let second = Mask::new(7, 5, &table, 0).unwrap();
    assert_eq!(photo.apply(&second, &[blue; 35]), Ok(14));
    assert_eq!(&photo.pixels()[..21], &after_first[..21]);
    assert_eq!(&photo.pixels()[21..], &[blue; 14]);
    assert!(photo.undo());
    assert_eq!(photo.pixels(), after_first);
    assert!(photo.undo());
    assert_eq!(photo.pixels(), source);
    assert!(!photo.undo());
}

#[test]
fn independent_boundary_oracle_including_corners_and_empty_selection() {
    for bits in 0..64 {
        let selection: Vec<_> = (0..6).map(|i| bits & (1 << i) != 0).collect();
        for radius in 0..=2 {
            let mask = Mask::new(3, 2, &selection, radius).unwrap();
            let original = [[17, 26, 35, 255]; 6];
            let mut photo = session(3, 2, original.to_vec());
            photo.apply(&mask, &[[255; 4]; 6]).unwrap();
            for i in 0_usize..6 {
                let inside = (0_usize..6).any(|j| {
                    selection[j]
                        && (i % 3).abs_diff(j % 3).max((i / 3).abs_diff(j / 3))
                            <= usize::from(radius)
                });
                assert_eq!(photo.pixels()[i] != original[i], inside);
                let mut corrupted = original;
                corrupted[i][3] -= 1;
                let before = session(3, 2, original.to_vec());
                let check = before.verify_outside(&mask, &corrupted);
                if inside {
                    assert!(check.is_ok());
                } else {
                    assert_eq!(check, Err(EditError::Outside { x: i % 3, y: i / 3 }));
                }
            }
        }
    }
}

#[test]
fn invalid_inputs_and_noops_do_not_consume_history() {
    assert!(Mask::new(usize::MAX, 2, &[], 0).is_err());
    assert!(Mask::new(0, 1, &[], 0).is_err());
    assert!(Mask::new(2, 1, &[true], 0).is_err());
    let mut photo = session(2, 1, vec![[0; 4]; 2]);
    let mask = Mask::new(2, 1, &[true, false], 0).unwrap();
    let rotated = Mask::new(1, 2, &[true, false], 0).unwrap();
    assert_eq!(
        photo.apply(&rotated, &[[255; 4]; 2]),
        Err(EditError::Dimensions)
    );
    assert_eq!(photo.apply(&mask, &[]), Err(EditError::Dimensions));
    for n in 1..=3 {
        assert_eq!(photo.apply(&mask, &[[n; 4]; 2]), Ok(1));
    }
    assert_eq!(photo.apply(&mask, &[[3; 4]; 2]), Ok(0));
    assert!(photo.undo());
    assert!(photo.undo());
    assert_eq!(photo.pixels(), &[[1; 4], [0; 4]]);
    assert!(!photo.undo());
}
