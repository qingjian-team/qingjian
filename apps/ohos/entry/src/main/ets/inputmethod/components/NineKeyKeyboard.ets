/**
 * 九宫格键盘（原型 K3）：左标点列（一列可上下滑，一屏 4 个）+ 3×3（分词键在 1 位）
 * + 右列 删除/重输/0，底行 符/123/空格/中/⏎，底行「符」与左列同宽（44dp）好对齐。
 * 「123」进数字九宫格：左列换成可滑的符号列，右列 删除/./@，
 * 底行 符/返回/0/空格/⏎，对齐安卓 numbers()。
 */
import { KeyCap } from './KeyCap';
import { KeyDef, keyboardAreaVp, nineBottomRow, nineGridRows, nineLeftCol, nineRightCol,
  numberBottomRow, numberGridRows, numberLeftCol, numberRightCol, rowWidths } from '../data/KeyLayout';
import { ImeState } from '../model/ImeState';

const BOARD_PAD: number = 4;
const GAP: number = 3.5;
const BOTTOM_H: number = 50;
const BOTTOM_GAP: number = 5;
/** 左侧标点/符号列宽 */
const SIDE_W: number = 46;
/** 右侧功能列宽：与底行绿色回车键同宽（KeyLayout 里回车固定 56） */
const RIGHT_W: number = 56;

@Component
export struct NineKeyKeyboard {
  /** 面板实际宽度（vp）：由 PanelController 按屏幕密度算好 */
  @StorageProp(ImeState.PANEL_W) panelW: number = 360;
  @StorageProp(ImeState.PANEL_H) panelH: number = 272;
  @StorageProp(ImeState.MODE) mode: string = ImeState.MODE_NINE;
  /** 全角标点开关变了重画左列（，。？！的键面换全 / 半角） */
  @StorageProp(ImeState.FULL_WIDTH) fullWidth: boolean = true;

  /** 数字九宫格：键位表整组换成数字那套 */
  private isPad(): boolean {
    return this.mode === ImeState.MODE_NUMBER;
  }

  private leftCol(): KeyDef[] {
    return this.isPad() ? numberLeftCol() : nineLeftCol();
  }

  private gridRows(): KeyDef[][] {
    return this.isPad() ? numberGridRows() : nineGridRows();
  }

  private rightCol(): KeyDef[] {
    return this.isPad() ? numberRightCol() : nineRightCol();
  }

  private bottomRow(): KeyDef[] {
    return this.isPad() ? numberBottomRow() : nineBottomRow();
  }

  /** 键盘区高度（vp）：面板总高减去顶部条 */
  private areaH(): number {
    return keyboardAreaVp(this.panelH, this.mode === ImeState.MODE_RESIZE);
  }

  private gridW(): number {
    return Math.max(60, this.panelW - BOARD_PAD * 2 - SIDE_W - RIGHT_W - GAP * 2);
  }

  private cellW(): number {
    return (this.gridW() - GAP * 2) / 3;
  }

  /** 上半区高度（含左列、3×3、右列） */
  private topH(): number {
    return Math.max(120, this.areaH() - BOTTOM_H - BOTTOM_GAP);
  }

  private cellH(): number {
    return (this.topH() - GAP * 2) / 3;
  }

  private leftCellH(): number {
    return (this.topH() - GAP * 3) / 4;
  }

  /** 3×3 区左边缘在面板内的 x（长按气泡贴边夹紧要用真值） */
  private gridLeft(): number {
    return BOARD_PAD + SIDE_W + GAP;
  }

  /** 一个格键左边缘在面板内的 x */
  private gridKeyLeft(col: number): number {
    return this.gridLeft() + col * (this.cellW() + GAP);
  }

  /** 左列：一列可上下滑的按键（九宫格是标点，数字键盘是符号），一屏 4 个。
   *  列里的键不接管滑动（cursorDrag: false），上下滑留给 Scroll。 */
  @Builder
  sideColumn() {
    Scroll() {
      Column({ space: GAP }) {
        ForEach(this.leftCol(), (k: KeyDef, idx: number) => {
          KeyCap({ k: k, w: SIDE_W, h: this.leftCellH(), cursorDrag: false })
        }, (k: KeyDef, idx: number) => `side_${this.mode}_${idx}_${k.data}_${k.label}`)
      }
    }
    .width(SIDE_W)
    .height('100%')
    .scrollBar(BarState.Off)
    .scrollable(ScrollDirection.Vertical)
    .edgeEffect(EdgeEffect.None)
  }

  build() {
    Column() {
      Row({ space: GAP }) {
        this.sideColumn()

        // 中间 3×3
        Column({ space: GAP }) {
          ForEach(this.gridRows(), (row: KeyDef[], rowIndex: number) => {
            Row({ space: GAP }) {
          ForEach(row, (k: KeyDef, colIndex: number) => {
            KeyCap({
              k: k, w: this.cellW(), h: this.cellH(),
              // 数字键有长按气泡（选字母 / 数字），气泡比键宽要贴边夹紧
              panelLeft: this.gridKeyLeft(colIndex)
            })
          }, (k: KeyDef, colIndex: number) => `g_${this.mode}_${rowIndex}_${colIndex}`)
            }
            .width('100%')
            .height(this.cellH())
            .alignItems(VerticalAlign.Center)
          }, (row: KeyDef[], rowIndex: number) => `gr_${this.mode}_${rowIndex}`)
        }
        .width(this.gridW())
        .height('100%')

        // 右列（与底行回车键同宽）
        Column({ space: GAP }) {
          ForEach(this.rightCol(), (k: KeyDef, idx: number) => {
            KeyCap({ k: k, w: RIGHT_W, h: this.cellH() })
          }, (k: KeyDef, idx: number) => `r_${this.mode}_${idx}_${k.label}`)
        }
        .width(RIGHT_W)
        .height('100%')
      }
      .width('100%')
      .height(this.topH())
      .alignItems(VerticalAlign.Top)

      // 底行
      Row({ space: 5 }) {
        ForEach(this.bottomRow(), (k: KeyDef, idx: number) => {
          KeyCap({
            k: k,
            w: rowWidths(this.bottomRow(), this.panelW - BOARD_PAD * 2, 5)[idx],
            h: BOTTOM_H
          })
        }, (k: KeyDef, idx: number) => `b_${this.mode}_${idx}_${k.label}`)
      }
      .width('100%')
      .height(BOTTOM_H)
      .margin({ top: BOTTOM_GAP })
      .alignItems(VerticalAlign.Center)
    }
    .width('100%')
    .layoutWeight(1)
    .padding({ left: BOARD_PAD, right: BOARD_PAD })
    .justifyContent(FlexAlign.Start)
    // 按键气泡浮在键上方（溢出键盘区、压到工具栏），整层提到工具栏之上才不被遮住
    .zIndex(1)
  }
}
