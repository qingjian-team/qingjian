/**
 * 主应用与输入法扩展之间经共享沙箱（dataGroupIds）传数据（M5）：
 * 词库导入（主应用选文件拷进 incoming/，扩展下次启动导入）、通讯录（主应用选人写
 * contacts.json，扩展 inputStart 读进来）。共享沙箱没批下来（getGroupDir 拒绝）时
 * 一切降级：导入与通讯录在设置页提示不可用，输入法照常用。
 *
 * `getGroupDir` 是异步接口，而各处都要同步拿路径：进程里在 onCreate 先 initAsync 探测一次，
 * 之后 `groupDir()` 读缓存；没探测或探测失败都是 ''（按没共享沙箱处理）。
 */
import { Context } from '@kit.AbilityKit';

/** 与 module.json5 的 dataGroupIds 一致 */
const DATA_GROUP_ID = 'qingjian_shared';

export class ImeShare {
  private static dir: string = '';

  /** onCreate 里调一次（异步探测共享沙箱） */
  public static async init(context: Context): Promise<void> {
    try {
      const dir = await context.getGroupDir(DATA_GROUP_ID);
      ImeShare.dir = dir === undefined || dir === null ? '' : dir;
    } catch (err) {
      ImeShare.dir = '';
    }
  }

  /** 共享沙箱目录；没批下来（或还没探测）是 '' */
  public static groupDir(context?: Context): string {
    return ImeShare.dir;
  }

  /** 待导入词库的暂存目录（主应用写，扩展读） */
  public static incomingDir(context?: Context): string {
    const dir = ImeShare.dir;
    return dir === '' ? '' : `${dir}/incoming`;
  }

  /** 导入请求清单（主应用写请求，扩展写结果） */
  public static manifestPath(context?: Context): string {
    const dir = ImeShare.dir;
    return dir === '' ? '' : `${dir}/manifest.json`;
  }

  /** 通讯录文件（主应用写，扩展读） */
  public static contactsPath(context?: Context): string {
    const dir = ImeShare.dir;
    return dir === '' ? '' : `${dir}/contacts.json`;
  }
}
