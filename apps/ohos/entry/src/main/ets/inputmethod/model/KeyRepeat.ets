/**
 * 长按连发：按住 420ms 后开始按 55ms 的间隔反复触发（删除键连删用）。
 * 组件里持有一个实例，按下 start、抬手/取消 stop；`fired` 用来判断这次按住
 * 是否已经进入连发，避免抬手时又补发一次。
 */
export class KeyRepeat {
  private hold: number = -1;
  private tick: number = -1;
  /** 本次按住已经进入连发 */
  public fired: boolean = false;

  public start(action: () => void): void {
    this.stop();
    this.fired = false;
    this.hold = setTimeout((): void => {
      this.fired = true;
      action();
      this.tick = setInterval((): void => {
        action();
      }, 55);
    }, 420);
  }

  public stop(): void {
    if (this.hold !== -1) {
      clearTimeout(this.hold);
      this.hold = -1;
    }
    if (this.tick !== -1) {
      clearInterval(this.tick);
      this.tick = -1;
    }
  }
}
