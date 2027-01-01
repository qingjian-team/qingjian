//! 一个元素怎么响应：点击产出的消息、按键与文字输入的处理、失去焦点、能不能拿焦点、是否禁用。

use taffy::NodeId;

use super::event::{Drag, KeyPress, Modifiers, TextInput};
use super::{Cursor, Key, ScrollbarTrack, WindowRegion};

/// 带当前修饰键状态的点击处理（如 Shift 连续多选、Ctrl / ⌘ 点选）。
type ClickHandler<M> = Box<dyn Fn(Modifiers) -> M>;

/// 按键处理：处理了就返回消息，没处理返回 `None` 交给上级。
type KeyHandler<M> = Box<dyn Fn(&KeyPress) -> Option<M>>;

type TextHandler<M> = Box<dyn Fn(&TextInput) -> Option<M>>;

/// 拖动：指针位置、所在元素内的横向比例，以及是不是刚按下。
type DragHandler<M> = Box<dyn Fn(Drag) -> Option<M>>;

/// 右键：指针在根坐标里的位置（像素）。
type SecondaryHandler<M> = Box<dyn Fn((f32, f32)) -> M>;

/// 什么都不设也有用：元素会记悬停状态。
pub struct Interact<M> {
    pub(super) click: Option<M>,

    pub(super) click_with: Option<ClickHandler<M>>,

    pub(super) double_click: Option<M>,

    pub(super) secondary: Option<SecondaryHandler<M>>,

    pub(super) key: Option<KeyHandler<M>>,

    pub(super) text: Option<TextHandler<M>>,

    pub(super) drag: Option<DragHandler<M>>,

    /// 拖动是否沿途交给指针下面同在拖动区里的元素算（文字选区）；`false` 时一直按捕获的元素算。
    pub(super) drag_follow: bool,

    /// 焦点离开它时的消息。
    pub(super) blur: Option<M>,

    pub(super) focusable: bool,

    /// 自动拿焦点，见 [`Self::autofocus`]；数字变了就再拿一次。
    pub(super) autofocus: Option<u64>,

    /// 离开这个元素（自己的上级）里的输入区才算失焦，见 [`Self::blur_scope`]。
    pub(super) blur_scope: Option<Key>,

    /// 模态层，见 [`Self::modal`]。
    pub(super) modal: bool,

    pub(super) disabled: bool,

    /// 秘密输入（API 密钥这类）：聚焦时宿主关掉输入法，键按原始键走，不让输入法组字并上报。
    pub(super) secret: bool,

    /// 滚动区：被滚动的内容节点（元素自己是视口）。
    pub(super) scroll_content: Option<NodeId>,

    /// 滚动区视口顶上被盖住的高度（像素）：滚进视野时让开这段。
    pub(super) scroll_obscured: f32,

    /// 滚动条的轨道：按下与拖动由交互层直接改滚动位置。
    pub(super) scrollbar: Option<ScrollbarTrack>,

    /// 指针在它上面时的样子；`None` 交给上级定。
    pub(super) cursor: Option<Cursor>,

    /// 自绘标题栏里的窗口区域，见 [`WindowRegion`]。
    pub(super) window_region: Option<WindowRegion>,
}

impl<M> Default for Interact<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M> Interact<M> {
    pub fn new() -> Self {
        Self {
            click: None,
            click_with: None,
            double_click: None,
            secondary: None,
            key: None,
            text: None,
            drag: None,
            drag_follow: false,
            blur: None,
            focusable: false,
            autofocus: None,
            blur_scope: None,
            modal: false,
            disabled: false,
            secret: false,
            scroll_content: None,
            scroll_obscured: 0.0,
            scrollbar: None,
            cursor: None,
            window_region: None,
        }
    }

    /// 标记元素为自绘标题栏的拖动区或窗口按钮，见 [`WindowRegion`]。
    pub fn window_region(self, region: WindowRegion) -> Self {
        Self {
            window_region: Some(region),
            ..self
        }
    }

    /// 指针悬停在它上面时换成这个样子（禁用时不换）。
    pub fn cursor(self, cursor: Cursor) -> Self {
        Self {
            cursor: Some(cursor),
            ..self
        }
    }

    /// 点击（按下抬起都在它上面），以及有焦点时按空格 / 回车。
    pub fn on_click(self, message: M) -> Self {
        Self {
            click: Some(message),
            ..self
        }
    }

    /// 带当前修饰键的点击（按下抬起都在它上面）。
    pub fn on_click_with(self, handler: impl Fn(Modifiers) -> M + 'static) -> Self {
        Self {
            click_with: Some(Box::new(handler)),
            ..self
        }
    }

    /// 双击（短时间内在同一个元素上连续两次点击且未按修饰键）。
    pub fn on_double_click(self, message: M) -> Self {
        Self {
            double_click: Some(message),
            ..self
        }
    }

    /// 右键按下（上下文菜单这类）；交给指针下面最里层接它的元素。
    pub fn on_secondary(self, handler: impl Fn((f32, f32)) -> M + 'static) -> Self {
        Self {
            secondary: Some(Box::new(handler)),
            ..self
        }
    }

