/**
 * 密钥的存取（M6）：鸿蒙等价于安卓 Keystore 的是 Asset Store Kit（@ohos.security.asset）——
 * 系统级加密存储，应用卸载才会清掉。云端大模型与语音识别的 api_key 只进这里：
 * 设置页写、组配置 JSON 时读，明文只在调引擎出口的瞬间出现在内存 JSON 里，不落盘、不进日志。
 * 读不到（没写过 / 设备不支持）返回 null，引擎按未配置处理。
 */
import { asset } from '@kit.AssetStoreKit';
import { util } from '@kit.ArkTS';

export class SecretStore {
  /** 云端大模型的密钥别名 */
  public static readonly CLOUD_KEY: string = 'qingjian.cloud.api_key';
  /** 语音识别的密钥别名 */
  public static readonly VOICE_KEY: string = 'qingjian.voice.api_key';

  /** AssetMap 的值要 Uint8Array：字符串统一先编码 */
  private static bytes(value: string): Uint8Array {
    return util.TextEncoder.create('utf-8').encodeInto(value);
  }

  /** 写入（存在则覆盖） */
  public static async set(alias: string, value: string): Promise<boolean> {
    try {
      const attr: asset.AssetMap = new Map();
      attr.set(asset.Tag.ALIAS, SecretStore.bytes(alias));
      attr.set(asset.Tag.SECRET, SecretStore.bytes(value));
      try {
        await asset.remove(attr);
      } catch (err) {
        // 没存过也无所谓
      }
      await asset.add(attr);
      return true;
    } catch (err) {
      return false;
    }
  }

  /** 读取；没有返回 null */
  public static async get(alias: string): Promise<string | null> {
    try {
      const query: asset.AssetMap = new Map();
      query.set(asset.Tag.ALIAS, SecretStore.bytes(alias));
      query.set(asset.Tag.RETURN_TYPE, asset.ReturnType.ALL);
      const result = await asset.query(query);
      if (result.length === 0) {
        return null;
      }
      const secret = result[0].get(asset.Tag.SECRET) as Uint8Array;
      if (secret === undefined || secret === null) {
        return null;
      }
      return util.TextDecoder.create('utf-8').decodeToString(secret);
    } catch (err) {
      return null;
    }
  }

  public static async remove(alias: string): Promise<void> {
    try {
      const query: asset.AssetMap = new Map();
      query.set(asset.Tag.ALIAS, SecretStore.bytes(alias));
      await asset.remove(query);
    } catch (err) {
      // 本来就没有
    }
  }
}
