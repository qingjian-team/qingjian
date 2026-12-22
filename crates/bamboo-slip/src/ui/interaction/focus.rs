//! 焦点归谁：每帧重新定（元素没了交给上级、自动拿焦点、模态层圈定），换焦点时产出失焦消息。

use std::collections::HashMap;

use super::Interaction;
use crate::ui::{Key, Response};

impl<M> Interaction<M> {
    /// 焦点元素与它能拿焦点的上级，从里到外：焦点元素消失后按这个次序交接。
    pub(super) fn focus_heirs(&self) -> Vec<Key> {
        let start = self.focused.and_then(|key| self.index.get(&key).copied());
        self.chain(start)
            .map(|position| &self.elements[position])
            .filter(|element| element.interact.takes_focus())
            .map(|element| element.key)
            .collect()
    }

    /// 新一帧的焦点：原来的还在就不动，没了（或被禁用）交给 `heirs` 里还在的第一个；模态层开合时圈进去、还回来；
    /// 刚出现（或序号变了）的自动拿焦点的元素优先。`autofocused` 是上一帧各元素的自动拿焦点序号。返回焦点是否变了。
    pub(super) fn settle_focus(
        &mut self,
        heirs: &[Key],
        autofocused: &HashMap<Key, Option<u64>>,
    ) -> bool {
        let before = self.focused;
        if self.focused.is_some() {
            self.focused = self.first_focusable(heirs);
        }
        let floor = self.settle_modals(heirs);
        let wanted = |fresh: bool| {
            self.elements[floor..]
                .iter()
                .filter(|element| element.interact.takes_focus())
                .find(|element| {
                    element.interact.autofocus.is_some()
                        && (!fresh
                            || autofocused.get(&element.key) != Some(&element.interact.autofocus))
                })
                .map(|element| element.key)
        };
        let next = wanted(true).or(self.focused).or_else(|| wanted(false));
        self.focused = next;
        self.focused != before
    }

    /// `keys` 里第一个还在、能拿焦点的。
    pub(super) fn first_focusable(&self, keys: &[Key]) -> Option<Key> {
        keys.iter().copied().find(|key| {
            self.element(*key)
                .is_some_and(|element| element.interact.takes_focus())
        })
    }

    /// 换焦点；真的离开了（见 [`crate::ui::Interact::blur_scope`]）就把失焦消息放进 `response`。返回焦点是否变了。
    pub(super) fn set_focus(&mut self, focused: Option<Key>, response: &mut Response<M>) -> bool
    where
        M: Clone,
    {
        if focused == self.focused {
            return false;
        }
        if let Some(element) = self.focused.and_then(|key| self.element(key))
            && let Some(message) = element.interact.blur.clone()
        {
            let stays = element.interact.blur_scope.is_some_and(|scope| {
                focused.and_then(|key| self.element(key)).is_some_and(|to| {
                    to.interact.accepts_text() && to.interact.blur_scope == Some(scope)
                })
            });
            if !stays {
                response.messages.push(message);
            }
        }
        self.focused = focused;
        true
    }

    /// 按下 `path`（从里到外）时焦点该去哪；`None` 是不动：按在焦点所在那一组的空白处，或模态层的空白处。
    pub(super) fn focus_for_press(&self, path: &[usize]) -> Option<Option<Key>> {
        let target = path
            .iter()
            .map(|&position| &self.elements[position])
            .find(|element| element.interact.takes_focus())
            .map(|element| element.key);
        if target.is_none() && self.modal_floor() > 0 {
            return None;
        }
        let scope = self
            .focused
            .and_then(|key| self.element(key))
            .and_then(|element| element.interact.blur_scope);
        let Some(scope_at) = scope.and_then(|scope| {
            path.iter()
                .position(|&position| self.elements[position].key == scope)
        }) else {
            return Some(target);
        };
        let inside = path[..scope_at]
            .iter()
            .any(|&position| self.elements[position].interact.takes_focus());
        inside.then_some(target)
    }
}
