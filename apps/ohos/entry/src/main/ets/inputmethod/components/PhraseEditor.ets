/**
 * 添加常用语（原型 K12）：顶栏 收起 / 标题 / 完成，文本域（0/500）+ 输入码一行。
 * 完成写进常用语列表并回到「常用语」页。
 */
import { ImeSession } from '../model/ImeSession';
import { ImeState } from '../model/ImeState';
import { PanelHead } from './PanelHead';

const PHRASE_MAX: number = 500;

@Component
export struct PhraseEditor {
  @StorageLink(ImeState.PHRASE_DRAFT) draft: string = '';
  @StorageLink(ImeState.PHRASE_CODE) code: string = '';
  @StorageProp(ImeState.PAL_KEY) palKey: string = '#FFFFFF';
  @StorageProp(ImeState.PAL_BRAND) palBrand: string = '#6E9237';
  @StorageProp(ImeState.PAL_TEXT) palText: string = '#272727';
  @StorageProp(ImeState.PAL_GLOSS) palGloss: string = '#595959';

  private onlyLetters(text: string): string {
    let out = '';
    for (let i = 0; i < text.length; i++) {
      const c = text.charAt(i).toLowerCase();
      if (c >= 'a' && c <= 'z') {
        out += c;
      }
    }
    return out;
  }

  build() {
    Column() {
      PanelHead({
        title: '添加常用语',
        showBack: false,
        leadFold: true,
        actionText: '完成',
        onBack: (): void => {
          ImeSession.backToPrevMode();
        },
        onAction: (): void => {
          ImeSession.addPhrase(this.draft, this.code);
          AppStorage.setOrCreate(ImeState.CLIP_TAB, 1);
          ImeSession.setMode(ImeState.MODE_CLIPBOARD);
        }
      })

      // 文本域
      Column() {
        TextArea({ text: this.draft, placeholder: '输入要保存的文字' })
          .placeholderColor(this.palGloss)
          .fontSize(16)
          .fontColor(this.palText)
          .backgroundColor(Color.Transparent)
          .width('100%')
          .height(104)
          .maxLength(PHRASE_MAX)
          .onChange((value: string): void => {
            this.draft = value;
          })
        Text(`${this.draft.length}/${PHRASE_MAX}`)
          .fontSize(12)
          .fontColor(this.palGloss)
          .width('100%')
          .textAlign(TextAlign.End)
      }
      .width('100%')
      .padding({ left: 14, right: 14, top: 10, bottom: 8 })
      .margin({ left: 6, right: 6, top: 5 })
      .backgroundColor(this.palKey)
      .borderRadius(10)

      // 输入码
      Row({ space: 8 }) {
        Text('输入码')
          .fontSize(13)
          .fontColor(this.palText)
        TextInput({ text: this.code, placeholder: '只收字母' })
          .placeholderColor(this.palGloss)
          .fontSize(13)
          .fontColor(this.palText)
          .backgroundColor(Color.Transparent)
          .layoutWeight(1)
          .maxLength(24)
          .onChange((value: string): void => {
            const letters = this.onlyLetters(value);
            if (letters !== value) {
              this.code = letters;
            } else {
              this.code = value;
            }
          })
          .onSubmit((): void => {
            this.code = this.onlyLetters(this.code);
          })
        Button({ type: ButtonType.Normal, stateEffect: true }) {
          Text('添加')
            .fontSize(13)
            .fontColor(this.palBrand)
        }
        .backgroundColor(Color.Transparent)
        .padding({ left: 8, right: 8, top: 4, bottom: 4 })
        .borderRadius(6)
        .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
          .onClick((): void => {
            ImeSession.addPhrase(this.draft, this.code);
            AppStorage.setOrCreate(ImeState.CLIP_TAB, 1);
            ImeSession.setMode(ImeState.MODE_CLIPBOARD);
          })
      }
      .width('100%')
      .height(44)
      .padding({ left: 14, right: 14 })
      .margin({ left: 6, right: 6, top: 8 })
      .backgroundColor(this.palKey)
      .borderRadius(10)
      .alignItems(VerticalAlign.Center)

      Column().layoutWeight(1)
    }
    .width('100%')
    .height('100%')
    .padding({ bottom: 8 })
  }
}
