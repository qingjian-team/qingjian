//! 拖删步数记账：目标步数只由「离按下点的总位移」与格宽算出，与 MOVE 采样密度无关。

/// 拖删步数记账：目标步数只由「离按下点的总位移」与格宽算出，与 MOVE 采样密度无关。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DragLedger {
    /// 已经做到第几步（往左删为正，往右放回可减到 0 或负）。
    applied: i32,
}

impl DragLedger {
    /// 整数格截断，向零取整；右移为正、左移为负。
    pub fn steps_of(dx: f32, step: f32) -> i32 {
        if step <= 0.0 { 0 } else { (dx / step) as i32 }
    }

    /// 清掉上一笔的账。
    pub fn reset(&mut self) {
        self.applied = 0;
    }

    /// 手指滑到 `steps` 格（左负右正）：返回本次增量，正数往左删、负数往右放回、0 不动。
    pub fn delta(&mut self, steps: i32) -> i32 {
        let wanted = -steps;
        let delta = wanted - self.applied;
        if delta != 0 {
            self.applied = wanted;
        }
        delta
    }
}
