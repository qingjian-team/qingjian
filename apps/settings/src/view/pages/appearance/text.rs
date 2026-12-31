//! 「外观」页的候选、拼音、译文、序号四组：字体、字号、粗细（候选与译文另有英文字体），各自能恢复成主题的。

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{Button, RenderError, SettingRow, Stepper, Ui};
use qingjian_platform::{CandidateRenderer, Config, FontSlot};

use crate::i18n::tr;
use crate::message::{Message, Popup, TextKind};
use crate::support::Feature;
use crate::view::Page;
use crate::view::parts::controls::select;

const FONT_WIDTH: f32 = 180.0;

/// `kind` 那一组的各行；字体与字号只对青简渲染器生效，用系统原生绘制时全部禁用。
pub fn rows(ui: &mut Ui<Message>, page: &Page, kind: TextKind) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let general = &page.settings.config.general;
    let own = general.renderer == CandidateRenderer::Qingjian;
    let texts = Texts::of(kind);

    let mut rows = Vec::new();
    for &(slot, title) in texts.fonts {
        if slot == FontSlot::Candidate || Feature::SeparateFonts.here() {
            rows.push(font(ui, page, slot, title, own)?);
        }
    }

    let value = page.settings.size(kind);
    let size = Stepper::new(&format!("{} pt", trim(value)))
        .limits(value > 6.0, value < 72.0)
        .disabled(!own)
        .build(
            ui,
            theme,
            texts.size.0,
            Message::Size(kind, -1),
            Message::Size(kind, 1),
        )?;
    let size = SettingRow::new(tr(texts.size.1)).control(size);

    let (own_size, own_weight) = match kind {
        TextKind::Candidate => (general.candidate_font_size, general.candidate_font_weight()),
        TextKind::Preedit => (general.preedit_font_size, general.preedit_font_weight()),
        TextKind::Annotation => (
            general.annotation_font_size,
            general.annotation_font_weight(),
        ),
        TextKind::Index => (general.index_font_size, general.index_font_weight()),
    };
    let customized = own_size.get().is_some() || own_weight.is_some();
    let reset = Button::new(tr("appearance.reset_sizes"))
        .disabled(!own || !customized)
        .build(ui, theme, texts.reset, Message::ResetSizes(kind))?;

    // 恢复按钮挂在它管的最后一行下面
    if Feature::CandidateFontWeight.here() {
        rows.push(size.build(ui, theme)?);
        let value = page.settings.weight(kind);
        let weight = Stepper::new(&value.to_string())
            .limits(value > 100, value < 900)
            .disabled(!own)
            .build(
                ui,
                theme,
                texts.weight.0,
                Message::Weight(kind, -1),
                Message::Weight(kind, 1),
            )?;
        rows.push(
            SettingRow::new(tr(texts.weight.1))
                .info(tr("appearance.weight_info"))
                .control(weight)
                .below(reset)
                .build(ui, theme)?,
        );
    } else {
        rows.push(size.below(reset).build(ui, theme)?);
    }
    Ok(rows)
}

fn font(
    ui: &mut Ui<Message>,
    page: &Page,
    slot: FontSlot,
    title: &'static str,
    enabled: bool,
) -> Result<NodeId, RenderError> {
    let config = &page.settings.config;
    let active = config.active_font(slot);
    let name = if active.is_empty() {
        follow_label(config, slot)
    } else {
        active
    };
    let control = select(
        ui,
        page,
        Popup::Font(slot),
        (name, &[]),
        FONT_WIDTH,
        !enabled,
    )?;
    SettingRow::new(tr(title))
        .control(control)
        .build(ui, &page.theme)
}

/// 没选字体时跟随的是哪一处（见 [`FontSlot`]）。
pub fn follow_label(config: &Config, slot: FontSlot) -> &'static str {
    tr(match slot {
        FontSlot::Candidate => "common.follow_theme",
        FontSlot::CandidateLatin | FontSlot::Preedit | FontSlot::Annotation | FontSlot::Index => {
            "appearance.follow_candidate_font"
        }
        FontSlot::AnnotationLatin if config.active_font(FontSlot::Annotation).is_empty() => {
            "appearance.follow_candidate_latin_font"
        }
        FontSlot::AnnotationLatin => "appearance.follow_annotation_font",
    })
}

/// 一组里各行的本地名与文案键。
struct Texts {
    fonts: &'static [(FontSlot, &'static str)],
    size: (&'static str, &'static str),
    weight: (&'static str, &'static str),
    reset: &'static str,
}

impl Texts {
    const fn of(kind: TextKind) -> Self {
        match kind {
            TextKind::Candidate => Self {
                fonts: &[
                    (FontSlot::Candidate, "appearance.candidate_font"),
                    (FontSlot::CandidateLatin, "appearance.candidate_latin_font"),
                ],
                size: ("candidate-size", "appearance.candidate_size"),
                weight: ("candidate-weight", "appearance.candidate_weight"),
                reset: "reset-candidate",
            },
            TextKind::Preedit => Self {
                fonts: &[(FontSlot::Preedit, "appearance.preedit_font")],
                size: ("preedit-size", "appearance.preedit_size"),
                weight: ("preedit-weight", "appearance.preedit_weight"),
                reset: "reset-preedit",
            },
            TextKind::Annotation => Self {
                fonts: &[
                    (FontSlot::Annotation, "appearance.annotation_font"),
                    (
                        FontSlot::AnnotationLatin,
                        "appearance.annotation_latin_font",
                    ),
                ],
                size: ("annotation-size", "appearance.annotation_size"),
                weight: ("annotation-weight", "appearance.annotation_weight"),
                reset: "reset-annotation",
            },
            TextKind::Index => Self {
                fonts: &[(FontSlot::Index, "appearance.index_font")],
                size: ("index-size", "appearance.index_size"),
                weight: ("index-weight", "appearance.index_weight"),
                reset: "reset-index",
            },
        }
    }
}

/// 整数不带小数点，其余留一位。
fn trim(value: f32) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}
