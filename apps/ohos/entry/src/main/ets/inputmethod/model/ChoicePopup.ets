/**
 * 按键长按候选气泡：横排槽位的命中逻辑（纯逻辑，无 ArkUI 声明，宿主机可自检）。
 * 照搬安卓 ChoicePopup.track()：气泡按槽位等宽横排、对着键居中，手指滑到哪项高亮哪项；
 * 抖过阈值才开始跟随，往下滑出键底一行算取消。
 * 气泡浮在键上方、手指一直停在键上，所以命中按「相对按下点的位移」算：按下点就是
 * 默认选中项，往左滑只往左、往右滑往右，不会因气泡贴边夹紧而一动手就先跳到另一侧。
 */
export class ChoicePopup {
  /** 当前候选字符 */
  public items: string[] = [];
  /** 当前高亮下标；-1 表示滑出取消 */
  public highlight: number = -1;
  /** 单槽宽（vp） */
  public slotW: number = 40;
  /** 气泡总宽（vp） */
  public totalW: number = 0;
  /** 气泡左边缘相对键左上角（vp，可为负：气泡比键宽、横跨左右邻键） */
  public left: number = 0;
  /** 是否已过抖动阈值开始跟随 */
  public tracking: boolean = false;
  /** 按下时的 x（vp，相对键左上角） */
  private anchorX: number = 0;
  /** 弹开时的默认高亮：按位移映射的零点 */
  private baseHighlight: number = 0;

  /**
   * 弹气泡：按 items 数与键宽算横排位置；initial 是长按不滑时默认选中的项。
   * 气泡居中于键，但必须夹在面板内——首末排的键（Q/P）气泡比键宽得多，
   * 不夹紧会有一半跑出屏幕外被裁掉（真机复现：Q 键只露出「1 q」一角）。
   * panelLeft 是键左边缘在面板内的 x，panelW 是面板宽；传入 0 表示不夹紧。
   */
  public open(items: string[], initial: number, keyW: number, slotW: number = 40,
    panelLeft: number = 0, panelW: number = 0): void {
    this.items = items.slice();
    this.slotW = slotW;
    this.totalW = slotW * items.length;
    let left: number = keyW / 2 - this.totalW / 2;
    if (panelW > 0) {
      // 转成面板坐标夹紧，再减回键内坐标
      const absLeft: number = panelLeft + left;
      const clamped: number = Math.max(2, Math.min(absLeft, panelW - this.totalW - 2));
      left = clamped - panelLeft;
    }
    this.left = left;
    this.highlight = initial >= 0 && initial < items.length ? initial : 0;
    this.baseHighlight = this.highlight;
    this.tracking = false;
  }

  /** 记下手指按下位置（长按时调一次，做去抖基准） */
  public anchor(x: number): void {
    this.anchorX = x;
  }

  /**
   * 手指移动 → 高亮下标。x/y 相对键左上角（vp），keyH 是键高。
   * 返回 -1 是滑出取消；没过抖动阈值时保持原高亮。
   */
  public track(x: number, y: number, keyH: number): number {
    const slop: number = 10;
    if (!this.tracking && Math.abs(x - this.anchorX) > slop) {
      this.tracking = true;
    }
    if (!this.tracking) {
      return this.highlight;
    }
    // 往下滑出键底一行：取消，抬手不上屏
    if (y > keyH * 1.5) {
      this.highlight = -1;
      return -1;
    }
    // 相对按下点：每过半格挪一项，滑出两端取消
    const steps: number = Math.floor((x - this.anchorX) / this.slotW + 0.5);
    const idx: number = this.baseHighlight + steps;
    if (idx < 0 || idx >= this.items.length) {
      this.highlight = -1;
      return -1;
    }
    this.highlight = idx;
    return idx;
  }

  /** 抬手取结果并清空；返回 -1 是取消（不上屏） */
  public finish(): number {
    const result: number = this.highlight;
    this.items = [];
    this.highlight = -1;
    this.tracking = false;
    return result;
  }
}
