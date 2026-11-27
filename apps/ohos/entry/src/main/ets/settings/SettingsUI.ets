/**
 * 设置应用的通用部件（素笺视觉，harmony-ui.md「设置应用」）：
 * 二级页顶栏（返回 + 居中标题）、分组卡片、行、开关行、分段控件、chip。
 * 键盘面板里的设置页（SettingsPanel）与应用设置页共用这一套。
 */

/** 分组卡片：圆角 12 白卡，内容自定 */
@Builder
function emptyGroupContent() {
  Column()
}

@Component
export struct SetGroup {
  @BuilderParam content: () => void = emptyGroupContent;

  build() {
    Column() {
      this.content()
    }
    .width('100%')
    .backgroundColor($r('app.color.set_card'))
    .borderRadius(12)
  }
}

/** 分组标题 */
@Component
export struct SetGroupTitle {
  label: string = '';

  build() {
    Text(this.label)
      .fontSize(13)
      .fontColor($r('app.color.set_sub'))
      .width('100%')
      .padding({ left: 4, top: 18, bottom: 8 })
  }
}

/** 说明脚注 */
@Component
export struct SetFoot {
  label: string = '';

  build() {
    Text(this.label)
      .fontSize(13)
      .fontColor($r('app.color.set_sub'))
      .width('100%')
      .padding({ left: 4, top: 8 })
  }
}

/** 普通行：标题 + 当前值 + ›，整行可点 */
@Component
export struct SetRow {
  title: string = '';
  value: string = '';
  /** 危险色标题（清空学习数据） */
  danger: boolean = false;
  onPick: () => void = (): void => {
  };

  build() {
    Row() {
      Text(this.title)
        .fontSize(16)
        .fontColor(this.danger ? $r('app.color.set_fresh') : $r('app.color.set_text'))
      Blank()
      if (this.value.length > 0) {
        Text(this.value)
          .fontSize(15)
          .fontColor($r('app.color.set_sub'))
      }
      Text('›')
        .fontSize(18)
        .fontColor($r('app.color.set_faint'))
        .margin({ left: 6 })
    }
    .width('100%')
    .height(48)
    .padding({ left: 14, right: 14 })
    .onClick((): void => {
      this.onPick();
    })
  }
}

/** 带分隔线的行（放进 SetGroup 里按 index / total 画底线） */
@Component
export struct SetRowDivided {
  title: string = '';
  value: string = '';
  index: number = 0;
  total: number = 1;
  danger: boolean = false;
  onPick: () => void = (): void => {
  };

  build() {
    Column() {
      SetRow({
        title: this.title, value: this.value, danger: this.danger,
        onPick: this.onPick
      })
      if (this.index < this.total - 1) {
        Divider().color($r('app.color.set_line')).strokeWidth(0.5).margin({ left: 14, right: 14 })
      }
    }
    .width('100%')
  }
}

/** 开关行：标题 + 说明 + Toggle，开关直接绑 ImePrefs */
@Component
export struct SetSwitchRow {
  title: string = '';
  desc: string = '';
  @Prop on: boolean = false;
  index: number = 0;
  total: number = 1;
  onChange: (on: boolean) => void = (_on: boolean): void => {
  };

  build() {
    Column() {
      Row({ space: 10 }) {
        Column() {
          Text(this.title)
            .fontSize(16)
            .fontColor($r('app.color.set_text'))
          if (this.desc.length > 0) {
            Text(this.desc)
              .fontSize(12)
              .fontColor($r('app.color.set_sub'))
              .margin({ top: 3 })
          }
        }
        .alignItems(HorizontalAlign.Start)
        .layoutWeight(1)

        Toggle({ type: ToggleType.Switch, isOn: this.on })
          .selectedColor($r('app.color.set_brand'))
          .switchPointColor(Color.White)
          .onChange((isOn: boolean): void => {
            if (isOn !== this.on) {
              this.onChange(isOn);
            }
          })
      }
      .width('100%')
      .padding({ left: 14, right: 14, top: 10, bottom: 10 })
      .alignItems(VerticalAlign.Center)

      if (this.index < this.total - 1) {
        Divider().color($r('app.color.set_line')).strokeWidth(0.5).margin({ left: 14, right: 14 })
      }
    }
    .width('100%')
  }
}

