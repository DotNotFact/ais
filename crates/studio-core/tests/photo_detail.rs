use std::num::NonZeroUsize;
use studio_core::photo_edit::{EditError, Mask, Method, Photo, Rates};

fn source() -> Photo {
    session(vec![[60, 90, 75, 255]; 20])
}

fn session(pixels: Vec<[u8; 4]>) -> Photo {
    Photo::new(5, 4, pixels, NonZeroUsize::new(2).unwrap()).unwrap()
}

fn object() -> Mask {
    let mut selected = [false; 20];
    selected[6] = true;
    selected[7] = true;
    selected[11] = true;
    Mask::new(5, 4, &selected, 0).unwrap()
}

#[test]
fn quote_is_for_actual_crop_and_scale_before_any_change() {
    let image = source();
    let exact = image
        .plan(&object(), Method::Exact, 4, Rates::default())
        .unwrap();
    let quote = exact.estimate();
    assert_eq!(quote.origin, (1, 1));
    assert_eq!(quote.region, (2, 2));
    assert_eq!(quote.output, (2, 2));
    assert_eq!(quote.rgba_bytes, 16);
    assert_eq!(quote.cost_micro_rub, None);
    assert_eq!(quote.expected_ms, None);
    assert_eq!(exact.coverage(), &[255, 255, 255, 0]);
    let paid = Rates {
        micro_rub_per_mp: Some(1_500_000),
        ms_per_mp: Some(100_000),
    };
    let detail = image.plan(&object(), Method::Detail(2), 16, paid).unwrap();
    let estimate = detail.estimate();
    assert_eq!(estimate.output, (4, 4));
    assert_eq!(estimate.rgba_bytes, 64);
    assert_eq!(estimate.cost_micro_rub, Some(24));
    assert_eq!(estimate.expected_ms, Some(2));
    assert!(matches!(
        image.plan(&object(), Method::Detail(2), 15, paid),
        Err(EditError::Budget)
    ));
    assert!(image.plan(&object(), Method::Detail(1), 16, paid).is_err());
    let empty = Mask::new(5, 4, &[false; 20], 1).unwrap();
    assert!(image.plan(&empty, Method::Exact, 20, paid).is_err());
}

#[test]
fn rejecting_keeps_both_versions_accepting_changes_only_object_and_undo_restores() {
    let mut image = source();
    let plan = image
        .plan(&object(), Method::Detail(2), 16, Rates::default())
        .unwrap();
    let original = image.pixels().to_vec();
    let mut output = [[255, 0, 0, 255]; 16];
    output[0] = [0, 255, 255, 0];
    assert!(plan.compare((8, 2), &output).is_err());
    assert!(plan.compare((4, 4), &output[..15]).is_err());
    let preview = plan.compare((4, 4), &output).unwrap();
    assert_eq!(preview.after()[0], [255, 0, 0, 191]);
    assert_eq!(preview.after()[3], plan.before()[3]);
    drop(preview);
    assert_eq!(image.pixels(), original);
    assert!(!image.undo());
    let preview = plan.compare((4, 4), &output).unwrap();
    assert_eq!(preview.accept(&mut image), Ok(3));
    for (i, pixel) in image.pixels().iter().enumerate() {
        assert_eq!(*pixel != original[i], [6, 7, 11].contains(&i));
    }
    assert_eq!(preview.accept(&mut image), Err(EditError::Stale));
    assert!(image.undo());
    assert_eq!(image.pixels(), original);
}

#[test]
fn exact_mode_includes_feather_and_only_blends_once() {
    let mut photo = session(vec![[0, 0, 0, 255]; 20]);
    let mut selection = photo.selection();
    selection
        .brush(&[(0, 0)], 0, studio_core::photo_edit::Mode::Add)
        .unwrap();
    let plan = photo
        .plan(
            &selection.mask(1).unwrap(),
            Method::Exact,
            4,
            Rates::default(),
        )
        .unwrap();
    assert_eq!(plan.estimate().origin, (0, 0));
    assert_eq!(plan.estimate().region, (2, 2));
    let preview = plan.compare((2, 2), &[[255; 4]; 4]).unwrap();
    assert_eq!(preview.after()[1], [128, 128, 128, 255]);
    assert_eq!(preview.accept(&mut photo), Ok(4));
    assert_eq!(photo.pixels()[1], [128, 128, 128, 255]);
    assert_eq!(photo.pixels()[2], [0, 0, 0, 255]);
}

#[test]
fn detail_scale_three_uses_whole_blocks_with_transparent_edge() {
    let mut image = source();
    let mut all = image.selection();
    all.rectangle((0, 0), (5, 4), studio_core::photo_edit::Mode::Add)
        .unwrap();
    let plan = image
        .plan(
            &all.mask(0).unwrap(),
            Method::Detail(3),
            180,
            Rates::default(),
        )
        .unwrap();
    let mut output = vec![[10, 20, 30, 255]; 180];
    for y in 9..12 {
        for x in 12..15 {
            output[y * 15 + x] = [127, 127, 127, 0];
        }
    }
    let comparison = plan.compare((15, 12), &output).unwrap();
    assert_eq!(comparison.after()[19], [0; 4]);
    assert_eq!(comparison.after()[18], [10, 20, 30, 255]);
    let mut only_last = [false; 20];
    only_last[19] = true;
    image
        .apply(&Mask::new(5, 4, &only_last, 0).unwrap(), &[[255; 4]; 20])
        .unwrap();
    let current = image.pixels().to_vec();
    assert_eq!(comparison.accept(&mut image), Err(EditError::Stale));
    assert_eq!(image.pixels(), current);
}
