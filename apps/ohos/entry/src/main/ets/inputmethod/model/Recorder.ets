/**
 * 录音（M6 语音输入）：AudioCapturer 单声道 16 kHz 16 位 PCM，录音块经 voiceFeed 交给
 * Rust 侧的识别方（VolcengineTranscriber 自己管理 WebSocket），识别事件经 pollVoice 取回。
 * 权限：ohos.permission.MICROPHONE（module.json5）；没授权时 start 返回 false，入口按未配置提示。
 */
import { audio } from '@kit.AudioKit';
import { ImeEngine } from './ImeEngine';

export class Recorder {
  private capturer: audio.AudioCapturer | undefined = undefined;
  /** 识别事件轮询器 */
  private pollTimer: number = -1;
  /** 录音块转发 */
  private onSamples: ((samples: ArrayBuffer) => void) | undefined = undefined;
  public static recording: boolean = false;

  /**
   * 开始录音：请求授权（第一次会弹窗）→ 建 capturer → start → 读流转发。
   * `onSamples` 收单声道 16 位 PCM；`onEvent` 收 {kind, text}（partial / final / error）。
   * 返回 false 是没授权或设备不支持。
   */
  public static async start(onSamples: (samples: ArrayBuffer) => void,
    onEvent: (kind: string, text: string) => void): Promise<boolean> {
    if (Recorder.recording) {
      return true;
    }
    const inst = new Recorder();
    const ok = await inst.begin(onSamples);
    if (!ok) {
      return false;
    }
    Recorder.recording = true;
    inst.pollTimer = setInterval((): void => {
      const event = ImeEngine.pollVoice();
      if (event !== null) {
        const voice = event as Record<string, string>;
        onEvent(voice['kind'] ?? '', voice['text'] ?? '');
      }
    }, 200);
    // 存实例让 stop 能拿到
    Recorder.current = inst;
    return true;
  }

  private async begin(onSamples: (samples: ArrayBuffer) => void): Promise<boolean> {
    try {
      this.onSamples = onSamples;
      const streamInfo: audio.AudioStreamInfo = {
        samplingRate: audio.AudioSamplingRate.SAMPLE_RATE_16000,
        channels: audio.AudioChannel.CHANNEL_1,
        sampleFormat: audio.AudioSampleFormat.SAMPLE_FORMAT_S16LE,
        encodingType: audio.AudioEncodingType.ENCODING_TYPE_RAW
      };
      const capturerInfo: audio.AudioCapturerInfo = {
        source: audio.SourceType.SOURCE_TYPE_MIC,
        capturerFlags: 0
      };
      const options: audio.AudioCapturerOptions = {
        streamInfo: streamInfo,
        capturerInfo: capturerInfo
      };
      this.capturer = await audio.createAudioCapturer(options);
      await this.capturer.start();
      const read = (): void => {
        if (this.capturer === undefined) {
          return;
        }
        this.capturer.read(4096, true).then((data: ArrayBuffer): void => {
          if (data.byteLength > 0 && this.onSamples !== undefined) {
            this.onSamples(data);
          }
          if (Recorder.recording) {
            setTimeout(read, 10);
          }
        }).catch((): void => {
          if (Recorder.recording) {
            setTimeout(read, 50);
          }
        });
      };
      read();
      return true;
    } catch (err) {
      this.capturer = undefined;
      return false;
    }
  }

  /** 停止录音（识别收尾，引擎给最终结果） */
  public static stop(): void {
    const inst = Recorder.current;
    Recorder.recording = false;
    if (inst !== undefined) {
      if (inst.pollTimer >= 0) {
        clearInterval(inst.pollTimer);
        inst.pollTimer = -1;
      }
      inst.shutdown();
      Recorder.current = undefined;
    }
  }

  private shutdown(): void {
    const capturer = this.capturer;
    this.capturer = undefined;
    if (capturer !== undefined) {
      capturer.stop().catch((): void => {
      });
      capturer.release().catch((): void => {
      });
    }
  }

  private static current: Recorder | undefined = undefined;
}
