/**
 * 联网服务设置（A2「联网服务」组的两个二级页，M6）：云端大模型（地址 / 模型 / 密钥 /
 * 云联想开关 / 释义兜底开关 / 只在 Wi-Fi 下用 / 测试连接）与语音识别（服务选择 / 密钥 /
 * 资源 ID / 测试）。密钥存 Asset Store Kit（SecretStore），明面配置存 ImePrefs；
 * 保存后 ImeSession.applyCloudVoice() 重新接引擎。都填你自己的服务，不填时完全离线。
 */
import { SecretStore } from '../inputmethod/model/SecretStore';
import { ImePrefs } from '../inputmethod/model/ImePrefs';
import { ImeSession } from '../inputmethod/model/ImeSession';
import { Native } from '../inputmethod/model/Native';
import { CloudCfg, VoiceCfg } from '../inputmethod/model/SettingsJson';
import { SetFoot, SetGroup, SetGroupTitle, SetSwitchRow, SetTextField } from './SettingsUI';

interface TestOutcome {
  ok: boolean;
  message: string;
}

@Component
export struct CloudPage {
  @State baseUrl: string = '';
  @State model: string = '';
  @State hasKey: boolean = false;
  @State predict: boolean = false;
  @State glossFill: boolean = false;
  @State wifiOnly: boolean = false;
  @State busy: boolean = false;
  @State result: string = '';

  aboutToAppear(): void {
    this.baseUrl = ImePrefs.cloudBaseUrl();
    this.model = ImePrefs.cloudModel();
    this.predict = ImePrefs.cloudPredict();
    this.glossFill = ImePrefs.glossFill();
    this.wifiOnly = ImePrefs.cloudWifiOnly();
    SecretStore.get(SecretStore.CLOUD_KEY).then((key: string | null): void => {
      this.hasKey = key !== null && key.length > 0;
    });
  }

  private async save(): Promise<void> {
    ImePrefs.setCloudConfig(this.baseUrl.trim(), this.model.trim(), this.predict, this.glossFill);
    ImePrefs.setCloudWifiOnly(this.wifiOnly);
    await ImeSession.applyCloudVoice();
  }

  /** 测试连接（阻塞的 Rust 请求，垫一层 setTimeout 让「测试中…」先画出来） */
  private test(): void {
    this.busy = true;
    this.result = '';
    setTimeout(async (): Promise<void> => {
      const key = (await SecretStore.get(SecretStore.CLOUD_KEY)) ?? '';
      const cfg: CloudCfg = {
        base_url: this.baseUrl.trim(),
        model: this.model.trim(),
        api_key: key,
        predict: this.predict
      };
      const outcome = Native.cloudTest(cfg) as TestOutcome | null;
      this.busy = false;
      this.result = outcome === null ? '测试失败（内核没装好）' : outcome.message;
    }, 60);
  }

