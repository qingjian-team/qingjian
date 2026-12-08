//! 把主题的装饰节点接到排法固定的显示面（符号面板、键位提示）上：后面一组排在结构节点之前，前面一组排在之后，
//! 画的先后就是子节点的先后。

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{RenderError, Scene, TextPainter};

use super::build::Builder;
use crate::theme::Theme;
use crate::theme::file::DecorationsSpec;

/// 返回整块根节点的子节点：后面的装饰、`structure`、前面的装饰。
pub(super) fn with_decorations(
    scene: &mut Scene,
    theme: &Theme,
    scale: f32,
    text: &mut TextPainter,
    spec: &DecorationsSpec,
    structure: Vec<NodeId>,
) -> Result<Vec<NodeId>, RenderError> {
    if spec.back.is_empty() && spec.front.is_empty() {
        return Ok(structure);
    }
    let mut builder = Builder::plain(scene, theme, scale, text);
    let mut nodes = builder.decorations(spec.back.iter())?;
    nodes.extend(structure);
    nodes.extend(builder.decorations(spec.front.iter())?);
    Ok(nodes)
}
