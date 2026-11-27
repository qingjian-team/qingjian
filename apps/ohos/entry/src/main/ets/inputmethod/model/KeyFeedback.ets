/**
 * 按键声音与振动（参考简单输入法 inputMethod-ohos 的 SoundPool 方案）：
 * 两个短音效随包放 rawfile，进来时建一个 SoundPool 复用；按下键时播一下、按设定震一下。
 * 基础体验模式下系统禁用扬声器与振动，调用会失败，这里静默降级（只读一次，不反复报错）。
 */
import { Context } from '@kit.AbilityKit';
import { media } from '@kit.MediaKit';
import { audio } from '@kit.AudioKit';
import { vibrator } from '@kit.SensorServiceKit';
import { ImeState } from './ImeState';
import { ImePrefs } from './ImePrefs';
import { PanelController } from './PanelController';

/** 与其他应用同时出声：短音效走通知流即可，不需要抢音频焦点 */
const RENDERER_INFO: audio.AudioRendererInfo = {
  usage: audio.StreamUsage.STREAM_USAGE_NOTIFICATION,
  rendererFlags: 0
};

export class KeyFeedback {
  private static pool: Promise<media.SoundPool> | null = null;
  /** 0 = 敲键，1 = 删除；按 load 完成顺序下标 */
  private static soundIds: number[] = [];
  private static playing: number = 0;
  private static soundOff: boolean = false;
  private static vibOff: boolean = false;
  private static context: Context | null = null;

  /** 输入法扩展 onCreate 调一次；没有权限 / 不支持时直接降级 */
  public static init(context: Context): void {
    KeyFeedback.context = context;
    if (!canIUse('SystemCapability.Multimedia.Media.SoundPool')) {
      KeyFeedback.soundOff = true;
      return;
    }
    try {
      const pool = media.createSoundPool(2, RENDERER_INFO);
      KeyFeedback.pool = pool;
      void pool.then((sp: media.SoundPool): void => {
        sp.on('playFinished', (): void => {
          KeyFeedback.playing = Math.max(0, KeyFeedback.playing - 1);
        });
      }).catch((): void => {
        KeyFeedback.soundOff = true;
      });
      // 顺序 load：下标 0 是敲键音，1 是删除音
      void KeyFeedback.load('key_tap.wav')
        .then((): Promise<void> => KeyFeedback.load('key_delete.wav'))
        .catch((): void => {
          // 音效加载失败只影响声音，振动照常
        });
    } catch (error) {
      KeyFeedback.soundOff = true;
    }
  }

  private static async load(file: string): Promise<void> {
    const ctx = KeyFeedback.context;
    const pool = KeyFeedback.pool;
    if (ctx === null || pool === null) {
      return;
    }
    const raw = await ctx.resourceManager.getRawFd(file);
    const sp = await pool;
    const id = await sp.load(raw.fd, raw.offset, raw.length);
    KeyFeedback.soundIds.push(id);
  }

  /** KeyCap 按下时调用；开关与安全模式在这里统一判断 */
  public static tap(isDelete: boolean): void {
    const sound = AppStorage.get<boolean>(ImeState.KEY_CLICK_SOUND) ?? true;
    const vibrate = AppStorage.get<boolean>(ImeState.KEY_SOUND) ?? true;
    if ((!sound && !vibrate) || !PanelController.fullAccess()) {
      return;
    }
    if (vibrate) {
      KeyFeedback.vibrate();
    }
    if (sound) {
      KeyFeedback.playSound(isDelete);
    }
  }

  /** 震动档位：关 / 轻 / 中，对应 KeyboardSettings 的三段 */
  private static vibrate(): void {
    if (KeyFeedback.vibOff) {
      return;
    }
    const level = ImePrefs.getNumberPub('keyVibrateLevel', 2);
    if (level <= 0) {
      return;
    }
    const duration = level === 1 ? 12 : (level >= 3 ? 40 : 26);
    try {
      void vibrator.startVibration({ type: 'time', duration: duration },
        { id: 0, usage: 'touch' }).catch((): void => {
          KeyFeedback.vibOff = true;
        });
    } catch (error) {
      KeyFeedback.vibOff = true;
    }
  }

  private static playSound(isDelete: boolean): void {
    if (KeyFeedback.soundOff || KeyFeedback.playing >= 2) {
      return;
    }
    const pool = KeyFeedback.pool;
    const id = KeyFeedback.soundIds[isDelete ? 1 : 0];
    if (pool === null || id === undefined) {
      return;
    }
    KeyFeedback.playing++;
    void pool.then((sp: media.SoundPool): Promise<number> => {
      return sp.play(id, { leftVolume: 0.55, rightVolume: 0.55 });
    }).catch((): void => {
      KeyFeedback.playing = Math.max(0, KeyFeedback.playing - 1);
      KeyFeedback.soundOff = true;
    });
    // playFinished 偶尔丢失，兜底复位计数，否则连打几下之后再也不响
    setTimeout((): void => {
      KeyFeedback.playing = Math.max(0, KeyFeedback.playing - 1);
    }, 400);
  }
}
