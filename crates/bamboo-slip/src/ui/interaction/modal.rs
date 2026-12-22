//! 模态层（对话框、弹出菜单）：开着时键盘圈在最上面一层里，关掉后焦点回到打开前的地方。

use super::Interaction;
use crate::ui::Key;

/// 开着的一层。
#[derive(Debug, Clone)]
pub(super) struct ModalLayer {
    key: Key,

    /// 打开前的焦点与它的上级，从里到外：关掉后还给还在的第一个。
    pub(super) heirs: Vec<Key>,
}

impl<M> Interaction<M> {
    /// 对上这一帧的模态层：关掉的还焦点，新开的记下焦点（`heirs` 是上一帧的焦点与上级）。
    /// 返回键盘能到的第一个元素下标；焦点在它之前的作废。
    pub(super) fn settle_modals(&mut self, heirs: &[Key]) -> usize {
        let open: Vec<Key> = self
            .elements
            .iter()
            .filter(|element| element.interact.modal)
            .map(|element| element.key)
            .collect();
        let mut returned = None;
        while let Some(layer) = self.modals.pop_if(|layer| !open.contains(&layer.key)) {
            self.focused = self.first_focusable(&layer.heirs);
            returned = Some(layer.heirs);
        }
        for key in open {
            if self.modals.iter().any(|layer| layer.key == key) {
                continue;
            }
            // 菜单里点一项打开对话框：两层在同一帧里交接，对话框接着记菜单打开前的焦点
            let heirs = returned.clone().unwrap_or_else(|| heirs.to_vec());
            self.modals.push(ModalLayer { key, heirs });
            self.focused = None;
        }
        let floor = self.modal_floor();
        if self
            .focused
            .is_some_and(|key| self.index.get(&key).is_none_or(|&at| at < floor))
        {
            self.focused = None;
        }
        floor
    }

    /// 最上面那层模态层的下标：画在它之前的都在它下面，键盘到不了；没有模态层是 0。
    pub(super) fn modal_floor(&self) -> usize {
        self.elements
            .iter()
            .rposition(|element| element.interact.modal)
            .unwrap_or(0)
    }
}