  build() {
    Scroll() {
      Column() {
        SetGroupTitle({ label: '云端大模型（OpenAI 兼容接口）' })
        SetGroup() {
          Column({ space: 10 }) {
            SetTextField({ label: '接口地址', placeholder: 'https://…/v1', text: this.baseUrl })
            SetTextField({ label: '模型', placeholder: '如 deepseek-chat', text: this.model })
            Column({ space: 4 }) {
              Text('API 密钥')
                .fontSize(14)
                .fontColor($r('app.color.set_sub'))
              KeyInputInline({
                onDone: async (key: string): Promise<void> => {
                  if (key.length > 0) {
                    await SecretStore.set(SecretStore.CLOUD_KEY, key);
                    this.hasKey = true;
                    await this.save();
                  }
                }
              })
              Text(this.hasKey ? '已保存（重新输入可替换）' : '未填写')
                .fontSize(12)
                .fontColor($r('app.color.set_sub'))
            }
            .alignItems(HorizontalAlign.Start)
            .width('100%')
          }
          .width('100%')
          .padding({ left: 14, right: 14, top: 12, bottom: 12 })
        }
        SetFoot({ label: '密钥存进系统级加密存储（Asset Store Kit），不落盘、不进日志。' })

        SetGroupTitle({ label: '用这些服务做什么' })
        SetGroup() {
          SetSwitchRow({
            title: '云联想与整句补全',
            desc: '候选里出云端词（带云标），停键后补全整句',
            on: this.predict,
            index: 0,
            total: 3,
            onChange: (on: boolean): void => {
              this.predict = on;
              this.save();
            }
          })
          SetSwitchRow({
            title: '释义兜底',
            desc: '词库里查不到释义时问一次模型（独立开关）',
            on: this.glossFill,
            index: 1,
            total: 3,
            onChange: (on: boolean): void => {
              this.glossFill = on;
              this.save();
            }
          })
          SetSwitchRow({
            title: '只在 Wi-Fi 下使用',
            desc: '蜂窝网络时云端词与补全都按未配置处理',
            on: this.wifiOnly,
            index: 2,
            total: 3,
            onChange: (on: boolean): void => {
              this.wifiOnly = on;
              this.save();
            }
          })
        }

        Button(this.busy ? '测试中…' : '测试连接')
          .width('100%')
          .height(44)
          .margin({ top: 18 })
          .backgroundColor($r('app.color.set_brand'))
          .fontSize(16)
          .enabled(!this.busy)
          .onClick((): void => {
            this.save().then((): void => {
              this.test();
            });
          })
        if (this.result.length > 0) {
          Text(this.result)
            .fontSize(13)
            .fontColor($r('app.color.set_sub'))
            .width('100%')
            .padding({ left: 4, top: 8 })
        }

        SetGroupTitle({ label: '快捷翻译' })
        SetGroup() {
          Text('工具栏的「翻译」把一句话发给上面配的模型，译文浮在工具栏；没有配置时显示提示条。')
            .fontSize(15)
            .fontColor($r('app.color.set_text'))
            .width('100%')
            .padding(14)
        }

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

/** 密钥输入行（密码框 + 保存） */
@Component
export struct KeyInputInline {
  onDone: (key: string) => void = (_key: string): void => {
  };
  @State keyValue: string = '';

  build() {
    Row({ space: 8 }) {
      TextInput({ placeholder: 'sk-…', text: this.keyValue })
        .type(InputType.Password)
        .fontSize(15)
        .layoutWeight(1)
        .height(40)
        .onChange((value: string): void => {
          this.keyValue = value;
        })
      Button('保存')
        .height(40)
        .onClick((): void => {
          this.onDone(this.keyValue.trim());
        })
    }
    .width('100%')
    .margin({ top: 8 })
  }
}

@Component
export struct VoicePage {
  @State provider: string = '';
  @State resourceId: string = '';
  @State hasKey: boolean = false;
  @State busy: boolean = false;
  @State result: string = '';

  aboutToAppear(): void {
    this.provider = ImePrefs.voiceProvider();
    this.resourceId = ImePrefs.voiceResourceId();
    SecretStore.get(SecretStore.VOICE_KEY).then((key: string | null): void => {
      this.hasKey = key !== null && key.length > 0;
    });
  }

  private async save(): Promise<void> {
    ImePrefs.setVoiceConfig(this.provider, this.resourceId.trim());
    await ImeSession.applyCloudVoice();
  }

  private test(): void {
    this.busy = true;
    this.result = '';
    setTimeout(async (): Promise<void> => {
      const key = (await SecretStore.get(SecretStore.VOICE_KEY)) ?? '';
      const cfg: VoiceCfg = {
        provider: this.provider,
        api_key: key,
        resource_id: this.resourceId.trim()
      };
      const outcome = Native.voiceTest(cfg) as TestOutcome | null;
      this.busy = false;
      this.result = outcome === null ? '测试失败（内核没装好）' : outcome.message;
    }, 60);
  }

  build() {
    Scroll() {
      Column() {
        SetGroupTitle({ label: '识别服务' })
        SetGroup() {
          SetSwitchRow({
            title: '火山引擎（豆包流式语音识别）',
            desc: 'WebSocket 直连，录音在键盘里说完即出字',
            on: this.provider === 'volcengine',
            index: 0,
            total: 1,
            onChange: (on: boolean): void => {
              this.provider = on ? 'volcengine' : '';
              this.save();
            }
          })
        }
        SetFoot({ label: '不启用时语音入口显示「未配置」提示条，不影响打字。' })

        SetGroupTitle({ label: '密钥' })
        SetGroup() {
          Column({ space: 10 }) {
            Column({ space: 4 }) {
              Text('API 密钥')
                .fontSize(14)
                .fontColor($r('app.color.set_sub'))
              KeyInputInline({
                onDone: async (key: string): Promise<void> => {
                  if (key.length > 0) {
                    await SecretStore.set(SecretStore.VOICE_KEY, key);
                    this.hasKey = true;
                    await this.save();
                  }
                }
              })
              Text(this.hasKey ? '已保存' : '未填写')
                .fontSize(12)
                .fontColor($r('app.color.set_sub'))
            }
            .alignItems(HorizontalAlign.Start)
            .width('100%')

            Column({ space: 4 }) {
              Text('资源 ID（可选，按小时计费用默认值）')
                .fontSize(14)
                .fontColor($r('app.color.set_sub'))
              TextInput({ placeholder: 'volcengine.bigasr.sauc.duration', text: this.resourceId })
                .fontSize(15)
                .height(40)
                .onChange((value: string): void => {
                  this.resourceId = value;
                  this.save();
                })
            }
            .alignItems(HorizontalAlign.Start)
            .width('100%')
          }
          .width('100%')
          .padding({ left: 14, right: 14, top: 12, bottom: 12 })
        }

        Button(this.busy ? '测试中…' : '测试连接')
          .width('100%')
          .height(44)
          .margin({ top: 18 })
          .backgroundColor($r('app.color.set_brand'))
          .fontSize(16)
          .enabled(!this.busy)
          .onClick((): void => {
            this.save().then((): void => {
              this.test();
            });
          })
        if (this.result.length > 0) {
          Text(this.result)
            .fontSize(13)
            .fontColor($r('app.color.set_sub'))
            .width('100%')
            .padding({ left: 4, top: 8 })
        }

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
