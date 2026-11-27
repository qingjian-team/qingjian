/**
 * 键盘高度（原型 K18）：键盘上方一条把手 + 提示 + 右上绿色「完成」胶囊。
 * 上下拖动把手改键盘高度（0.8–1.3 倍），面板窗口跟着重设，键盘键高实时缩放。
 */
import { ImeSession } from '../model/ImeSession';
import { ImeState } from '../model/ImeState';

const BASE_VP: number = 272;

@Component
export struct ResizeOverlay {
  @StorageLink(ImeState.KB_SCALE) kbScale: number = 1;
  @StorageProp(ImeState.PAL_KEY_FN) palKeyFn: string = '#D3D7CC';
  @StorageProp(ImeState.PAL_BRAND) palBrand: string = '#6E9237';
  @StorageProp(ImeState.PAL_GLOSS) palGloss: string = '#595959';
  /** 手势开始时的缩放，按位移增量重算，避免累加漂移 */
  private startScale: number = 1;

  build() {
    Column() {
      Row() {
        Column().layoutWeight(1)

        // 把手
        Column()
          .width(52)
          .height(4)
          .borderRadius(2)
          .backgroundColor(this.palKeyFn)

        Row() {
          Text('完成')
            .fontSize(14)
            .fontColor(Color.White)
            .padding({ left: 18, right: 18, top: 7, bottom: 7 })
            .borderRadius(16)
            .backgroundColor(this.palBrand)
            .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
            .onClick((): void => {
              ImeSession.backToPrevMode();
            })
        }
        .layoutWeight(1)
        .justifyContent(FlexAlign.End)
      }
      .width('100%')
      .height(30)
      .padding({ right: 10 })
      .alignItems(VerticalAlign.Center)
      .gesture(
        PanGesture({ direction: PanDirection.Vertical })
          .onActionStart((): void => {
            this.startScale = this.kbScale;
          })
          .onActionUpdate((event: GestureEvent): void => {
            const next = this.startScale - event.offsetY / BASE_VP;
            ImeSession.setKeyboardScale(next);
          })
      )

      Text(`上下拖动调整键盘高度（${Math.round(this.kbScale * 100)}%）`)
        .fontSize(13)
        .fontColor(this.palGloss)
        .textAlign(TextAlign.Center)
        .width('100%')
        .padding({ bottom: 6 })
    }
    .width('100%')
    .padding({ top: 4 })
  }
}