    pub fn on_key(self, handler: impl Fn(&KeyPress) -> Option<M> + 'static) -> Self {
        Self {
            key: Some(Box::new(handler)),
            ..self
        }
    }

    /// 收文字（输入框）：拿着焦点时打的字、输入法的组字交给它。收文字的元素都能拿焦点；
    /// 宿主据此打开输入法，并把输入法的候选窗放在它下面。
    pub fn on_text(self, handler: impl Fn(&TextInput) -> Option<M> + 'static) -> Self {
        Self {
            text: Some(Box::new(handler)),
            focusable: true,
            cursor: self.cursor.or(Some(Cursor::Text)),
            ..self
        }
    }

    /// 按下与按住拖动（滑块）：按下时捕获指针，之后每次移动都交给它，移出元素也算，抬起为止。
    pub fn on_drag(self, handler: impl Fn(Drag) -> Option<M> + 'static) -> Self {
        Self {
            drag: Some(Box::new(handler)),
            drag_follow: false,
            ..self
        }
    }

    /// 文字选区的拖动：按下后指针走到同一片拖动区（最外层的 `on_drag_over` 祖先）里的另一个目标时，
    /// 改由那个目标按指针在它里面的位置算落点；不在任何目标上时仍按捕获的元素算。
    pub fn on_drag_over(self, handler: impl Fn(Drag) -> Option<M> + 'static) -> Self {
        Self {
            drag: Some(Box::new(handler)),
            drag_follow: true,
            ..self
        }
    }

    /// 焦点离开它（点了别处、Tab 走了）时的消息；元素从树里消失时不发。
    pub fn on_blur(self, message: M) -> Self {
        Self {
            blur: Some(message),
            ..self
        }
    }

    /// 能用 Tab 走到、点击时拿焦点。
    pub fn focusable(self) -> Self {
        Self {
            focusable: true,
            ..self
        }
    }

    /// 刚出现时把焦点拿过来；之后没有元素拿着焦点时也回到它身上（一打开就能打字的搜索框）。
    pub fn autofocus(self, autofocus: bool) -> Self {
        self.autofocus_at(autofocus.then_some(0))
    }

    /// 同 [`Self::autofocus`]，`epoch` 与上一帧不同时再拿一次焦点（校验没过，把光标送到缺的那一格）；`None` 不自动拿。
    pub fn autofocus_at(self, epoch: Option<u64>) -> Self {
        Self {
            autofocus: epoch,
            ..self
        }
    }

    /// 几个输入框合成一组（表格里同一行的几格）：`scope` 是包着它们的上级元素，焦点在里面的输入框之间移动、
    /// 点它的空白处都不产出 [`Self::on_blur`]，离开才产出。
    pub fn blur_scope(self, scope: Key) -> Self {
        Self {
            blur_scope: Some(scope),
            ..self
        }
    }

    /// 模态层（对话框、弹出菜单铺满窗口的那一层）：它在时，键盘只到它自己与画在它上面的元素，Tab 也只在里面转；
    /// 出现时记下焦点，消失后还回去。同时有几层时最上面的一层算数。
    pub fn modal(self) -> Self {
        Self {
            modal: true,
            ..self
        }
    }

    /// 禁用：不产出消息、不拿焦点，但仍挡住底下的元素。
    pub fn disabled(self, disabled: bool) -> Self {
        Self { disabled, ..self }
    }

    /// 秘密输入：聚焦时宿主关掉输入法（见 [`super::interaction::Interaction::ime_allowed`]），
    /// 打的键以原始键形式交给字段，贴秘密内容请用粘贴。跟着 [`Self::on_text`] 一起设。
    pub fn secret(self, secret: bool) -> Self {
        Self { secret, ..self }
    }

    /// 元素是滚动区的视口，`content` 是里面被滚动的内容：滚轮在它上面时滚它，滚动位置按元素的 key 记。
    pub fn scrolls(self, content: NodeId) -> Self {
        Self {
            scroll_content: Some(content),
            ..self
        }
    }

    /// 滚动区视口顶上 `top` 像素被别的东西（半透明的工具栏）盖住：滚进视野时让开这段。跟着 [`Self::scrolls`] 一起设。
    pub fn obscured_top(self, top: f32) -> Self {
        Self {
            scroll_obscured: top,
            ..self
        }
    }

    /// 元素是滚动条的轨道，见 [`ScrollbarTrack`]。
    pub(crate) fn scrollbar(self, track: ScrollbarTrack) -> Self {
        Self {
            scrollbar: Some(track),
            ..self
        }
    }

    /// 能接点击：有点击消息且没禁用。
    pub(super) fn clickable(&self) -> bool {
        (self.click.is_some() || self.click_with.is_some()) && !self.disabled
    }

    pub(super) fn has_pointer_action(&self) -> bool {
        self.click.is_some() || self.click_with.is_some() || self.double_click.is_some()
    }

    pub(super) fn draggable(&self) -> bool {
        self.drag.is_some() && !self.disabled
    }

    pub(super) fn takes_focus(&self) -> bool {
        self.focusable && !self.disabled
    }

    pub(super) fn accepts_text(&self) -> bool {
        self.text.is_some() && !self.disabled
    }
}
