//! 搜索框：放大镜加输入框，浅底无边框、撑满父节点的宽度。编辑同 [`TextField`]，状态是使用方保存的 [`TextEdit`]。

use std::hash::Hash;
use std::sync::Arc;

use taffy::NodeId;

use super::WidgetTheme;
use super::text_field::{Edit, TextEdit, TextField};
use crate::error::RenderError;
use crate::scene::Icon;
use crate::ui::Ui;

/// 右键时按指针位置给使用方的菜单消息。
type ContextMenu<M> = Box<dyn Fn((f32, f32)) -> M>;

pub struct SearchField<'a, M> {
    edit: &'a TextEdit,

    placeholder: &'a str,

    icon: Option<Arc<dyn Icon>>,

    pill: bool,

    autofocus: bool,

    /// 右键按下时交给使用方打开菜单（指针在根坐标里的位置）；`None` 不响应右键。
    context_menu: Option<ContextMenu<M>>,
}

impl<'a, M: Clone + 'static> SearchField<'a, M> {
    pub fn new(edit: &'a TextEdit) -> Self {
        Self {
            edit,
            placeholder: "",
            icon: None,
            pill: false,
            autofocus: false,
            context_menu: None,
        }
    }

    /// 胶囊形圆角，见 [`TextField::pill`]。
    pub fn pill(self) -> Self {
        Self { pill: true, ..self }
    }

    pub fn placeholder(self, placeholder: &'a str) -> Self {
        Self {
            placeholder,
            ..self
        }
    }

    pub fn icon(self, icon: Arc<dyn Icon>) -> Self {
        Self {
            icon: Some(icon),
            ..self
        }
    }

    /// 见 [`crate::Interact::autofocus`]。
    pub fn autofocus(self) -> Self {
        Self {
            autofocus: true,
            ..self
        }
    }

    /// 右键点搜索框时产出一个消息，使用方拿指针位置弹出菜单；`None` 时没有右键行为。
    pub fn context_menu(self, handler: impl Fn((f32, f32)) -> M + 'static) -> Self {
        let handler: ContextMenu<M> = Box::new(handler);
        Self {
            context_menu: Some(handler),
            ..self
        }
    }

    /// 参数同 [`TextField::build`]：回车产出 `on_commit`（跳到第一条结果这类），Esc 产出 `on_cancel`（清空）。
    pub fn build(
        self,
        ui: &mut Ui<M>,
        theme: &WidgetTheme,
        local: impl Hash,
        on_edit: impl Fn(Edit) -> M + Clone + 'static,
        on_commit: Option<M>,
        on_cancel: Option<M>,
    ) -> Result<NodeId, RenderError> {
        let mut field = TextField::new(self.edit)
            .placeholder(self.placeholder)
            .filled()
            .stretch();
        if let Some(icon) = self.icon {
            field = field.icon(icon);
        }
        if self.pill {
            field = field.pill();
        }
        if self.autofocus {
            field = field.autofocus();
        }
        if let Some(context_menu) = self.context_menu {
            field = field.context_menu(context_menu);
        }
        field.build(ui, theme, local, on_edit, on_commit, on_cancel)
    }
}
