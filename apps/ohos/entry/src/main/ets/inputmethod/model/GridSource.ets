/**
 * 大网格的懒加载数据源：把 string[] 包成 IDataSource 给 LazyForEach 用。
 * 符号 / 表情面板的大分类有一类上千条（数学字母 1022、拉丁字母 706、人物 385），
 * ForEach 会一次把整类格子全建出来——开面板与切分类都卡 UI；
 * LazyForEach 只建滚进视野的格子。换一批条目时整体 set()，框架重建可见格。
 */
export class GridSource implements IDataSource {
  private listeners: DataChangeListener[] = [];
  private items: string[] = [];

  /** 换一批条目（整体替换并通知重建可见格） */
  public set(items: string[]): void {
    this.items = items;
    for (const l of this.listeners) {
      l.onDataReloaded();
    }
  }

  public totalCount(): number {
    return this.items.length;
  }

  public getData(index: number): string {
    return this.items[index] ?? '';
  }

  public registerDataChangeListener(listener: DataChangeListener): void {
    this.listeners.push(listener);
  }

  public unregisterDataChangeListener(listener: DataChangeListener): void {
    const i = this.listeners.indexOf(listener);
    if (i >= 0) {
      this.listeners.splice(i, 1);
    }
  }
}
