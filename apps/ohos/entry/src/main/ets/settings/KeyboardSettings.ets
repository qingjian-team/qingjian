/**
 * A4 键盘页（harmony-ui.md）：尺寸组（键盘高度滑块 + 百分比、全面屏适配、左手布局）+
 * 按键组（按键震动档、键面字号、按键气泡）。两条脚注。
 */
import { ImePrefs } from '../inputmethod/model/ImePrefs';
import { ImeSession } from '../inputmethod/model/ImeSession';
import { ImeState } from '../inputmethod/model/ImeState';
import { SetFoot, SetGroup, SetGroupTitle, SetSegment, SetSwitchRow } from './SettingsUI';

const HEIGHTS: number[] = [0.8, 0.9, 1.0, 1.1, 1.2, 1.3];
const SCALES: string[] = ['小', '标准', '大', '特大'];
const SCALE_VALUES: number[] = [0.85, 1.0, 1.15, 1.3];
const VIBRATIONS: string[] = ['关', '轻', '标准', '重'];

@Component
export struct KeyboardSettingsPage {
  @State heightIndex: number = 2;
  @State fullFit: boolean = true;
  @State leftHand: boolean = false;
  @State vibrate: number = 2;
  @State clickSound: boolean = true;
  @State keycapScale: number = 1;
  @State popup: boolean = true;

  aboutToAppear(): void {
    const scale = ImePrefs.keyboardScale();
    let best = 0;
    for (let i = 0; i < HEIGHTS.length; i++) {
      if (Math.abs(HEIGHTS[i] - scale) < Math.abs(HEIGHTS[best] - scale)) {
        best = i;
      }
    }
    this.heightIndex = best;
    this.fullFit = ImePrefs.getBoolPub(ImeState.FULL_FIT, true);
    this.leftHand = ImePrefs.getBoolPub(ImeState.LEFT_HAND, false);
    this.vibrate = ImePrefs.getNumberPub('keyVibrateLevel', 2);
    this.clickSound = ImePrefs.getBoolPub(ImeState.KEY_CLICK_SOUND, true);
    this.keycapScale = ImePrefs.keycapScale();
    this.popup = ImePrefs.getBoolPub(ImeState.KEY_POPUP, true);
  }

  private setHeight(index: number): void {
    this.heightIndex = index;
    ImeSession.setKeyboardScale(HEIGHTS[index]);
  }

  build() {
    Scroll() {
      Column() {
        SetGroupTitle({ label: '尺寸' })
        SetGroup() {
          Column({ space: 10 }) {
            Row() {
              Text('键盘高度')
                .fontSize(16)
                .fontColor($r('app.color.set_text'))
              Blank()
              Text(`${Math.round(HEIGHTS[this.heightIndex] * 100)}%`)
                .fontSize(15)
                .fontColor($r('app.color.set_sub'))
            }
            .width('100%')

            // 高度档：六个刻度
            Row() {
              ForEach(HEIGHTS, (_h: number, index: number) => {
                Text(`${Math.round(_h * 100)}`)
                  .fontSize(12)
                  .fontColor(index === this.heightIndex
                    ? $r('app.color.set_brand') : $r('app.color.set_sub'))
                  .textAlign(TextAlign.Center)
                  .layoutWeight(1)
                  .height(32)
                  .borderRadius(7)
                  .backgroundColor(index === this.heightIndex
                    ? $r('app.color.set_brand_soft') : $r('app.color.set_fill'))
                  .margin({ right: index === HEIGHTS.length - 1 ? 0 : 4 })
                  .onClick((): void => {
                    this.setHeight(index);
                  })
              }, (h: number) => `h_${h}`)
            }
            .width('100%')
          }
          .width('100%')
          .padding({ left: 14, right: 14, top: 12, bottom: 12 })

          SetSwitchRow({
            title: '全面屏适配',
            desc: '底部地球与手势条同色，键盘整体上移',
            on: this.fullFit,
            index: 0,
            total: 2,
            onChange: (on: boolean): void => {
              this.fullFit = on;
              ImePrefs.toggleFlagTo(ImeState.FULL_FIT, on);
            }
          })
          SetSwitchRow({
            title: '左手布局',
            desc: '符号面板的分类挪到左列',
            on: this.leftHand,
            index: 1,
            total: 2,
            onChange: (on: boolean): void => {
              this.leftHand = on;
              ImePrefs.toggleFlagTo(ImeState.LEFT_HAND, on);
            }
          })
        }
        SetFoot({ label: '高度在输入法面板里也能调：工具栏的「键盘高度」。' })
        SetFoot({ label: '左手布局换手打字时，常用键都挪到拇指够得着的一侧。' })

        SetGroupTitle({ label: '按键' })
        SetGroup() {
          Column({ space: 10 }) {
            Text('按键震动')
              .fontSize(16)
              .fontColor($r('app.color.set_text'))
            SetSegment({
              options: VIBRATIONS,
              selected: this.vibrate,
              onPick: (index: number): void => {
                this.vibrate = index;
                ImePrefs.setNumberPub('keyVibrateLevel', index);
                ImePrefs.setBoolPub(ImeState.KEY_SOUND, index > 0);
              }
            })
          }
          .width('100%')
          .padding({ left: 14, right: 14, top: 12, bottom: 12 })

          SetSwitchRow({
            title: '按键声音',
            on: this.clickSound,
            onChange: (on: boolean): void => {
              this.clickSound = on;
              ImePrefs.toggleFlagTo(ImeState.KEY_CLICK_SOUND, on);
            }
          })

          Column({ space: 10 }) {
            Text('键面字号')
              .fontSize(16)
              .fontColor($r('app.color.set_text'))
            SetSegment({
              options: SCALES,
              selected: SCALE_VALUES.indexOf(this.keycapScale) >= 0
                ? SCALE_VALUES.indexOf(this.keycapScale) : 1,
              onPick: (index: number): void => {
                this.keycapScale = SCALE_VALUES[index];
                ImePrefs.setKeycapScale(SCALE_VALUES[index]);
              }
            })
          }
          .width('100%')
          .padding({ left: 14, right: 14, top: 12, bottom: 12 })

          SetSwitchRow({
            title: '按键气泡',
            desc: '按下字母时在上面放大显示',
            on: this.popup,
            index: 0,
            total: 1,
            onChange: (on: boolean): void => {
              this.popup = on;
              ImePrefs.toggleFlagTo(ImeState.KEY_POPUP, on);
            }
          })
        }
        SetFoot({ label: '候选字号在外观页；震动与声音跟随同一档。' })

        Column().height(24)
      }
      .width('100%')
      .padding({ left: 16, right: 16 })
    }
    .width('100%')
    .height('100%')
    .scrollBar(BarState.Off)
    .align(Alignment.Top)
  }
}
