/**
 * 语音面板（docs/design/voice-and-swipe.md，M6）：覆盖键盘，中间一句话 + 波形占位，
 * 底部 撤回 / 录音钮 / 发送。录音块经 Recorder 交引擎（voiceFeed），识别事件经 pollVoice
 * 取回（partial 进框里，final 发送）。没配识别服务时入口不进这个面板，走 K19 提示条。
 */
import { ImeSession } from '../model/ImeSession';
import { ImeState } from '../model/ImeState';
import { Recorder } from '../model/Recorder';
import { ImeEngine } from '../model/ImeEngine';

@Component
export struct VoicePanel {
  @State hearing: string = '';
  @State recording: boolean = false;
  @State error: string = '';

  /** 点录音钮：开始 / 停止（停止即发送） */
  private toggle(): void {
    if (this.recording) {
      Recorder.stop();
      ImeEngineRef.voiceFinish();
      this.recording = false;
      return;
    }
    this.error = '';
    Recorder.start((samples: ArrayBuffer): void => {
      ImeEngineRef.voiceFeed(samples);
    }, (kind: string, text: string): void => {
      if (kind === 'partial') {
        this.hearing = text;
      } else if (kind === 'final') {
        this.hearing = '';
        // 识别完整一句：直接上屏
        ImeSession.commitVoiceText(text);
      } else if (kind === 'error') {
        this.error = text;
        this.recording = false;
        Recorder.stop();
        ImeEngineRef.voiceCancel();
      }
    }).then((ok: boolean): void => {
      if (!ok) {
        this.error = '拿不到麦克风（未授权或不支持）';
        return;
      }
      this.recording = true;
      ImeEngineRef.voiceStart(16000);
    });
  }

  /** 撤回：取消识别回键盘 */
  private cancel(): void {
    Recorder.stop();
    ImeEngineRef.voiceCancel();
    this.recording = false;
    ImeSession.backToPrevMode();
  }

  /** 发送：把框里的话上屏（没识别完也发送已听到的） */
  private send(): void {
    if (this.recording) {
      Recorder.stop();
      ImeEngineRef.voiceFinish();
      this.recording = false;
    }
    const text = this.hearing.trim();
    if (text.length > 0) {
      ImeSession.commitVoiceText(text);
    }
    this.hearing = '';
  }

  build() {
    Column() {
      // 中间：识别中的一句话
      Column() {
        Text(this.hearing.length > 0 ? this.hearing : (this.recording ? '在听…' : '点话筒开始说话'))
          .fontSize(17)
          .fontColor(this.hearing.length > 0
            ? $r('app.color.ime_key_text') : $r('app.color.ime_key_sub'))
          .textAlign(TextAlign.Center)
          .width('100%')
          .padding({ left: 16, right: 16 })
        if (this.error.length > 0) {
          Text(this.error)
            .fontSize(12)
            .fontColor($r('app.color.ime_danger'))
            .margin({ top: 6 })
        }
      }
      .width('100%')
      .layoutWeight(1)
      .justifyContent(FlexAlign.Center)

      // 底部：撤回 / 录音钮 / 发送
      Row() {
        Button({ type: ButtonType.Normal, stateEffect: true }) {
          Text('撤回')
            .fontSize(15)
            .fontColor($r('app.color.ime_key_text'))
        }
        .layoutWeight(1)
        .height(46)
        .backgroundColor($r('app.color.ime_key_fn'))
        .borderRadius(12)
        .onClick((): void => {
          this.cancel();
        })

        Button({ type: ButtonType.Circle, stateEffect: true }) {
          SymbolGlyph($r('sys.symbol.mic'))
            .fontSize(24)
            .fontColor([Color.White])
        }
        .width(62)
        .height(62)
        .margin({ left: 12, right: 12 })
        .backgroundColor(this.recording
          ? $r('app.color.ime_danger') : $r('app.color.ime_enter'))
        .onClick((): void => {
          this.toggle();
        })

        Button({ type: ButtonType.Normal, stateEffect: true }) {
          Text('发送')
            .fontSize(15)
            .fontColor($r('app.color.ime_accent_ink'))
        }
        .layoutWeight(1)
        .height(46)
        .backgroundColor($r('app.color.ime_accent'))
        .borderRadius(12)
        .onClick((): void => {
          this.send();
        })
      }
      .width('100%')
      .padding({ left: 12, right: 12, bottom: 12 })
      .alignItems(VerticalAlign.Center)
    }
    .width('100%')
    .height('100%')
    .padding({ top: 10 })
    .backgroundColor($r('app.color.ime_board'))
  }
}

/** ImeEngine 的转发（voiceStart / feed / finish / cancel） */
class ImeEngineRef {
  public static voiceStart(rate: number): void {
    ImeEngine.voiceStart(rate);
  }

  public static voiceFeed(samples: ArrayBuffer): void {
    ImeEngine.voiceFeed(samples);
  }

  public static voiceFinish(): void {
    ImeEngine.voiceFinish();
  }

  public static voiceCancel(): void {
    ImeEngine.voiceCancel();
  }
}
