/**
 * 随包数据解包：rawfile/data 里的词库解到沙箱 `filesDir/data`（`.qj` 要 mmap，必须真文件）。
 * 打包脚本 `apps/ohos/scripts/stage-data.py` 把产品 .qj（或样例 TSV）拷进 rawfile 并写 manifest.json（文件名 → 字节数）。
 * 产品数据上百 MB，不能每次启动都重解：比对沙箱里的 manifest，一致就跳过，变了才清空重解。
 */
import { fileIo as fs } from '@kit.CoreFileKit';
import { resourceManager } from '@kit.LocalizationKit';
import { util } from '@kit.ArkTS';

/** manifest.json 在随包数据里的位置 */
const MANIFEST = 'manifest.json';
/** 老包没有 manifest 时的兜底清单（M0 样例） */
const LEGACY_FILES: string[] = ['dict.tsv', 'english.tsv'];

type Manifest = Record<string, number>;

export class DataBootstrap {
  /** 返回随包数据目录；解不了返回空串（内核装配会失败，字母原样上屏） */
  public static unpack(resource: resourceManager.ResourceManager, filesDir: string): string {
    const dataDir = `${filesDir}/data`;
    try {
      if (!fs.accessSync(dataDir)) {
        fs.mkdirSync(dataDir, true);
      }
      const expected = DataBootstrap.readRawManifest(resource);
      if (expected === null) {
        for (const name of LEGACY_FILES) {
          DataBootstrap.unpackFile(resource, `data/${name}`, `${dataDir}/${name}`);
        }
        return dataDir;
      }
      if (!DataBootstrap.matches(expected, DataBootstrap.readDiskManifest(dataDir))) {
        DataBootstrap.clear(dataDir);
        for (const name of Object.keys(expected)) {
          DataBootstrap.unpackFile(resource, `data/${name}`, `${dataDir}/${name}`);
        }
        DataBootstrap.writeText(`${dataDir}/${MANIFEST}`, JSON.stringify(expected));
      }
      return dataDir;
    } catch (err) {
      return '';
    }
  }

  /** 随包 manifest.json；读不出（老包没写）返回 null */
  private static readRawManifest(resource: resourceManager.ResourceManager): Manifest | null {
    try {
      const content = resource.getRawFileContentSync(`data/${MANIFEST}`);
      return JSON.parse(DataBootstrap.decode(content)) as Manifest;
    } catch (err) {
      return null;
    }
  }

  private static readDiskManifest(dataDir: string): Manifest | null {
    try {
      const file = fs.openSync(`${dataDir}/${MANIFEST}`, fs.OpenMode.READ_ONLY);
      const stat = fs.statSync(file.fd);
      const buf = new ArrayBuffer(stat.size);
      fs.readSync(file.fd, buf);
      fs.closeSync(file.fd);
      return JSON.parse(DataBootstrap.decode(new Uint8Array(buf))) as Manifest;
    } catch (err) {
      return null;
    }
  }

  /** 文件名与字节数都一致才算同一个版本 */
  private static matches(expected: Manifest, current: Manifest | null): boolean {
    if (current === null) {
      return false;
    }
    const names = Object.keys(expected);
    if (names.length !== Object.keys(current).length) {
      return false;
    }
    return names.every((name) => current[name] === expected[name]);
  }

  /** 清掉沙箱数据目录里的旧内容（产品 ↔ 样例来回切时，残留的 .qj 会压过同名 TSV） */
  private static clear(dir: string): void {
    const names: string[] = fs.listFileSync(dir);
    for (const name of names) {
      const path = `${dir}/${name}`;
      if (fs.statSync(path).isDirectory()) {
        DataBootstrap.clear(path);
        fs.rmdirSync(path);
      } else {
        fs.unlinkSync(path);
      }
    }
  }

  private static unpackFile(resource: resourceManager.ResourceManager, rawPath: string, targetPath: string): void {
    const content = resource.getRawFileContentSync(rawPath);
    const parent = targetPath.substring(0, targetPath.lastIndexOf('/'));
    if (!fs.accessSync(parent)) {
      fs.mkdirSync(parent, true);
    }
    // 内容一般正好包住整个 buffer，直接用；包不住（byteOffset ≠ 0）才拷一份
    const data = (content.byteOffset === 0 && content.byteLength === content.buffer.byteLength)
      ? content.buffer as ArrayBuffer
      : content.buffer.slice(content.byteOffset, content.byteOffset + content.byteLength) as ArrayBuffer;
    const file = fs.openSync(targetPath, fs.OpenMode.READ_WRITE | fs.OpenMode.CREATE | fs.OpenMode.TRUNC);
    fs.writeSync(file.fd, data);
    fs.closeSync(file.fd);
  }

  private static writeText(path: string, text: string): void {
    const file = fs.openSync(path, fs.OpenMode.READ_WRITE | fs.OpenMode.CREATE | fs.OpenMode.TRUNC);
    fs.writeSync(file.fd, text);
    fs.closeSync(file.fd);
  }

  /** Uint8Array 转字符串（manifest 是 JSON） */
  private static decode(bytes: Uint8Array): string {
    return util.TextDecoder.create('utf-8').decodeToString(bytes);
  }
}
