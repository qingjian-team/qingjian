/**
 * 设备形态：区分开源鸿蒙（OpenHarmony）与商业版 HarmonyOS。
 * 商业版系统的 osFullName 是「HarmonyOS x.x」；开源鸿蒙是「OpenHarmony x.x.x」。
 * 只在启动早期判一次，缓存复用。
 */
import { deviceInfo } from '@kit.BasicServicesKit';

export class DeviceKind {
  private static cached: boolean | null = null;

  /** 当前设备是不是开源鸿蒙；取不到系统信息时按商业版处理 */
  public static isOhos(): boolean {
    if (DeviceKind.cached === null) {
      try {
        DeviceKind.cached = deviceInfo.osFullName.startsWith('OpenHarmony');
      } catch (err) {
        DeviceKind.cached = false;
      }
    }
    return DeviceKind.cached;
  }
}
