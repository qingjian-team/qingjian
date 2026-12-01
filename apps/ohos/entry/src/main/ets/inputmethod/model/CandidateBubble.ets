/**
 * 候选长按气泡：横排槽位的命中逻辑（纯逻辑，无 ArkUI 声明，宿主机可自检）。
 * 对标安卓 CandidateBarView 的译词气泡：译词在前、末尾可选「删除」，手指横滑高亮、
 * 抬手上屏或删词；气泡纵向画在键盘区中间（离手指远、看得清）、横向固定面板居中，
 * 不溢出面板。手指不在气泡上，所以命中按「相对按下点的位移」算：滑左高亮往左、
 * 滑右往右，不会一动手就先跳到另一侧。
 */

/** 气泡一格：一行大字 + 一行小字附注 */
export class BubbleItem {
  public title: string = '';
  public note: string = '';
  /** 生词译文用橙色 */
  public fresh: boolean = false;
  /** 末尾的「删除 / 不再优先」 */
  public forget: boolean = false;

  constructor(title: string, note: string, fresh: boolean = false, forget: boolean = false) {
    this.title = title;
    this.note = note;
    this.fresh = fresh;
    this.forget = forget;
  }
}

export class CandidateBubble {
  public items: BubbleItem[] = [];
  /** 当前高亮；-1 是滑出取消 */
  public highlight: number = -1;
  /** 「删除」在 items 里的下标；-1 是不可删 */
  public forgetAt: number = -1;
  /** 单槽宽（vp） */
  public slotW: number = 64;
  public totalW: number = 0;
  /** 气泡的显示左边缘（vp）：固定面板中间，只管画，不参与命中 */
  public drawLeft: number = 0;
  public showing: boolean = false;
  /** 手指按下时的 x（面板坐标）与弹开时的高亮：命中按相对位移算 */
  private anchorX: number = 0;
  private baseHighlight: number = 0;

  /**
   * 弹气泡。panelW 是面板宽，anchorX 是手指在面板内的 x：显示位置固定在面板正中间，
   * 命中以按下点为零点，按下时不滑抬手就选 initial。
   */
  public open(items: BubbleItem[], anchorX: number, panelW: number, slotW: number = 64): void {
    this.items = items.slice();
    this.slotW = slotW;
    this.totalW = slotW * this.items.length;
    this.forgetAt = -1;
    for (let i = 0; i < items.length; i++) {
      if (items[i].forget) {
        this.forgetAt = i;
      }
    }
    // 有译文默认选第一条；只有「删除」时不预选，必须滑进气泡才生效（同安卓）
    this.highlight = this.forgetAt === 0 ? -1 : 0;
    this.baseHighlight = this.highlight;
    this.anchorX = anchorX;
    // 显示位置：固定面板居中
    this.drawLeft = Math.max(2, Math.min((panelW - this.totalW) / 2, panelW - this.totalW - 2));
    this.showing = true;
  }

  /** 手指横滑（x 为面板坐标）：相对按下点每过半格挪一项，滑出两端取消 */
  public track(x: number): number {
    const steps: number = Math.floor((x - this.anchorX) / this.slotW + 0.5);
    const at: number = this.baseHighlight + steps;
    if (at < 0 || at >= this.items.length) {
      this.highlight = -1;
      return -1;
    }
    this.highlight = at;
    return at;
  }

  /** 跟手滑动：ArkUI 要换新实例才重画，复制当前状态再按新位置算高亮 */
  public withTrack(x: number): CandidateBubble {
    const next = new CandidateBubble();
    next.items = this.items;
    next.slotW = this.slotW;
    next.totalW = this.totalW;
    next.forgetAt = this.forgetAt;
    next.drawLeft = this.drawLeft;
    next.anchorX = this.anchorX;
    next.baseHighlight = this.baseHighlight;
    next.highlight = this.highlight;
    next.showing = true;
    next.track(x);
    return next;
  }

  /** 抬手：返回高亮下标（-1 取消），并收起 */
  public finish(): number {
    const result: number = this.highlight;
    this.showing = false;
    this.highlight = -1;
    return result;
  }

  public close(): void {
    this.showing = false;
    this.highlight = -1;
    this.items = [];
  }
}
