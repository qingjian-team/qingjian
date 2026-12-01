/**
 * A12 手写页（docs/design/harmony-handwriting.md）：输入组（田字参考格）+
 * 手写模型组。模型 ochwpro 随应用打包（约 3.3 MB），本机识别不联网，
 * 所以这一页没有下载 / 删除交互——随包分发是规划时定下的（原案的按需下载流程不要了）。
 */
import { ImePrefs } from '../inputmethod/model/ImePrefs';
import { SetFoot, SetGroup, SetGroupTitle, SetSwitchRow } from './SettingsUI';

@Component
export struct HandwritingSettingsPage {
  @State grid: boolean = true;

  aboutToAppear(): void {
    this.grid = ImePrefs.handwriteGrid();
  }

  build() {
    Scroll() {
      Column() {
        SetGroupTitle({ label: '输入' })
        SetGroup() {
          SetSwitchRow({
            title: '田字参考格',
            desc: '书写区里的辅助线，只帮着摆形，不影响识别',
            on: this.grid,
            onChange: (on: boolean): void => {
              this.grid = on;
              ImePrefs.setHandwriteGrid(on);
            }
          })
        }
        SetFoot({ label: '关掉后书写区是空白卡。' })

        SetGroupTitle({ label: '手写模型' })
        SetGroup() {
          Column() {
            Row() {
              Text('ochwpro（StrokeTransformer）')
                .fontSize(16)
                .fontColor($r('app.color.set_text'))
              Blank()
              Text('已随应用安装')
                .fontSize(14)
                .fontColor($r('app.color.set_brand'))
            }
            .width('100%')

            Row() {
              Text('7356 类汉字 · 3.3 MB · 识别在本机完成，不联网')
                .fontSize(13)
                .fontColor($r('app.color.set_sub'))
            }
            .width('100%')
            .margin({ top: 6 })
          }
          .width('100%')
          .padding({ left: 14, right: 14, top: 12, bottom: 12 })
        }
        SetFoot({ label: '训练数据 CASIA-OLHWDB；入口在工具栏定制、功能面板与输入方式。' })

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
