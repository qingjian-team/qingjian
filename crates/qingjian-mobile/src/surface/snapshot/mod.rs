//! 分层底图缓存用的快照：什么变了才重画哪一层。

pub(in crate::surface) mod base_key;
pub(in crate::surface) mod panel;
pub(in crate::surface) mod strip;

use crate::gesture::ActiveChoicePopup;
use crate::panel::ActivePanel;
use crate::surface::SurfaceFrame;
use crate::surface::snapshot::panel::PanelSnapshot;

pub(in crate::surface) fn panel_snapshot(
    frame: &SurfaceFrame<'_>,
    width_px: u32,
    height_px: u32,
) -> PanelSnapshot {
    let empty_clip = (0, 0, None, false, None, 0, 0);
    let empty_cat: (i32, Option<String>) = (0, None);
    let empty_voice = (false, false, 0, 0);
    let (
        kind_tag,
        catalog_kind,
        category_idx,
        scroll_y,
        selecting,
        toolbar_placed,
        clipboard_sig,
        catalog_overlay,
        edit_pressed,
        pieces_sig,
        voice_sig,
    ) = match frame.panel {
        ActivePanel::None => (
            0,
            None,
            0,
            0.0,
            false,
            Vec::new(),
            empty_clip,
            empty_cat,
            None,
            (0, 0),
            empty_voice,
        ),
        ActivePanel::CandidateGrid { scroll_y, .. } => (
            1,
            None,
            frame
                .candidate_batch
                .map_or(0, |batch| (batch.index << 16) | batch.total),
            *scroll_y,
            false,
            Vec::new(),
            empty_clip,
            empty_cat,
            None,
            (0, 0),
            empty_voice,
        ),
        ActivePanel::LayoutPicker => (
            2,
            None,
            0,
            0.0,
            false,
            Vec::new(),
            empty_clip,
            empty_cat,
            None,
            (0, 0),
            empty_voice,
        ),
        ActivePanel::Catalog {
            kind,
            category_idx,
            scroll_y,
            locked,
            tab_scroll,
            swipe_dx,
            pressed_cell,
            ..
        } => (
            3,
            Some(*kind),
            (*category_idx << 16) | (((tab_scroll * 10.0).round() as usize) & 0xFFFF),
            *scroll_y,
            *locked,
            Vec::new(),
            empty_clip,
            (
                swipe_dx.round() as i32,
                pressed_cell.as_ref().map(|(s, _)| s.clone()),
            ),
            None,
            (0, 0),
            empty_voice,
        ),
        ActivePanel::Edit { selecting, pressed } => (
            4,
            None,
            0,
            0.0,
            *selecting,
            Vec::new(),
            empty_clip,
            empty_cat,
            *pressed,
            (0, 0),
            empty_voice,
        ),
        ActivePanel::Functions { tab } => (
            5,
            None,
            *tab,
            0.0,
            false,
            Vec::new(),
            empty_clip,
            empty_cat,
            None,
            (0, 0),
            empty_voice,
        ),
        ActivePanel::Toolbar {
            placed, scroll_y, ..
        } => (
            6,
            None,
            0,
            *scroll_y,
            false,
            placed.clone(),
            empty_clip,
            empty_cat,
            None,
            (0, 0),
            empty_voice,
        ),
        ActivePanel::Clipboard {
            tab,
            group_idx,
            group_scroll_px,
            expanded,
            clear_armed,
            scroll_y,
            swipe_index,
            swipe_offset_px,
            ..
        } => (
            7,
            None,
            (*tab << 8) | (*group_idx & 0xFF),
            *scroll_y,
            false,
            Vec::new(),
            (
                frame.clipboard_data.clips.len(),
                frame.clipboard_data.phrases.len(),
                *expanded,
                *clear_armed,
                *swipe_index,
                swipe_offset_px.round() as i32,
                group_scroll_px.round() as i32,
            ),
            empty_cat,
            None,
            (0, 0),
            empty_voice,
        ),
        ActivePanel::Pieces {
            pieces,
            selected,
            scroll_y,
            ..
        } => {
            let sel_hash = selected.iter().enumerate().fold(0usize, |acc, (i, &s)| {
                acc ^ (usize::from(s) << (i % (usize::BITS as usize)))
            });
            (
                8,
                None,
                0,
                *scroll_y,
                false,
                Vec::new(),
                empty_clip,
                empty_cat,
                None,
                (pieces.len(), sel_hash),
                empty_voice,
            )
        }
        ActivePanel::Voice {
            holding,
            preparing,
            recognizing,
            target,
            levels,
            ..
        } => {
            let wave_hash = levels.iter().fold(0u64, |acc, &v| {
                acc.wrapping_mul(131)
                    .wrapping_add((v * 1000.0).round() as u64)
            });
            let target_tag = match target {
                crate::panel::VoiceTarget::None => 0,
                crate::panel::VoiceTarget::Cancel => 1,
                crate::panel::VoiceTarget::Action => 2,
            } + if *preparing { 3 } else { 0 };
            (
                9,
                None,
                0,
                0.0,
                false,
                Vec::new(),
                empty_clip,
                empty_cat,
                None,
                (0, 0),
                (*holding, *recognizing, target_tag, wave_hash),
            )
        }
    };
    PanelSnapshot {
        kind_tag,
        catalog_kind,
        category_idx,
        scroll_px: scroll_y.round() as i32,
        single_chars: frame.single_chars,
        selecting,
        has_selection: frame.has_selection,
        traditional: frame.traditional,
        clipboard_limit: frame.clipboard_limit,
        code_highlight: frame.code_highlight,
        text_scale_pct: (frame.text_scale * 100.0).round() as u16,
        choice_popup_sig: frame.choice_popup.map(ActiveChoicePopup::signature),
        quick_toggles: frame.quick_toggles,
        toolbar_placed,
        clipboard_sig,
        catalog_overlay,
        edit_pressed,
        pieces_sig,
        voice_sig,
        primary_mode: frame.primary_mode,
        language: frame.language,
        thumb_side: frame.layout.thumb_side,
        palette: *frame.palette,
        width_px,
        height_px,
        preedit: frame.preedit.to_owned(),
        preedit_pinned: frame.preedit_pinned,
        candidate_count: frame.all_candidates.len(),
        first_candidate: frame
            .all_candidates
            .first()
            .map(|c| c.word.clone())
            .unwrap_or_default(),
        catalog_len: frame.catalog_items.len(),
        first_clip_image: frame
            .clipboard_data
            .clips
            .iter()
            .find_map(|c| c.image_path.clone()),
        top_bar: frame.top_bar.snapshot(
            frame.preedit,
            frame.preedit_cursor,
            frame.palette,
            width_px,
            frame.layout.top_bar_height_px.round() as u32,
        ),
        overlays: frame.overlays.snapshot(),
        split_active: frame.layout.split_enabled,
    }
}
