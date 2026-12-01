/**
 * 手写面板（K21，docs/design/harmony-handwriting.md）：只有书写区（田字参考格 + 笔迹）
 * 与右侧顶部起的竖排 ⌫ / 重输 / 空格；顶栏（工具栏 / 候选条）由输入方式页统一挂。
 * 2026-12-01 布局调整：按钮从底部移到右侧腾出书写空间；识别抬笔即触发，
 * 中英切换与回键盘在顶栏工具栏（「键盘」项 → 输入方式面板），故不再占按钮。
 * ⌫ 先删最后一笔（并重识别剩余笔迹），笔迹删完了才退格删上屏的字；长按连发（KeyRepeat）。
 *
 * 识别模型（ochwpro，qingjian-neural::ochw）随包：进面板时 ImeSession.handwritePrepare()
 * 同步加载一次；每抬笔把累计笔迹交 Rust 识别，候选经 Frame 回壳走普通候选条，
 * 点候选 / 空格上屏与打字同一条路（commit 帧）。识别失败或没装模型时面板可用但不识别。
 */
import { ImeSession } from '../model/ImeSession';
import { ImeState } from '../model/ImeState';
import { KeyRepeat } from '../model/KeyRepeat';
import { Glyph } from './Glyph';

/** 一笔：点的 vp 坐标序列（交给 Rust 前不做归一化） */
class Stroke {
  public xs: number[] = [];
  public ys: number[] = [];
}

@Component
export struct HandwritePanel {
  @StorageProp(ImeState.PAL_KEY) palKey: string = '#FFFFFF';
  @StorageProp(ImeState.PAL_TEXT) palText: string = '#272727';
  @StorageProp(ImeState.PAL_GLOSS) palGloss: string = '#595959';
  @StorageProp(ImeState.PAL_BRAND) palBrand: string = '#6E9237';
  @StorageProp(ImeState.PAL_SHADOW) palShadow: string = '#BDC1BA';
  @StorageProp(ImeState.PAL_FAINT) palFaint: string = '#D8D8DC';
  /** 每次上屏（帧 commit 非空）清笔迹：写下一个字 */
  @StorageProp(ImeState.HANDWRITE_COMMIT) @Watch('onCommitted') handwriteCommit: number = 0;
  /** 田字参考格开关（A12 手写设置，缺省开） */
  @StorageProp(ImeState.HW_GRID) hwGrid: boolean = true;

  /** 已落的笔与正在写的一笔 */
  @State private strokes: Stroke[] = [];
  private current: Stroke | null = null;
  private ctx: CanvasRenderingContext2D = new CanvasRenderingContext2D(new RenderingContextSettings(true));
  private ready: boolean = false;
  /** 识别模型装好没有（进面板时加载一次） */
  @State private modelReady: boolean = false;
  /** ⌫ 长按连删（同符号面板） */
  private delRepeat: KeyRepeat = new KeyRepeat();

  aboutToAppear(): void {
    this.modelReady = ImeSession.handwritePrepare();
  }

  aboutToDisappear(): void {
    this.delRepeat.stop();
  }

  /** 一帧带 commit 上屏了：笔迹清空，写下一个字 */
  private onCommitted(): void {
    if (this.strokes.length === 0) {
      return;
    }
    this.strokes = [];
    this.current = null;
    this.redraw();
  }

  private toast(message: string): void {
    try {
      this.getUIContext().getPromptAction().showToast({ message: message });
    } catch (err) {
      // 面板还没挂好时提示失败不影响主流程
    }
  }

  /** 抬笔（或点「识别」）后的识别：结果覆盖上一批候选 */
  private recognize(): void {
    if (!this.modelReady) {
      this.toast('识别模型未就绪');
      return;
    }
    if (this.strokes.length === 0) {
      return;
    }
    // 入参是 [[[x, y], …], …]（一笔是一串 [x, y] 点对），书写区像素坐标
    const payload: number[][][] = [];
    for (const s of this.strokes) {
      const pairs: number[][] = [];
      for (let i = 0; i < s.xs.length; i++) {
        pairs.push([s.xs[i], s.ys[i]]);
      }
      payload.push(pairs);
    }
    ImeSession.handwriteRecognize(payload);
  }

  /** 清笔迹与候选，回空闲态（重输键） */
  private resetStrokes(): void {
    this.strokes = [];
    this.current = null;
    this.redraw();
    ImeSession.handwriteReset();
  }

  /** 退格键：有笔迹先删最后一笔并重识别剩余笔迹；笔迹删完了才退格删上屏的字。
   *  repeat 是长按连发（交给引擎时跳过成对符号删除）。 */
  private backspaceOrStroke(repeat: boolean = false): void {
    if (this.strokes.length > 0) {
      this.strokes.pop();
      this.current = null;
      this.redraw();
      if (this.strokes.length > 0) {
        this.recognize();
      } else {
        // 笔迹删完，候选也收掉，下一按才轮到退格
        ImeSession.handwriteReset();
      }
      return;
    }
    ImeSession.backspace(repeat);
  }

