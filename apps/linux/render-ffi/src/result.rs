//! 渲染后的独立位图与曝光义项。
use crate::exposure::Exposure;
use qingjian_render::Rendered;

pub struct RenderResult {
    pub(crate) rendered: Rendered,

    pub(crate) exposures: Vec<Exposure>,
}
