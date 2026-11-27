/**
 * A6 词库页（harmony-ui.md）：领域词库开关（条数从内核读）→ 导入的词库（列表 + 导入 + 删除）
 * → 通讯录（开关 + 隐私说明）。导入与通讯录只在主应用里可用（输入法扩展受安全模式管控，
 * 拿不到文件选择器与通讯录）；扩展侧经共享沙箱接收（ImeShare），下次唤起生效。
 * 词库列表与导入 / 删除都走内核 `dictionaries` 出口（TSV / Rime / 只有词的表都转 .qj）。
 */
import { fileIo, picker } from '@kit.CoreFileKit';
import { contact } from '@kit.ContactsKit';
import { Context } from '@kit.AbilityKit';
import { ImeEngine } from '../inputmethod/model/ImeEngine';
import { ImePrefs } from '../inputmethod/model/ImePrefs';
import { ImeSession } from '../inputmethod/model/ImeSession';
import { ImeShare } from '../inputmethod/model/ImeShare';
import { DictRequestJson } from '../inputmethod/model/SettingsJson';
import { SetFoot, SetGroup, SetGroupTitle, SetSwitchRow } from './SettingsUI';

/** ContactPicker 选回的联系人（只用 fullName） */
interface PickedContact {
  name?: PickedName;
}

interface PickedName {
  fullName?: string;
}

interface DictEntry {
  id: string;
  name: string;
  license: string;
  entries: number;
}

interface DictPage {
  domains: DictEntry[];
  imported: DictEntry[];
  message: string;
}

@Component
export struct DictSettingsPage {
  /** 是否在主应用里（扩展里隐藏导入与通讯录：受安全模式管控） */
  allowImport: boolean = true;
  @State page: DictPage | null = null;
  @State enabledDomains: string[] = [];
  @State contactsOn: boolean = false;
  @State toast: string = '';
  private context: Context | undefined = undefined;

  aboutToAppear(): void {
    this.context = this.getUIContext().getHostContext() as Context;
    this.enabledDomains = ImePrefs.domains();
    this.contactsOn = ImePrefs.optionFlag('contactsOn', false);
    this.reload();
  }

  /** 词库列表：读扩展的学习目录（共享沙箱没批时扩展目录主应用也读不到，列表为空） */
  private reload(): void {
    const request: DictRequestJson = { op: 'list' };
    const raw = ImeEngine.dictionariesAt(ImeEngine.dataDir, ImeEngine.userDir, request);
    this.page = raw === null ? null : raw as DictPage;
  }

  /** 开 / 关一个领域词库（随 InputOptions 交进引擎） */
  private toggleDomain(id: string, on: boolean): void {
    const list = this.enabledDomains.slice();
    const idx = list.indexOf(id);
    if (on && idx < 0) {
      list.push(id);
    }
    if (!on && idx >= 0) {
      list.splice(idx, 1);
    }
    this.enabledDomains = list;
    ImePrefs.setDomains(list);
    ImeSession.applyOptions();
  }

  /** 导入：文件选择器选 TSV / Rime / .qj → 拷进共享沙箱 incoming/，扩展下次启动导入 */
  private async importDict(): Promise<void> {
    if (this.context === undefined) {
      return;
    }
    const incoming = ImeShare.incomingDir(this.context);
    if (incoming === '') {
      this.toast = '共享沙箱还没批下来（AGC「输入法应用内数据共享」），暂不能从主应用导入';
      return;
    }
    try {
      const view = new picker.DocumentViewPicker(this.context);
      const uris = await view.select({
        maxSelectNumber: 1,
        fileSuffixFilters: ['.tsv', '.yaml', '.qj', '.txt']
      });
      if (uris.length === 0) {
        return;
      }
      const src = uris[0];
      const name = decodeURIComponent(src.substring(src.lastIndexOf('/') + 1));
      const file = await fileIo.open(src, fileIo.OpenMode.READ_ONLY);
      const stat = await fileIo.stat(file.fd);
      if (stat.size > 50 * 1024 * 1024) {
        this.toast = '文件太大（上限 50 MB）';
        await fileIo.close(file);
        return;
      }
      const buf = new ArrayBuffer(stat.size);
      await fileIo.read(file.fd, buf);
      await fileIo.close(file);
      try {
        await fileIo.mkdir(incoming);
      } catch (mkErr) {
        // 已存在就算了
      }
      const dst = `${incoming}/${name}`;
      const out = await fileIo.open(dst,
        fileIo.OpenMode.READ_WRITE | fileIo.OpenMode.CREATE | fileIo.OpenMode.TRUNC);
      await fileIo.write(out.fd, buf);
      await fileIo.close(out);
      this.toast = '已收录，下次唤起输入法时导入';
    } catch (err) {
      this.toast = `导入失败：${String(err)}`;
    }
  }

  /** 删除一个导入词库：请求直接给内核（扩展目录主应用删不掉时提示） */
  private removeDict(id: string): void {
    const request: DictRequestJson = { remove: id };
    const raw = ImeEngine.dictionariesAt(ImeEngine.dataDir, ImeEngine.userDir, request);
    if (raw !== null) {
      this.page = raw as DictPage;
      this.toast = (raw as DictPage).message;
    } else {
      this.toast = '主应用读不到输入法的词库目录（共享沙箱没批），请在输入法里删';
    }
  }

