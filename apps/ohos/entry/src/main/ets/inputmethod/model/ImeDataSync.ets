/**
 * 主应用 → 输入法扩展的数据同步（M5）：主应用把要导入的词库拷进共享沙箱的 incoming/，
 * 扩展启动时在这里逐个调内核 `dictionaries` 出口导入（转 .qj 进扩展的 user/dicts/），
 * 导完把文件删掉；结果写进 manifest.json 给主应用看。通讯录同理：读 contacts.json
 * 交给引擎（名字进候选）。
 */
import { fileIo } from '@kit.CoreFileKit';
import { Context } from '@kit.AbilityKit';
import { util } from '@kit.ArkTS';
import { ImeEngine } from './ImeEngine';
import { ImeShare } from './ImeShare';
import { ContactJson, DictRequestJson, ManifestJson } from './SettingsJson';

export class ImeDataSync {
  /** onCreate 里调一次：导入 incoming/ 的词库、读通讯录 */
  public static sync(context: Context): void {
    ImeDataSync.importIncoming(context);
    ImeDataSync.loadContacts(context);
  }

  /** 逐个导入主应用放进来的词库文件 */
  private static importIncoming(context: Context): void {
    const incoming = ImeShare.incomingDir(context);
    if (incoming === '') {
      return;
    }
    let names: string[] = [];
    try {
      names = fileIo.listFileSync(incoming).filter((name: string): boolean =>
        !name.startsWith('.'));
    } catch (err) {
      return; // 目录还不存在：主应用还没导入过
    }
    for (const name of names) {
      const path = `${incoming}/${name}`;
      try {
        const request: DictRequestJson = { import: path };
        const raw = ImeEngine.dictionariesAt(ImeEngine.dataDir, ImeEngine.userDir, request);
        // 导完删源文件（成败都删，避免反复重导；结果在内核日志里）
        fileIo.unlinkSync(path);
        if (raw !== null) {
          ImeDataSync.note(context, `已导入 ${name}`);
        } else {
          ImeDataSync.note(context, `${name} 导入失败`);
        }
      } catch (err) {
        ImeDataSync.note(context, `${name} 导入失败`);
      }
    }
  }

  /** 读主应用选的联系人名字，交进引擎（读不到就算了，读到几个算几个） */
  private static loadContacts(context: Context): void {
    const path = ImeShare.contactsPath(context);
    if (path === '') {
      return;
    }
    try {
      const stat = fileIo.statSync(path);
      if (stat.size <= 0) {
        return;
      }
      const file = fileIo.openSync(path, fileIo.OpenMode.READ_ONLY);
      const buf = new ArrayBuffer(stat.size);
      fileIo.readSync(file.fd, buf);
      fileIo.closeSync(file);
      const text = util.TextDecoder.create('utf-8').decodeToString(new Uint8Array(buf));
      const names = JSON.parse(text) as string[];
      if (Array.isArray(names) && names.length > 0) {
        const contacts: ContactJson[] = [];
        for (const name of names) {
          contacts.push({ name: name, details: [] });
        }
        ImeEngine.setContacts(contacts, true);
      }
    } catch (err) {
      // 通讯录文件坏了就跳过
    }
  }

  /** 写一行结果进 manifest.json（主应用词库页下次进来能看到） */
  private static note(context: Context, message: string): void {
    const path = ImeShare.manifestPath(context);
    if (path === '') {
      return;
    }
    try {
      const manifest: ManifestJson = { last_message: message, time: Date.now() };
      const file = fileIo.openSync(path,
        fileIo.OpenMode.READ_WRITE | fileIo.OpenMode.CREATE | fileIo.OpenMode.TRUNC);
      fileIo.writeSync(file.fd, JSON.stringify(manifest));
      fileIo.closeSync(file);
    } catch (err) {
      // 写不进就算了
    }
  }
}
