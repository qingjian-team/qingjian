/**
 * 快捷翻译条（M6）：覆盖工具栏区域——源文输入框、译文行、关闭。请求发到独立的轻量
 * Engine（青简翻译句柄），轮询取译文；失败红字，点一下重试。「翻译选中文字」的系统入口
 * 鸿蒙还没有等价物（roadmap 待调研项），先只有条内流程。
 */
import { ImeSession } from '../model/ImeSession';
import { ImeState } from '../model/ImeState';

@Component
export struct TranslateBar {
  @State source: string = '';
  @State result: string = '';
  @State error: string = '';
  @State busy: boolean = false;
  private pollTimer: number = -1;

  aboutToDisappear(): void {
    if (this.pollTimer >= 0) {
      clearInterval(this.pollTimer);
      this.pollTimer = -1;
    }
    ImeSession.cancelTranslation();
    ImeSession.setMetered(false);
    ImeSession.destroyTranslation();
  }

  /** 发一句翻译；译文经轮询取回 */
  private sendTranslate(): void {
    const text = this.source.trim();
    if (text.length === 0) {
      return;
    }
    this.error = '';
    this.result = '';
    this.busy = true;
    ImeSession.setMetered(true); // 浮动条开着不记输入统计
    if (!ImeSession.translateText(text)) {
      this.busy = false;
      this.error = '没发出去：云端没接上';
      return;
    }
    if (this.pollTimer >= 0) {
      clearInterval(this.pollTimer);
    }
    this.pollTimer = setInterval((): void => {
      const text1 = ImeSession.translationPolling();
      if (text1 !== null) {
        clearInterval(this.pollTimer);
        this.pollTimer = -1;
        this.busy = false;
        if (text1.length === 0) {
          this.error = '模型没给出内容，点「翻译」重试';
        } else {
          this.result = text1;
        }
      }
    }, 300);
  }

  build() {
    Column({ space: 6 }) {
      Row() {
        Text('青简翻译')
          .fontSize(14)
          .fontWeight(FontWeight.Medium)
          .fontColor($r('app.color.ime_key_text'))
          .layoutWeight(1)
        Text('×')
          .fontSize(18)
          .fontColor($r('app.color.ime_key_sub'))
          .padding({ left: 12, right: 4 })
          .onClick((): void => {
            ImeSession.backToPrevMode();
          })
      }
      .width('100%')

      TextInput({ placeholder: '要翻译的一句话', text: this.source })
        .fontSize(15)
        .fontColor($r('app.color.ime_key_text'))
        .backgroundColor($r('app.color.ime_key'))
        .borderRadius(8)
        .height(38)
        .width('100%')
        .onChange((value: string): void => {
          this.source = value;
        })
        .onSubmit((): void => {
          this.sendTranslate();
        })

      if (this.busy) {
        Text('翻译中…')
          .fontSize(13)
          .fontColor($r('app.color.ime_key_sub'))
          .width('100%')
      } else if (this.error.length > 0) {
        Text(this.error)
          .fontSize(13)
          .fontColor($r('app.color.ime_danger'))
          .width('100%')
          .onClick((): void => {
            this.sendTranslate();
          })
      } else if (this.result.length > 0) {
        Text(this.result)
          .fontSize(15)
          .fontColor($r('app.color.ime_key_text'))
          .width('100%')
          .maxLines(3)
      }

      Button({ type: ButtonType.Normal, stateEffect: true }) {
        Text('翻译')
          .fontSize(15)
          .fontColor($r('app.color.ime_accent_ink'))
      }
      .width('100%')
      .height(38)
      .backgroundColor($r('app.color.ime_accent'))
      .borderRadius(10)
      .onClick((): void => {
        this.sendTranslate();
      })
    }
    .width('100%')
    .height('100%')
    .padding({ left: 8, right: 8, top: 6, bottom: 6 })
    .backgroundColor($r('app.color.ime_key'))
    .borderRadius(13)
  }
}
