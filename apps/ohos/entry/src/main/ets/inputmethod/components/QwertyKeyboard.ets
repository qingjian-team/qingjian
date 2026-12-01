/**
 * 26 键键盘（原型 K1）：四行键。
 * 宽度全部由这里按面板实际宽度算出来：固定宽键占固定值，弹性键（weight>0）平分
 * 剩余宽度。宽度取自 PanelController 写进 AppStorage 的面板尺寸，不再靠 onAreaChange
 * 实测——那个回调在软键盘面板里不生效，键盘会一直按兜底宽排版，右侧空出一截。
 */
import { KeyCap } from './KeyCap';
import { KeyDef, keyboardAreaVp, qwertyRows, rowInset, rowWidths } from '../data/KeyLayout';
import { ImeState } from '../model/ImeState';

/** 键盘左右外边距（原型 .kb padding 0 3px） */
const BOARD_PAD: number = 3;
/** 键距（dp） */
const KEY_GAP: number = 5;
/** 行间（dp） */
const ROW_GAP: number = 5;

@Component
export struct QwertyKeyboard {
  private rows: KeyDef[][] = qwertyRows();
  /** 面板实际宽度（vp）：由 PanelController 按屏幕密度算好 */
  @StorageProp(ImeState.PANEL_W) panelW: number = 360;
  /** 面板实际高度（vp） */
  @StorageProp(ImeState.PANEL_H) panelH: number = 272;
  @StorageProp(ImeState.MODE) mode: string = ImeState.MODE_QWERTY;
  /** 全角标点开关变了重排键位（逗号句号的键面换全 / 半角） */
  @StorageProp(ImeState.FULL_WIDTH) fullWidth: boolean = true;
  /** 宽度缓存：只在面板宽度变化时重算，避免每帧每键都算一遍 */
  private cacheW: number = -1;
  private cache: number[][] = [];
  /** 键位缓存跟着全角开关走：开关变了键面标签要换 */
  private cacheFull: boolean | null = null;

  /** 四排键位（全角开关变了重取一遍，逗号句号的键面与上屏码跟着换） */
  private keyboardRows(): KeyDef[][] {
    if (this.cacheFull !== this.fullWidth) {
      this.rows = qwertyRows();
      this.cacheFull = this.fullWidth;
    }
    return this.rows;
  }

  /** 一排键高：面板总高减去顶部条后四行平分（面板缩放时窗口高度会跟着变） */
  private keyH(): number {
    const area = keyboardAreaVp(this.panelH, this.mode === ImeState.MODE_RESIZE);
    return Math.max(30, (area - ROW_GAP * 3) / 4);
  }

  /** 四排宽度（按面板宽度缓存） */
  private layout(): number[][] {
    if (Math.abs(this.cacheW - this.panelW) < 0.1 && this.cache.length === this.rows.length) {
      return this.cache;
    }
    const out: number[][] = [];
    for (let i = 0; i < this.rows.length; i++) {
      out.push(rowWidths(this.rows[i], this.panelW - BOARD_PAD * 2 - rowInset(i) * 2, KEY_GAP));
    }
    this.cache = out;
    this.cacheW = this.panelW;
    return out;
  }

  /** 一个键左边缘在整排内容区里的 x（长按气泡贴边夹紧换算用） */
  private keyLeft(rowIndex: number, keyIndex: number): number {
    const widths = this.layout()[rowIndex];
    let left = rowInset(rowIndex);
    for (let i = 0; i < keyIndex && i < widths.length; i++) {
      left += widths[i] + KEY_GAP;
    }
    return left;
  }

  build() {
    Column() {
      ForEach(this.keyboardRows(), (row: KeyDef[], rowIndex: number) => {
        Row({ space: KEY_GAP }) {
          ForEach(row, (k: KeyDef, keyIndex: number) => {
            KeyCap({
              k: k,
              w: this.layout()[rowIndex][keyIndex],
              h: this.keyH(),
              // 键左边缘在面板内的 x（长按气泡贴边夹紧用）
              panelLeft: BOARD_PAD + this.keyLeft(rowIndex, keyIndex)
            })
          }, (k: KeyDef, keyIndex: number) => `${rowIndex}_${keyIndex}_${k.label}`)
        }
        .width('100%')
        .height(this.keyH())
        .padding({ left: rowInset(rowIndex), right: rowInset(rowIndex) })
        .margin({ bottom: rowIndex === this.rows.length - 1 ? 0 : ROW_GAP })
        .alignItems(VerticalAlign.Center)
      }, (row: KeyDef[], rowIndex: number) => `row_${rowIndex}`)
    }
    .width('100%')
    .layoutWeight(1)
    .padding({ left: BOARD_PAD, right: BOARD_PAD })
    .justifyContent(FlexAlign.Start)
    // 按键气泡浮在键上方（溢出键盘区、压到工具栏），整层提到工具栏之上才不被遮住
    .zIndex(1)
  }
}
