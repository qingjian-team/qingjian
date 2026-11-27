/**
 * 定制工具栏（原型 K17）：已选工具右上角一个减号，点全部工具加到末尾，右上恢复默认。
 * 改动直接写 AppStorage 的 TOOLS，工具栏即时生效。
 */
import { ImeSession } from '../model/ImeSession';
import { ALL_TOOLS, ImeState, ToolDef, toolIcon, toolLabel } from '../model/ImeState';
import { PanelHead } from './PanelHead';

@Component
export struct ToolbarTune {
  @StorageLink(ImeState.TOOLS) tools: string[] = [];
  @StorageProp(ImeState.PAL_KEY) palKey: string = '#FFFFFF';
  @StorageProp(ImeState.PAL_KEY_FN) palKeyFn: string = '#D3D7CC';
  @StorageProp(ImeState.PAL_TEXT) palText: string = '#272727';
  @StorageProp(ImeState.PAL_GLOSS) palGloss: string = '#595959';

  /** 还没加进工具栏的工具 */
  private rest(): string[] {
    const out: string[] = [];
    for (let i = 0; i < ALL_TOOLS.length; i++) {
      if (this.tools.indexOf(ALL_TOOLS[i].id) < 0) {
        out.push(ALL_TOOLS[i].id);
      }
    }
    return out;
  }

  @Builder
  tuneCell(id: string, removable: boolean) {
    Button({ type: ButtonType.Normal, stateEffect: true }) {
    Stack({ alignContent: Alignment.TopEnd }) {
      Column() {
        SymbolGlyph(toolIcon(id))
          .fontSize(23)
          .fontColor([this.palText])
          .height(26)
        Text(toolLabel(id))
          .fontSize(11)
          .fontColor(this.palText)
          .maxLines(1)
          .margin({ top: 6 })
      }
      .width('100%')
      .alignItems(HorizontalAlign.Center)

      if (removable) {
        Text('-')
          .fontSize(15)
          .fontColor(this.palGloss)
          .textAlign(TextAlign.Center)
          .width(22)
          .height(22)
          .borderRadius(11)
          .backgroundColor(this.palKeyFn)
          .margin({ right: 4, top: 0 })
          .onClick((): void => {
            ImeSession.removeTool(id);
          })
      }
    }
    }
    .backgroundColor(Color.Transparent)
    .width('100%')
    .padding(4)
    .borderRadius(10)
    .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
    .onClick((): void => {
      if (!removable) {
        ImeSession.addTool(id);
      }
    })
  }

  build() {
    Column() {
      PanelHead({
        title: '定制工具栏',
        showBack: false,
        leadCheck: true,
        actionText: '恢复默认',
        actionAccent: true,
        onBack: (): void => {
          ImeSession.backToPrevMode();
        },
        onAction: (): void => {
          ImeSession.resetTools();
        }
      })

      Scroll() {
        Column() {
          Text('工具栏（按这个顺序排）')
            .fontSize(12)
            .fontColor(this.palGloss)
            .width('100%')
            .padding({ left: 4, bottom: 10 })

          Grid() {
            ForEach(this.tools, (id: string) => {
              GridItem() {
                this.tuneCell(id, true)
              }
            }, (id: string) => `on_${id}`)
          }
          .columnsTemplate('1fr 1fr 1fr 1fr 1fr')
          .rowsGap(12)
          .columnsGap(0)
          .width('100%')

          Text('全部工具（点一下加到末尾）')
            .fontSize(12)
            .fontColor(this.palGloss)
            .width('100%')
            .padding({ left: 4, top: 16, bottom: 10 })

          Grid() {
            ForEach(this.rest(), (id: string) => {
              GridItem() {
                this.tuneCell(id, false)
              }
            }, (id: string) => `off_${id}`)
          }
          .columnsTemplate('1fr 1fr 1fr 1fr 1fr')
          .rowsGap(12)
          .columnsGap(0)
          .width('100%')
        }
        .width('100%')
      }
      .layoutWeight(1)
      .scrollBar(BarState.Off)
      .align(Alignment.Top)
      .width('100%')
      .padding({ left: 8, right: 8, top: 12, bottom: 12 })
      .margin({ left: 3, right: 3, top: 5 })
      .backgroundColor(this.palKey)
      .borderRadius(14)
    }
    .width('100%')
    .height('100%')
    .padding({ bottom: 6 })
  }
}
