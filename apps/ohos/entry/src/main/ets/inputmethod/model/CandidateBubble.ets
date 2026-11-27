/**
 * 候选长按气泡：横排槽位的命中逻辑（纯逻辑，无 ArkUI 声明，宿主机可自检）。
 * 对标安卓 CandidateBarView 的译词气泡：译词在前、末尾可选「删除」，手指横滑高亮、
 * 抬手上屏或删词；气泡横向按手指位置夹进面板，纵向画在键盘区中间（离手指远、看得清），
 * 不溢出面板。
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
  /** 气泡左边缘（vp，面板坐标，已夹紧）——滑动的命中锚点，跟手指按下位置走 */
  public left: number = 0;
  /** 气泡的显示左边缘（vp）：固定在面板中间，只管画，不参与命中 */
  public drawLeft: number = 0;
  public showing: boolean = false;

  /**
   * 弹气泡。panelW 是面板宽，anchorX 是手指在面板内的 x：命中区按锚点居中（横滑映射
   * 同安卓，槽位就在手指下面），显示位置固定在面板正中间。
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
    // 命中锚点：按手指位置居中后夹进面板
    this.left = Math.max(2, Math.min(anchorX - this.totalW / 2, panelW - this.totalW - 2));
    // 显示位置：固定面板居中
    this.drawLeft = Math.max(2, Math.min((panelW - this.totalW) / 2, panelW - this.totalW - 2));
    this.showing = true;
  }

  /** 手指横滑（x 为面板坐标）：落在哪个槽高亮哪个，滑出两端取消 */
  public track(x: number): number {
    const at: number = Math.floor((x - this.left) / this.slotW);
    if (at < 0 || at >= this.items.length) {
      this.highlight = -1;
      return -1;
    }
    this.highlight = at;
    return at;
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
