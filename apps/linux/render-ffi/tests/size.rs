//! UI 比例与文字比例分别改变渲染结果，并保留简单入口的原尺寸语义。
use qingjian_core::{Candidate, CandidateKind, CandidateList};
use qingjian_platform::{LayoutMode, protocol::Frame};
use qingjian_render_ffi::{
    ABI_VERSION, ImageInfo, SIZE_ABI_VERSION, qj_renderer_create, qj_renderer_destroy,
    qj_renderer_render, qj_renderer_render_sized, qj_result_destroy, qj_result_hit,
    qj_result_image,
};

#[test]
fn user_size_rerenders_geometry_and_preserves_legacy_entry() {
    let handle = qj_renderer_create(ABI_VERSION);
    assert!(!handle.is_null());
    let frame = Frame {
        layout: LayoutMode::Vertical,
        candidates: CandidateList {
            items: vec![Candidate {
                text: "Hello".into(),
                kind: CandidateKind::Cloud,
                syllables: vec![],
                reading: None,
                translation: None,
                aux_code: None,
                comment: None,
                misreading: vec![],
            }],
        },
        ..Frame::default()
    };
    let json = serde_json::to_vec(&frame).unwrap();
    unsafe {
        let legacy = qj_renderer_render(
            handle,
            ABI_VERSION,
            json.as_ptr(),
            json.len() as u64,
            1.0,
            1600,
            900,
            0,
        );
        let render = |ui_scale, text_scale, version| {
            qj_renderer_render_sized(
                handle,
                ABI_VERSION,
                version,
                json.as_ptr(),
                json.len() as u64,
                1.0,
                ui_scale,
                text_scale,
                1600,
                900,
                0,
            )
        };
        let base = render(1.0, 1.0, SIZE_ABI_VERSION);
        let large = render(2.0, 1.0, SIZE_ABI_VERSION);
        let text = render(1.0, 1.25, SIZE_ABI_VERSION);
        let mut infos = [
            ImageInfo::default(),
            ImageInfo::default(),
            ImageInfo::default(),
        ];
        for (result, info) in [legacy, base, large].into_iter().zip(infos.iter_mut()) {
            assert!(!result.is_null());
            assert!(qj_result_image(result, info));
        }
        let [old, small, big] = &infos;
        assert_eq!((old.width, old.height), (small.width, small.height));
        assert!(big.width.abs_diff(small.width * 2) <= 2);
        assert!(big.height.abs_diff(small.height * 2) <= 2);
        assert!(!text.is_null());
        let mut text_info = ImageInfo::default();
        assert!(qj_result_image(text, &mut text_info));
        assert!(text_info.height > small.height && text_info.height < big.height);

        let first_hit = |result, info: &ImageInfo| {
            (0..info.height)
                .flat_map(|y| (0..info.width).map(move |x| (x, y)))
                .find(|&(x, y)| qj_result_hit(result, x, y) == 0)
                .unwrap()
        };
        let (x, y) = first_hit(base, small);
        let (bx, by) = first_hit(large, big);
        assert!(bx.abs_diff(x * 2) <= 2 && by.abs_diff(y * 2) <= 2);
        assert_eq!(qj_result_hit(large, bx + 4, by + 4), 0);

        for (ui_scale, text_scale) in [(0.74, 1.0), (2.01, 1.0), (1.0, f32::NAN), (1.0, 3.01)] {
            assert!(render(ui_scale, text_scale, SIZE_ABI_VERSION).is_null());
        }
        assert!(render(1.0, 1.0, SIZE_ABI_VERSION + 1).is_null());
        for result in [legacy, base, large, text] {
            qj_result_destroy(result);
        }
        qj_renderer_destroy(handle);
    }
}

#[test]
fn tall_miku_page_fits_high_dpi_and_keeps_every_candidate() {
    use qingjian_platform::protocol::{PreeditKind, PreeditSegment};

    let handle = qj_renderer_create(ABI_VERSION);
    assert!(!handle.is_null());
    let frame = Frame {
        layout: LayoutMode::Vertical,
        preedit: vec![PreeditSegment {
            text: "ni'hao".into(),
            kind: PreeditKind::Typed,
        }],
        cursor: 6,
        candidates: CandidateList {
            items: [
                "你好",
                "你好吗",
                "你很好",
                "拟好",
                "你好久",
                "你",
                "你还好",
                "泥",
                "好",
            ]
            .into_iter()
            .map(|word| Candidate {
                text: word.into(),
                kind: CandidateKind::Cloud,
                syllables: vec![],
                reading: None,
                translation: None,
                aux_code: None,
                comment: Some("hello".into()),
                misreading: vec![],
            })
            .collect(),
        },
        ..Frame::default()
    };
    let mut value = serde_json::to_value(&frame).unwrap();
    value["theme_id"] = serde_json::json!("miku");
    let json = serde_json::to_vec(&value).unwrap();
    unsafe {
        let result = qj_renderer_render(
            handle,
            ABI_VERSION,
            json.as_ptr(),
            json.len() as u64,
            2.0,
            1600,
            900,
            0,
        );
        assert!(!result.is_null());
        let mut image = ImageInfo::default();
        assert!(qj_result_image(result, &mut image));
        assert!((800..=900).contains(&image.height));
        let mut rows = std::collections::BTreeSet::new();
        for y in 0..image.height {
            for x in (0..image.width).step_by(16) {
                let row = qj_result_hit(result, x, y);
                if row >= 0 {
                    rows.insert(row);
                }
            }
        }
        assert_eq!(rows, (0..9).collect());
        qj_result_destroy(result);
        qj_renderer_destroy(handle);
    }
}
