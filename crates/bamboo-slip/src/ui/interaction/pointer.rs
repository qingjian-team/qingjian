//! 指针事件：移动更新悬停，按下捕获并给焦点，抬起时还在捕获的元素上就算一次点击；能拖动的元素按下与按住移动时都收到位置。

use std::time::{Duration, Instant};

use super::Interaction;
use crate::ui::{Response, TouchEvent, TouchPhase, WindowRegion};

/// 双击判定间隔。
const DOUBLE_CLICK_WINDOW: Duration = Duration::from_millis(400);

impl<M: Clone> Interaction<M> {
    pub(super) fn pointer_moved(&mut self, pointer: Option<(f32, f32)>) -> Response<M> {
        self.pointer = pointer;
        let mut response = Response::new();
        response.changed = self.rehover();
        response.changed |= self.drag_scrollbar();
        self.drag(&mut response);
        response
    }

    pub(super) fn pointer_down(&mut self) -> Response<M> {
        let mut response = Response::new();
        // 焦点不动：拖滚动条时搜索框还接着能打字
        if self.press_scrollbar() {
            response.changed = true;
            return response;
        }
        let path: Vec<usize> = match self.hovered.first() {
            Some(&key) => self.chain(self.index.get(&key).copied()).collect(),
            None => Vec::new(),
        };
        // 最近的带点击消息、拖动或窗口按钮的元素捕获指针；它被禁用就谁都不捕获，不往上漏给外层
        self.pressed = path
            .iter()
            .map(|&position| &self.elements[position])
            .find(|element| {
                element.interact.has_pointer_action()
                    || element.interact.drag.is_some()
                    || element
                        .interact
                        .window_region
                        .is_some_and(WindowRegion::is_button)
            })
            .filter(|element| !element.interact.disabled)
            .map(|element| element.key);
        let moved = match self.focus_for_press(&path) {
            Some(focused) => self.set_focus(focused, &mut response),
            None => false,
        };
        self.drag(&mut response);
        response.changed = self.pressed.is_some() || moved || self.focus_visible;
        self.focus_visible = false;
        response
    }

    pub(super) fn pointer_up(&mut self) -> Response<M> {
        let mut response = Response::new();
        let Some(key) = self.pressed.take() else {
            return response;
        };
        response.changed = true;
        if !self.hovered.contains(&key) {
            return response;
        }
        let modifiers = self.modifiers;
        let Some(element) = self
            .element(key)
            .filter(|element| !element.interact.disabled)
        else {
            return response;
        };
        let click = element
            .interact
            .click_with
            .as_ref()
            .map(|handler| handler(modifiers))
            .or_else(|| element.interact.click.clone());
        let double_click = element.interact.double_click.clone();
        if let Some(message) = click {
            response.messages.push(message);
        }
        let plain = !modifiers.shift && !modifiers.command && !modifiers.alt;
        if plain && let Some(message) = double_click {
            let now = Instant::now();
            let hit = self.last_click.is_some_and(|(prev, at)| {
                prev == key && now.duration_since(at) <= DOUBLE_CLICK_WINDOW
            });
            if hit {
                self.last_click = None;
                response.messages.push(message);
            } else {
                self.last_click = Some((key, now));
            }
        } else {
            self.last_click = None;
        }
        response
    }

    pub(super) fn touch(&mut self, touch: TouchEvent) -> Response<M> {
        match touch.phase {
            TouchPhase::Down => {
                if self.active_touch.is_some() {
                    return Response::new();
                }
                self.active_touch = Some(touch.id);
                let mut response = self.pointer_moved(Some((touch.x, touch.y)));
                let down = self.pointer_down();
                response.changed |= down.changed;
                response.messages.extend(down.messages);
                response
            }
            TouchPhase::Move => {
                if self.active_touch != Some(touch.id) {
                    return Response::new();
                }
                self.pointer_moved(Some((touch.x, touch.y)))
            }
            TouchPhase::Up => {
                if self.active_touch != Some(touch.id) {
                    return Response::new();
                }
                self.active_touch = None;
                let mut response = self.pointer_moved(Some((touch.x, touch.y)));
                let up = self.pointer_up();
                response.changed |= up.changed;
                response.messages.extend(up.messages);
                // 触屏抬手后不保留悬停态
                let leave = self.pointer_moved(None);
                response.changed |= leave.changed;
                response.messages.extend(leave.messages);
                response
            }
            TouchPhase::Cancel => {
                if self.active_touch != Some(touch.id) {
                    return Response::new();
                }
                self.active_touch = None;
                let had_pressed = self.pressed.take().is_some();
                let mut response = self.pointer_moved(None);
                response.changed |= had_pressed;
                response
            }
        }
    }

    pub(super) fn secondary_down(&mut self) -> Response<M> {
        let mut response = Response::new();
        let Some(pointer) = self.pointer else {
            return response;
        };
        let start = self
            .hovered
            .first()
            .and_then(|key| self.index.get(key).copied());
        let message = self
            .chain(start)
            .map(|position| &self.elements[position].interact)
            .filter(|interact| !interact.disabled)
            .find_map(|interact| interact.secondary.as_ref())
            .map(|handler| handler(pointer));
        response.messages.extend(message);
        response
    }

    /// 捕获指针的元素能拖动时，按指针的横向位置要一条消息。
    fn drag(&self, response: &mut Response<M>) {
        let (Some(key), Some((x, _))) = (self.pressed, self.pointer) else {
            return;
        };
        let Some(element) = self
            .element(key)
            .filter(|element| element.interact.draggable())
        else {
            return;
        };
        let (left, _, width, _) = element.rect();
        let fraction = if width > 0.0 {
            ((x - left) / width).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if let Some(message) = element
            .interact
            .drag
            .as_ref()
            .and_then(|drag| drag(fraction))
        {
            response.messages.push(message);
            response.changed = true;
        }
    }
}
