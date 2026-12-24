//! 右键菜单的卡片在屏幕上的矩形：弹出时放在哪、一次点击算不算点在菜单上。

/// 菜单卡片（不含投影）的屏幕矩形，也用来给出屏幕的可用区域。y 向下；左下为原点的平台把 y 取负再传。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MenuCard {
    pub left: f64,

    pub top: f64,

    pub right: f64,

    pub bottom: f64,
}

impl MenuCard {
    /// 左上角贴着鼠标 `at`；右边、下面超出 `screen` 时往左、往上翻。
    pub fn place(at: (f64, f64), size: (f64, f64), screen: Self) -> Self {
        let flip = |start: f64, length: f64, limit: f64| {
            if start + length > limit {
                start - length
            } else {
                start
            }
        };
        let left = flip(at.0, size.0, screen.right);
        let top = flip(at.1, size.1, screen.bottom);
        Self {
            left,
            top,
            right: left + size.0,
            bottom: top + size.1,
        }
    }

    /// 点在卡片上（左、上边算在内，右、下边不算）。
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: MenuCard = MenuCard {
        left: -1440.0,
        top: -900.0,
        right: 0.0,
        bottom: 0.0,
    };

    #[test]
    fn opens_at_the_pointer_and_flips_at_the_far_edges() {
        let card = MenuCard::place((-500.0, -500.0), (160.0, 120.0), SCREEN);
        assert_eq!((card.left, card.top), (-500.0, -500.0));
        let card = MenuCard::place((-10.0, -20.0), (160.0, 120.0), SCREEN);
        assert_eq!((card.right, card.bottom), (-10.0, -20.0));
    }

    #[test]
    fn contains_the_near_edges_but_not_the_far_ones() {
        let card = MenuCard::place((-200.0, -300.0), (160.0, 120.0), SCREEN);
        assert!(card.contains(-200.0, -300.0));
        assert!(card.contains(-40.1, -180.1));
        assert!(!card.contains(-200.1, -300.0));
        assert!(!card.contains(-40.0, -200.0));
        assert!(!card.contains(-100.0, -180.0));
    }
}
