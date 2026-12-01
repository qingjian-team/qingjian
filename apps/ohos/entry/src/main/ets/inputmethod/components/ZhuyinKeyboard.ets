/**
 * 注音大千键盘：四行注音键 + 底行。键面印注音符号，左上角标是大千键位的 ASCII 码，
 * 上屏发的就是那个码（引擎 zhuyin::layout::map_key 解码成注音，进组字）。
 * 键位对齐安卓 KeyboardLayout.zhuyin：首行 11 键平分自然略窄，末行十键缩 0.85 给删除让位；
 * 空格是一声（组字中还缺声调时引擎补）。宽度算法同 QwertyKeyboard：固定宽键占固定值，
 * 弹性键平分剩余宽度，按 PanelController 写进 AppStorage 的面板实际宽度算。
 * 长按气泡选键面上的备用字符（注音符号 / 大千码角标），不做横滑换键。
 */
import { KeyCap } from './KeyCap';
import { KeyDef, keyboardAreaVp, rowWidths, zhuyinRows } from '../data/KeyLayout';
import { ImeState } from '../model/ImeState';

/** 键盘左右外边距（同 26 键） */
const BOARD_PAD: number = 3;
/** 键距（dp） */
const KEY_GAP: number = 5;
/** 行间（dp） */
const ROW_GAP: number = 5;

@Component
export struct ZhuyinKeyboard {
  private rows: KeyDef[][] = zhuyinRows();
  /** 面板实际宽度（vp）：由 PanelController 按屏幕密度算好 */
  @StorageProp(ImeState.PANEL_W) panelW: number = 360;
  /** 面板实际高度（vp） */
  @StorageProp(ImeState.PANEL_H) panelH: number = 272;
  @StorageProp(ImeState.MODE) mode: string = ImeState.MODE_QWERTY;
  /** 宽度缓存：只在面板宽度变化时重算 */
  private cacheW: number = -1;
  private cache: number[][] = [];

  /** 一排键高：面板总高减去顶部条后五行平分（注音比 26 键多一行） */
  private keyH(): number {
    const area = keyboardAreaVp(this.panelH, this.mode === ImeState.MODE_RESIZE);
    return Math.max(26, (area - ROW_GAP * 4) / 5);
  }

  /** 五行宽度（按面板宽度缓存） */
  private layout(): number[][] {
    if (Math.abs(this.cacheW - this.panelW) < 0.1 && this.cache.length === this.rows.length) {
      return this.cache;
    }
    const out: number[][] = [];
    for (let i = 0; i < this.rows.length; i++) {
      out.push(rowWidths(this.rows[i], this.panelW - BOARD_PAD * 2, KEY_GAP));
    }
    this.cache = out;
    this.cacheW = this.panelW;
    return out;
  }

  /** 一个键左边缘在整排内容区里的 x（长按气泡贴边夹紧换算用） */
  private keyLeft(rowIndex: number, keyIndex: number): number {
    const widths = this.layout()[rowIndex];
    let left = 0;
    for (let i = 0; i < keyIndex && i < widths.length; i++) {
      left += widths[i] + KEY_GAP;
    }
    return left;
  }

  build() {
    Column() {
      ForEach(this.rows, (row: KeyDef[], rowIndex: number) => {
        Row({ space: KEY_GAP }) {
          ForEach(row, (k: KeyDef, keyIndex: number) => {
            KeyCap({
              k: k,
              w: this.layout()[rowIndex][keyIndex],
              h: this.keyH(),
              // 键左边缘在面板内的 x：首行 11 键窄，两槽气泡比键宽得多，贴边夹紧要用真值
              panelLeft: BOARD_PAD + this.keyLeft(rowIndex, keyIndex)
            })
          }, (k: KeyDef, keyIndex: number) => `${rowIndex}_${keyIndex}_${k.label}`)
        }
        .width('100%')
        .height(this.keyH())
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