  /** 重画整层：先田字参考格，再笔迹 */
  private redraw(): void {
    const ctx = this.ctx;
    const w = Math.max(1, ctx.width);
    const h = Math.max(1, ctx.height);
    ctx.clearRect(0, 0, w, h);
    // 田字参考格：外框 + 十字 + 对角虚线（淡灰，只是视觉辅助，不参与识别）
    if (this.hwGrid) {
      ctx.strokeStyle = this.palFaint;
      ctx.lineWidth = 0.5;
      ctx.setLineDash([4, 3]);
      ctx.strokeRect(1, 1, w - 2, h - 2);
      ctx.beginPath();
      ctx.moveTo(w / 2, 1);
      ctx.lineTo(w / 2, h - 1);
      ctx.moveTo(1, h / 2);
      ctx.lineTo(w - 1, h / 2);
      ctx.moveTo(1, 1);
      ctx.lineTo(w - 1, h - 1);
      ctx.moveTo(w - 1, 1);
      ctx.lineTo(1, h - 1);
      ctx.stroke();
      ctx.setLineDash([]);
    }
    // 笔迹：品牌色圆头
    ctx.strokeStyle = this.palBrand;
    ctx.lineWidth = 3;
    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';
    for (const s of this.strokes) {
      if (s.xs.length === 0) {
        continue;
      }
      ctx.beginPath();
      ctx.moveTo(s.xs[0], s.ys[0]);
      for (let i = 1; i < s.xs.length; i++) {
        ctx.lineTo(s.xs[i], s.ys[i]);
      }
      ctx.stroke();
    }
  }

  /** 落笔 / 移笔 / 抬笔：记录轨迹并重画（成员名别叫 onTouch，会撞 CustomComponent 的方法） */
  private handleTouch(event: TouchEvent): void {
    const t = event.touches.length > 0 ? event.touches[0] : undefined;
    if (t === undefined) {
      return;
    }
    if (event.type === TouchType.Down) {
      const s = new Stroke();
      s.xs.push(t.x);
      s.ys.push(t.y);
      this.strokes.push(s);
      this.current = s;
    } else if (event.type === TouchType.Move) {
      if (this.current !== null) {
        this.current.xs.push(t.x);
        this.current.ys.push(t.y);
      }
    } else if (event.type === TouchType.Up || event.type === TouchType.Cancel) {
      // 抬笔是笔的边界：把累计笔迹交 Rust 识别（候选覆盖上一批）
      this.current = null;
      this.recognize();
    }
    this.redraw();
  }

  /** 功能行的一个键（键面与键盘同一套：白底圆角）；repeat 非空表示长按连发 */
  @Builder
  fnKey(label: string, width: number, icon: Resource | undefined, onTap: () => void,
    repeat: KeyRepeat | undefined) {
    Button({ type: ButtonType.Normal, stateEffect: true }) {
      if (icon !== undefined) {
        Glyph({ icon: icon, iconSize: 18, tint: this.palText })
      } else {
        Text(label)
          .fontSize(16)
          .fontColor(this.palText)
          .maxLines(1)
      }
    }
    .width(width)
    .height(44)
    .backgroundColor(this.palKey)
    .borderRadius(7)
    .shadow({ radius: 1, offsetX: 0, offsetY: 1.5, color: this.palShadow })
    .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
    .onClick((): void => {
      // 连发键由 onTouch 处理，这里跳过，避免抬手补发与 onClick 重复删两次
      if (repeat === undefined) {
        onTap();
      }
    })
    .onTouch((event: TouchEvent): void => {
      if (repeat === undefined) {
        return;
      }
      if (event.type === TouchType.Down) {
        repeat.start((): void => {
          onTap();
        });
      } else if (event.type === TouchType.Up || event.type === TouchType.Cancel) {
        repeat.stop();
        // 没进入连发才是普通点按：抬手补一次；已进入则连发里删过，不再补
        if (event.type === TouchType.Up && !repeat.fired) {
          onTap();
        }
        repeat.fired = false;
      }
    })
  }

  build() {
    Row({ space: 6 }) {
      // 书写区：白卡片 + 田字格，左侧占满剩余宽度与全高
      Stack({ alignContent: Alignment.Center }) {
        Canvas(this.ctx)
          .width('100%')
          .height('100%')
          .onReady((): void => {
            this.ready = true;
            this.redraw();
          })
          .onTouch((event: TouchEvent): void => {
            this.handleTouch(event);
          })

        // 空闲提示（叠在 canvas 上层；落笔后由笔迹盖住，上屏清笔迹后回来）
        if (this.strokes.length === 0) {
          Text(this.modelReady ? '在此写字' : '识别模型未就绪')
            .fontSize(15)
            .fontColor(this.palGloss)
        }
      }
      .layoutWeight(1)
      .height('100%')
      .backgroundColor(this.palKey)
      .borderRadius(14)
      .clip(true)
      .margin({ left: 6, top: 6, bottom: 6 })

      // 右侧竖排：⌫ / 重输 / 空格。识别抬笔即触发、中英与回键盘在顶栏工具栏，
      // 不再占按钮；退格从最左移到右侧（2026-12-01 布局调整）
      Column({ space: 6 }) {
        this.fnKey('', 52, $r('sys.symbol.delete_left'), (): void => {
          // 连发中（fired）把 repeat 传给引擎；普通点按为 false
          this.backspaceOrStroke(this.delRepeat.fired);
        }, this.delRepeat)
        this.fnKey('重输', 52, undefined, (): void => {
          this.resetStrokes();
        }, undefined)
        this.fnKey('空格', 52, undefined, (): void => {
          // 空格顶首选（等价点候选第一条）；没有候选原样上屏空格
          ImeSession.space();
        }, undefined)
      }
      .width(52)
      .height('100%')
      .justifyContent(FlexAlign.Start)
      .margin({ right: 6, top: 6, bottom: 6 })
    }
    .width('100%')
    .height('100%')
  }
}
