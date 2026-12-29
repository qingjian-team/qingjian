//! 高亮换行后，这一张位图就要画在新的一行：前端每次按键只提交一张，没有后续动画帧。
use qingjian_core::{Candidate, CandidateKind, CandidateList};
use qingjian_platform::{LayoutMode, protocol::Frame};
use qingjian_render_ffi::{
    ABI_VERSION, ImageInfo, QjRenderer, qj_renderer_create, qj_renderer_destroy,
    qj_renderer_render, qj_result_destroy, qj_result_image,
};

#[test]
fn moved_highlight_lands_in_a_single_bitmap() {
    let used = qj_renderer_create(ABI_VERSION);
    let fresh = qj_renderer_create(ABI_VERSION);
    let first = draw(used, 0);
    let moved = draw(used, 1);
    assert!(first != moved, "高亮换行后画面应该变");
    assert!(
        moved == draw(fresh, 1),
        "应与直接画第二行高亮的画面逐像素一致"
    );
    unsafe {
        qj_renderer_destroy(used);
        qj_renderer_destroy(fresh);
    }
}

fn draw(renderer: *mut QjRenderer, highlight: usize) -> Vec<u8> {
    let items = ["你", "呢", "尼"]
        .map(|text| Candidate {
            text: text.into(),
            kind: CandidateKind::Cloud,
            syllables: vec![],
            reading: None,
            translation: None,
            aux_code: None,
            comment: None,
            misreading: vec![],
        })
        .to_vec();
    let frame = Frame {
        layout: LayoutMode::Vertical,
        highlight,
        candidates: CandidateList { items },
        ..Frame::default()
    };
    let json = serde_json::to_vec(&frame).unwrap();
    unsafe {
        let result = qj_renderer_render(
            renderer,
            ABI_VERSION,
            json.as_ptr(),
            json.len() as u64,
            1.0,
            1600,
            900,
            0,
        );
        let mut image = std::mem::zeroed::<ImageInfo>();
        assert!(qj_result_image(result, &mut image));
        let pixels = std::slice::from_raw_parts(image.pixels, image.length as usize).to_vec();
        qj_result_destroy(result);
        pixels
    }
}
