/**
 * 26 键符号键盘（「符」键直达，键位对齐安卓 symbols()）：
 * 第一行数字、第二行常用标点、第三行长标点 + 删除、第四行 更多/返回/空格/中英/⏎。
 * 「更多」才进完整符号面板（SymbolPanel）。尺寸算法与 26 键字母键盘一致。
 */
import { KeyCap } from './KeyCap';
import { KeyDef, keyboardAreaVp, rowWidths, symbolPadRows } from '../data/KeyLayout';
import { ImeState } from '../model/ImeState';

/** 左右外边距（原型 .kb padding 0 3px） */
const BOARD_PAD: number = 3;
/** 键距（dp） */
const KEY_GAP: number = 5;
/** 行间（dp） */
const ROW_GAP: number = 5;

@Component
export struct SymbolPadKeyboard {
  @StorageProp(ImeState.PANEL_W) panelW: number = 360;
  @StorageProp(ImeState.PANEL_H) panelH: number = 272;
  @StorageProp(ImeState.MODE) mode: string = ImeState.MODE_SYMBOL_PAD;
  @StorageLink(ImeState.CHINESE) chinese: boolean = true;
  /** 宽度缓存：切中英时行内容变了，用 chinese 一起做键 */
  private cacheZh: boolean = true;
  private cacheW: number = -1;
  private cache: number[][] = [];

  private rows(): KeyDef[][] {
    return symbolPadRows(this.chinese);
  }

  /** 一排键高：四行平分键盘区 */
  private keyH(): number {
    const area = keyboardAreaVp(this.panelH, this.mode === ImeState.MODE_RESIZE);
    return Math.max(30, (area - ROW_GAP * 3) / 4);
  }

  private layout(): number[][] {
    if (Math.abs(this.cacheW - this.panelW) < 0.1 && this.cacheZh === this.chinese
      && this.cache.length === this.rows().length) {
      return this.cache;
    }
    const rows = this.rows();
    const out: number[][] = [];
    for (let i = 0; i < rows.length; i++) {
      out.push(rowWidths(rows[i], this.panelW - BOARD_PAD * 2, KEY_GAP));
    }
    this.cache = out;
    this.cacheW = this.panelW;
    this.cacheZh = this.chinese;
    return out;
  }

  build() {
    Column() {
      ForEach(this.rows(), (row: KeyDef[], rowIndex: number) => {
        Row({ space: KEY_GAP }) {
          ForEach(row, (k: KeyDef, keyIndex: number) => {
            KeyCap({
              k: k,
              w: this.layout()[rowIndex][keyIndex],
              h: this.keyH()
            })
          }, (k: KeyDef, keyIndex: number) => `sp_${this.chinese}_${rowIndex}_${keyIndex}_${k.data}${k.label}`)
        }
        .width('100%')
        .height(this.keyH())
        .margin({ bottom: rowIndex === 3 ? 0 : ROW_GAP })
        .alignItems(VerticalAlign.Center)
      }, (row: KeyDef[], rowIndex: number) => `sprow_${this.chinese}_${rowIndex}`)
    }
    .width('100%')
    .layoutWeight(1)
    .padding({ left: BOARD_PAD, right: BOARD_PAD })
    .justifyContent(FlexAlign.Start)
    // 按键气泡浮在键上方（溢出键盘区、压到工具栏），整层提到工具栏之上才不被遮住
    .zIndex(1)
  }
}
