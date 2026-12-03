use crate::frame::{Frame, diff, diff_image, read_png, write_png};

fn solid(width: u32, height: u32, pixel: [u8; 4]) -> Frame {
    Frame::new(width, height, pixel.repeat((width * height) as usize)).unwrap()
}

#[test]
fn rejects_mismatched_buffers_and_sizes() {
    assert!(Frame::new(2, 2, vec![0; 15]).is_err());
    assert!(Frame::new(0, 2, vec![]).is_err());
    assert!(Frame::new(9000, 1, vec![0; 36000]).is_err());
}

#[test]
fn identical_frames_have_no_changes() {
    let a = solid(4, 3, [10, 20, 30, 255]);
    let result = diff(&a, &a.clone());
    assert_eq!(result.changed_pixels, 0);
    assert_eq!(result.total_pixels, 12);
    assert_eq!(result.bounds, None);
}

#[test]
fn reports_changed_bounds() {
    let a = solid(5, 4, [0, 0, 0, 255]);
    let mut b = a.clone();
    for (x, y) in [(1, 1), (3, 2)] {
        let i = ((y * 5 + x) * 4) as usize;
        b.rgba[i] = 255;
    }
    let result = diff(&a, &b);
    assert_eq!(result.changed_pixels, 2);
    assert_eq!(result.bounds, Some([1, 1, 3, 2]));
    let image = diff_image(&a, &b).unwrap();
    assert_eq!(
        &image.rgba[(5 + 1) * 4..(5 + 1) * 4 + 4],
        &[255, 0, 200, 255]
    );
}

#[test]
fn size_change_counts_every_pixel() {
    let result = diff(&solid(2, 2, [0; 4]), &solid(3, 2, [0; 4]));
    assert!(result.size_changed);
    assert_eq!(result.changed_pixels, 6);
    assert!(diff_image(&solid(2, 2, [0; 4]), &solid(3, 2, [0; 4])).is_none());
}

#[test]
fn png_round_trip_is_lossless() {
    let dir = std::env::temp_dir().join(format!("rul-frame-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("frame.png");
    let mut frame = solid(7, 5, [1, 2, 3, 255]);
    frame.rgba[9] = 200;
    write_png(&path, &frame).unwrap();
    assert_eq!(read_png(&path).unwrap(), frame);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn store_numbers_continue_after_restart() {
    use crate::frames::{FrameStore, sequence};
    assert_eq!(sequence("frame-00012.png"), Some(12));
    assert_eq!(sequence("frame-00012.diff.png"), None);
    let dir = std::env::temp_dir().join(format!("rul-store-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let manifest = dir.join("session.json");
    let frame = solid(2, 2, [9, 9, 9, 255]);
    let first = FrameStore::beside(&manifest)
        .unwrap()
        .store(&frame, Default::default(), 1)
        .unwrap();
    assert_eq!((first.seq, first.previous.clone()), (1, None));
    let second = FrameStore::beside(&manifest)
        .unwrap()
        .store(&frame, Default::default(), 2)
        .unwrap();
    assert_eq!((second.seq, second.previous), (2, Some(first.path)));
    std::fs::remove_dir_all(dir).unwrap();
}
