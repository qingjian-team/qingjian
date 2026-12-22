//! 输入框在回车、离开、Esc 时各产出什么消息。

/// 都可以不给：不给回车与离开就什么也不发，不给 Esc 就照常往上冒。
#[derive(Debug, Clone)]
pub struct FieldActions<M> {
    /// 单行框里按回车。
    pub enter: Option<M>,

    /// 焦点离开（点了别处、Tab 走了）。
    pub leave: Option<M>,

    /// 按 Esc。
    pub cancel: Option<M>,
}