/** 分段控件：底 fill 圆角 9，选中白底圆角 7 */
@Component
export struct SetSegment {
  options: string[] = [];
  @Prop selected: number = 0;
  onPick: (index: number) => void = (_index: number): void => {
  };

  build() {
    Row({ space: 3 }) {
      ForEach(this.options, (label: string, index: number) => {
        Text(label)
          .fontSize(14)
          .fontColor(index === this.selected ? $r('app.color.set_text') : $r('app.color.set_sub'))
          .textAlign(TextAlign.Center)
          .layoutWeight(1)
          .height(32)
          .borderRadius(7)
          .backgroundColor(index === this.selected
            ? $r('app.color.set_card') : Color.Transparent)
          .onClick((): void => {
            this.onPick(index);
          })
      }, (label: string, index: number) => `seg_${index}_${label}`)
    }
    .width('100%')
    .padding(3)
    .backgroundColor($r('app.color.set_fill'))
    .borderRadius(9)
  }
}

/** chip：选中品牌描边 + 浅底 */
@Component
export struct SetChip {
  label: string = '';
  @Prop selected: boolean = false;
  onPick: () => void = (): void => {
  };

  build() {
    Text(this.label)
      .fontSize(14)
      .fontColor(this.selected ? $r('app.color.set_brand') : $r('app.color.set_text'))
      .padding({ left: 14, right: 14, top: 8, bottom: 8 })
      .borderRadius(10)
      .border({
        width: this.selected ? 1.5 : 1,
        color: this.selected ? $r('app.color.set_brand') : $r('app.color.set_line')
      })
      .backgroundColor(this.selected ? $r('app.color.set_brand_soft') : Color.Transparent)
      .onClick((): void => {
        this.onPick();
      })
  }
}

/** 文本输入行：标题在上，输入框在下 */
@Component
export struct SetTextField {
  label: string = '';
  placeholder: string = '';
  @Prop text: string = '';
  onChange: (value: string) => void = (_value: string): void => {
  };

  build() {
    Column({ space: 4 }) {
      Text(this.label)
        .fontSize(14)
        .fontColor($r('app.color.set_sub'))
      TextInput({ placeholder: this.placeholder, text: this.text })
        .fontSize(15)
        .fontColor($r('app.color.set_text'))
        .backgroundColor($r('app.color.set_fill'))
        .borderRadius(8)
        .height(40)
        .width('100%')
        .onChange((value: string): void => {
          this.text = value;
          this.onChange(value);
        })
    }
    .alignItems(HorizontalAlign.Start)
    .width('100%')
  }
}

/** 二级页顶栏：返回箭头 + 居中标题 */
@Component
export struct SetHeader {
  title: string = '';
  onBack: () => void = (): void => {
  };

  build() {
    Row() {
      Button({ type: ButtonType.Normal, stateEffect: true }) {
        Text('‹')
          .fontSize(24)
          .fontColor($r('app.color.set_text'))
      }
      .backgroundColor(Color.Transparent)
      .width(40)
      .height(40)
      .onClick((): void => {
        this.onBack();
      })
      Text(this.title)
        .fontSize(17)
        .fontWeight(FontWeight.Bold)
        .fontColor($r('app.color.set_text'))
        .textAlign(TextAlign.Center)
        .layoutWeight(1)
      Column().width(40)
    }
    .width('100%')
    .height(48)
    .padding({ left: 8, right: 8 })
    .alignItems(VerticalAlign.Center)
  }
}
