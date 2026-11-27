/**
 * 随包数据解包：rawfile/data 里的词库解到沙箱 `filesDir/data`（`.qj` 要 mmap，必须真文件）。
 * M0 只带样例数据（assets/sample 的 TSV 拷贝）；产品数据（dict.qj 等）进包后同名覆盖 TSV 的选择在 Rust 侧（packed_or_tsv）。
 * 文件小（几 KB），每次启动都重解，不做版本比对。
 */
import { fileIo as fs } from '@kit.CoreFileKit';
import { resourceManager } from '@kit.LocalizationKit';

/** 随包数据文件；产品化后换成 .qj 清单，多出的文件在这里列 */
const RAW_DATA_FILES: string[] = ['dict.tsv', 'english.tsv'];

export class DataBootstrap {
  /** 返回随包数据目录；解不了返回空串（内核装配会失败，字母原样上屏） */
  public static unpack(resource: resourceManager.ResourceManager, filesDir: string): string {
    const dataDir = `${filesDir}/data`;
    try {
      if (!fs.accessSync(dataDir)) {
        fs.mkdirSync(dataDir, true);
      }
      for (const name of RAW_DATA_FILES) {
        const content = resource.getRawFileContentSync(`data/${name}`);
        const file = fs.openSync(`${dataDir}/${name}`,
          fs.OpenMode.READ_WRITE | fs.OpenMode.CREATE | fs.OpenMode.TRUNC);
        fs.writeSync(file.fd, content.buffer as ArrayBuffer);
        fs.closeSync(file.fd);
      }
      return dataDir;
    } catch (err) {
      return '';
    }
  }
}