  /** 通讯录：ContactPicker 选人，写进共享沙箱，扩展 inputStart 读进来 */
  private async pickContacts(on: boolean): Promise<void> {
    this.contactsOn = on;
    ImePrefs.setOptionFlag('contactsOn', on);
    if (!on) {
      ImePrefs.setStored('contacts', '[]');
      return;
    }
    if (this.context === undefined || ImeShare.contactsPath(this.context) === '') {
      this.toast = '共享沙箱还没批下来，通讯录暂不可用';
      this.contactsOn = false;
      ImePrefs.setOptionFlag('contactsOn', false);
      return;
    }
    try {
      const result = await contact.selectContacts({
        isMultiSelect: true
      }) as Array<PickedContact>;
      const names: string[] = [];
      for (const item of result) {
        const fullName = item.name?.fullName;
        if (fullName !== undefined && fullName.length > 0) {
          names.push(fullName);
        }
      }
      ImePrefs.setStored('contacts', JSON.stringify(names));
      this.toast = `已选 ${names.length} 位联系人，下次唤起输入法时生效`;
    } catch (err) {
      this.toast = '没选联系人';
      this.contactsOn = false;
      ImePrefs.setOptionFlag('contactsOn', false);
    }
  }

  build() {
    Scroll() {
      Column() {
        SetGroupTitle({ label: '领域词库' })
        SetGroup() {
          ForEach(this.page !== null ? this.page.domains : [], (entry: DictEntry, index: number) => {
            SetSwitchRow({
              title: entry.name,
              desc: `${entry.entries} 条`,
              on: this.enabledDomains.indexOf(entry.id) >= 0,
              index: index,
              total: this.page !== null ? this.page.domains.length : 1,
              onChange: (on: boolean): void => {
                this.toggleDomain(entry.id, on);
              }
            })
          }, (entry: DictEntry) => `d_${entry.id}`)
          if (this.page === null || this.page.domains.length === 0) {
            Text('词库清单要等输入法装配好后才能读到')
              .fontSize(13)
              .fontColor($r('app.color.set_sub'))
              .width('100%')
              .padding(14)
          }
        }
        SetFoot({ label: '关掉的领域词库不出候选，随时再开。' })

        SetGroupTitle({ label: '导入的词库' })
        SetGroup() {
          if (this.page !== null && this.page.imported.length > 0) {
            ForEach(this.page.imported, (entry: DictEntry, index: number) => {
              Column() {
                Row() {
                  Column() {
                    Text(entry.name)
                      .fontSize(16)
                      .fontColor($r('app.color.set_text'))
                    Text(`${entry.entries} 条${entry.license.length > 0 ? ` · ${entry.license}` : ''}`)
                      .fontSize(12)
                      .fontColor($r('app.color.set_sub'))
                      .margin({ top: 3 })
                  }
                  .alignItems(HorizontalAlign.Start)
                  .layoutWeight(1)

                  Text('删除')
                    .fontSize(14)
                    .fontColor($r('app.color.set_fresh'))
                    .padding(8)
                    .onClick((): void => {
                      this.removeDict(entry.id);
                    })
                }
                .width('100%')
                .padding({ left: 14, right: 14, top: 12, bottom: 12 })

                if (index < (this.page as DictPage).imported.length - 1) {
                  Divider().color($r('app.color.set_line')).strokeWidth(0.5)
                    .margin({ left: 14, right: 14 })
                }
              }
              .width('100%')
            }, (entry: DictEntry) => `i_${entry.id}`)
          } else {
            Text('还没有导入词库')
              .fontSize(14)
              .fontColor($r('app.color.set_sub'))
              .width('100%')
              .padding(14)
          }
          if (this.allowImport) {
            Text('导入词库（TSV / Rime / .qj）')
              .fontSize(16)
              .fontColor($r('app.color.set_brand'))
              .width('100%')
              .height(48)
              .padding({ left: 14, right: 14 })
              .onClick((): void => {
                this.importDict();
              })
          }
        }
        if (!this.allowImport) {
          SetFoot({ label: '导入要在主应用里做：输入法扩展受安全模式管控，打不开文件选择器。' })
        }
        if (this.page !== null && this.page.message.length > 0) {
          SetFoot({ label: this.page.message })
        }
        if (this.toast.length > 0) {
          SetFoot({ label: this.toast })
        }

        SetGroupTitle({ label: '通讯录' })
        SetGroup() {
          SetSwitchRow({
            title: '上屏名字后补电话邮箱',
            desc: '选中的联系人名字会进候选',
            on: this.contactsOn,
            index: 0,
            total: 1,
            onChange: (on: boolean): void => {
              this.pickContacts(on);
            }
          })
        }
        SetFoot({ label: '联系人只在本机使用，不上网。选择在主应用里完成；输入法读到几个算几个。' })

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
