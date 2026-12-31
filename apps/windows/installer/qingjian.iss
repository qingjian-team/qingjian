; 青简 Windows 输入法安装脚本（Inno Setup）。
;
; 装到 Program Files\Qingjian（64 位），把 TSF DLL（64 位与 32 位各一份，见 README「安装布局」）、Server、设置程序与随包数据装在一起，
; 然后：① 给安装目录加 ALL APPLICATION PACKAGES 读+执行权限（UWP/AppContainer 应用——任务栏搜索、
; 设置——才能加载 DLL）；② regsvr32 注册文本服务，64 位与 32 位各注册一次（图标落到 %ProgramData%\Qingjian）；
; ③ 在「启动」文件夹放 Server 快捷方式（登录时由 Explorer 走 ShellExecute 拉起，uiAccess 才生效——
;    计划任务直接拉起拿不到 uiAccess）；④ 装完点 Finish 立即以原用户 ShellExecute 起一次 Server，免得先注销。
; 卸载反向：删旧任务（若有）、杀 Server、反注册 DLL，再删文件（用户数据 %APPDATA%\Qingjian 保留；启动快捷方式 Inno 自动删）。
;
; 升级：DLL 被加载进每个应用进程，文件锁着覆盖不了，所以 DLL 按版本起名（qingjian_tsf-<版本>.dll）并排装，
; 注册新的，旧的装完后删（删不掉的登记成重启后删）；已开着的应用继续用旧 DLL 直到重启，Server 两个版本都服务。
; Inno 的 CloseApplications 会用 Restart Manager 找出所有加载了 *.dll 的进程要求关闭——对输入法 DLL 就是关一切，故关掉；
; 只有 Server 与两个设置程序这几个 exe 要覆盖，安装前自己 taskkill。
; Server 杀掉后，正在打字的应用里 DLL 连不上会自己把它拉起来（见 tsf 的 launch.rs），又占住 exe 和 mmap 着的数据：
; 安装 / 卸载期间持有互斥体 Global\QingjianInstaller，新 DLL 看到它就不拉；旧版 DLL 不认得它，
; 所以 Server exe 先改名腾位再杀、[Files] 里排最后装，新 exe 落地前 DLL 拉不起任何 Server。
;
; 版本号由打包脚本用 /DAppVersion=... 传入，缺省 0.1.0。用法见本目录 README.md。

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
; VersionInfoVersion 只认 a.b.c.d 数字；版本带预发布后缀（0.1.0-alpha.1）时由打包脚本传去掉后缀的数字版本。
#ifndef AppVersionNumeric
  #define AppVersionNumeric AppVersion
#endif
#define AppName "青简"
#define Publisher "青简"
#define WebsiteUrl "https://qingjian.im"
; 脚本相对仓库根（ime/）：installer → windows → apps → ime
#define Repo "..\..\.."
; 按版本起名的 TSF DLL（见文件头「升级」）。
#define TsfDll "qingjian_tsf-" + AppVersion + ".dll"
#define TsfDll32 "qingjian_tsf-" + AppVersion + "-x86.dll"

[Setup]
AppId={{A7E3C1F2-5B94-4D6A-9C0E-2F8B1D3A6E70}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#Publisher}
AppSupportURL={#WebsiteUrl}
VersionInfoVersion={#AppVersionNumeric}
DefaultDirName={autopf}\Qingjian
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Windows 10 1809 起（Windows App Runtime 的下限，见 docs\notes\windows-win10.md）。
MinVersion=10.0.17763
PrivilegesRequired=admin
; 别让 Restart Manager 去关所有加载了 DLL 的应用（那是每一个有文本框的应用）。
CloseApplications=no
OutputDir={#Repo}\target\installer
OutputBaseFilename=qingjian-{#AppVersion}-windows-x86_64-setup
SetupIconFile={#Repo}\apps\windows\tsf\resources\qingjian.ico
UninstallDisplayIcon={app}\qingjian.ico
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "chs"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"

[Messages]
; 完成页：DLL 会装进每个应用进程，装之前就开着的应用要用新版必须重启（见文件头「升级」）。
; 这是最容易被误解成「设置/新版没生效」的一点，所以放在完成页明说。
FinishedLabel=安装完成。请注销后重新登录（或重启电脑），青简才会在所有应用里生效。%n%n不方便注销的话，先关掉再重新打开要打字的应用也可以。

[Dirs]
; 输入法图标所在目录：regsvr32 在这里写单色图标，之后各用户的 Server 跟着任务栏深浅改写，所以放开给普通用户写
Name: "{commonappdata}\Qingjian"; Permissions: users-modify

[Files]
; —— 二进制 ——
; DLL 按版本起名并排装；卸载时若仍被占用，登记成重启后删。
Source: "{#Repo}\target\release\qingjian_tsf.dll";      DestDir: "{app}"; DestName: "{#TsfDll}"; Flags: ignoreversion uninsrestartdelete
Source: "{#Repo}\target\i686-pc-windows-msvc\release\qingjian_tsf.dll"; DestDir: "{app}"; DestName: "{#TsfDll32}"; Flags: ignoreversion uninsrestartdelete
Source: "{#Repo}\target\release\qingjian-settings.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Repo}\target\release\qingjian-clipboard.exe"; DestDir: "{app}"; Flags: ignoreversion
; 旧版设置程序（WinUI）留一个版本作回退，下个版本删掉它与下面的运行时
Source: "{#Repo}\target\release\qingjian-settings-legacy.exe"; DestDir: "{app}"; Flags: ignoreversion
; 旧版设置程序自带一份 Windows App Runtime（自包含部署：Windows 10 上机器装的框架包用不了，见 docs\notes\windows-win10.md）；
; 文件由 build.ps1 按 settings-runtime.txt 从 target\release 挑进 target\installer\settings-runtime，必须与 exe 同级。
Source: "{#Repo}\target\installer\settings-runtime\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#Repo}\apps\windows\tsf\resources\qingjian.ico"; DestDir: "{app}"; Flags: ignoreversion
; —— 随包生成数据（只装运行时要的 .qj / .tsv，不装 dev 中间产物）——
; 随包词库从词库仓库取（tools\release\dicts.lock，data-fetch.sh 解到 data\generated），换随包词库要同步这几行与 build.ps1
Source: "{#Repo}\data\generated\dict.qj";               DestDir: "{app}\data\generated"; Flags: ignoreversion
Source: "{#Repo}\data\generated\zhangju-full.qjm";      DestDir: "{app}\data\generated"; Flags: ignoreversion
Source: "{#Repo}\data\generated\glossary-en.qj";        DestDir: "{app}\data\generated"; Flags: ignoreversion
Source: "{#Repo}\data\generated\glossary-zh.qj";        DestDir: "{app}\data\generated"; Flags: ignoreversion
Source: "{#Repo}\data\generated\english.qj";            DestDir: "{app}\data\generated"; Flags: ignoreversion
Source: "{#Repo}\data\generated\english-ipa.qj";        DestDir: "{app}\data\generated"; Flags: ignoreversion
Source: "{#Repo}\data\generated\vietnamese.qj";         DestDir: "{app}\data\generated"; Flags: ignoreversion
Source: "{#Repo}\data\generated\vietnamese-chinese.qj"; DestDir: "{app}\data\generated"; Flags: ignoreversion
Source: "{#Repo}\data\generated\reigns.tsv";            DestDir: "{app}\data\generated"; Flags: ignoreversion
Source: "{#Repo}\data\generated\misreadings.tsv";       DestDir: "{app}\data\generated"; Flags: ignoreversion
Source: "{#Repo}\data\generated\chars\*.tsv";          DestDir: "{app}\data\generated\chars"; Flags: ignoreversion
Source: "{#Repo}\data\generated\dicts\idioms.qj";        DestDir: "{app}\data\generated\dicts"; Flags: ignoreversion
Source: "{#Repo}\data\generated\dicts\general.qj";       DestDir: "{app}\data\generated\dicts"; Flags: ignoreversion
; 随包形码方案（五笔），Server 的 `dispatch::find_bundled_schemes` 在 data\generated\schemes 找
Source: "{#Repo}\data\generated\schemes\wubi86.qj";      DestDir: "{app}\data\generated\schemes"; Flags: ignoreversion
; —— 随包辅码码表（笔画，开箱可用）：Server 扫 data\generated\codes\ ——
;    产品数据一律不加 skipifsourcedoesntexist：缺了就编不过，不悄悄打出少数据的包（build.ps1 编译前先查一遍）
Source: "{#Repo}\data\generated\codes\*.qj";   DestDir: "{app}\data\generated\codes"; Flags: ignoreversion
; 本地整句模型不随包：含章·通变与知意都在设置的「实验功能」里下载到用户目录 %APPDATA%\Qingjian\models
; —— 随 git 的资源 ——
Source: "{#Repo}\assets\emoji\emoji-zh.tsv";     DestDir: "{app}\assets\emoji";  Flags: ignoreversion
Source: "{#Repo}\assets\emoji\emoji-en.tsv";     DestDir: "{app}\assets\emoji";  Flags: ignoreversion
Source: "{#Repo}\assets\levels\levels-en.tsv";   DestDir: "{app}\assets\levels"; Flags: ignoreversion
Source: "{#Repo}\assets\levels\levels-ja.tsv";   DestDir: "{app}\assets\levels"; Flags: ignoreversion
Source: "{#Repo}\assets\sample\dict.tsv";        DestDir: "{app}\assets\sample"; Flags: ignoreversion
; —— 知意（ONNX）的运行库：Server 按路径加载 exe 旁边的 onnxruntime.dll；
;    由 build.ps1 调 fetch-onnxruntime.ps1 取到 target\installer\onnxruntime（含许可）——
Source: "{#Repo}\target\installer\onnxruntime\onnxruntime.dll"; DestDir: "{app}"; Flags: ignoreversion uninsrestartdelete
Source: "{#Repo}\target\installer\onnxruntime\*.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion
; —— Server 放最后：它一落地，旧版 DLL 就能把它拉起来并占住数据文件（见文件头）——
Source: "{#Repo}\target\release\qingjian-server.exe";   DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\青简设置"; Filename: "{app}\qingjian-settings.exe"; IconFilename: "{app}\qingjian.ico"
Name: "{group}\青简旧版设置"; Filename: "{app}\qingjian-settings-legacy.exe"; IconFilename: "{app}\qingjian.ico"
Name: "{group}\卸载青简"; Filename: "{uninstallexe}"
; 登录自启：登录时 Explorer 走 ShellExecute 拉起本快捷方式 → AppInfo 授予 uiAccess，候选窗才能盖过商店 / 任务栏搜索。
; 用 {commonstartup}（所有用户「启动」文件夹）而非 {userstartup}：本安装器是 admin 机器级安装，
; admin 模式下写每用户区会落到「谁提权就写谁」的 profile（Inno 会告警且可能不是目标用户）；
; 机器级「启动」项对每个登录用户都在其会话里由该用户的 Explorer 拉起，仍是 per-user 运行、仍授予 uiAccess。
; （计划任务直接拉起拿不到 uiAccess，故不用 schtasks。）
Name: "{commonstartup}\青简 Server"; Filename: "{app}\qingjian-server.exe"; WorkingDir: "{app}"; IconFilename: "{app}\qingjian.ico"

[Run]
; ① UWP/AppContainer 应用要能读安装目录才能加载 DLL（*S-1-15-2-1 = ALL APPLICATION PACKAGES，按 SID 与语言无关）。
Filename: "{sys}\icacls.exe"; Parameters: """{app}"" /grant *S-1-15-2-1:(OI)(CI)RX /T /C /Q"; \
  Flags: runhidden waituntilterminated; StatusMsg: "配置应用容器权限…"
; ② 注册文本服务（写 HKCR + 图标到 %ProgramData%\Qingjian\qingjian.ico）。注册的是本版本的 DLL，
;    InprocServer32 指向新文件；旧版本的 DLL **不能** regsvr32 /u（那会把整个 CLSID 注销掉）。
Filename: "{sys}\regsvr32.exe"; Parameters: "/s ""{app}\{#TsfDll}"""; \
  Flags: runhidden waituntilterminated; StatusMsg: "注册输入法…"
; 32 位那份用 SysWOW64 里的 32 位 regsvr32 注册，InprocServer32 才落到 WOW6432Node 下给 32 位进程用。
Filename: "{syswow64}\regsvr32.exe"; Parameters: "/s ""{app}\{#TsfDll32}"""; \
  Flags: runhidden waituntilterminated; StatusMsg: "注册输入法（32 位）…"
; ③ 安装完成页的勾选项：以当前登录的普通用户身份把青简加入输入法列表并设为默认。
;    写的是 HKCU，不能以提权的管理员身份做（会落到别的用户配置里）；runasoriginaluser 由 Explorer 以原用户拉起。
;    默认不勾选（unchecked）：升级安装也会走到完成页，不能把用户已经换成的别的默认输入法又改回青简。
Filename: "{app}\qingjian-settings.exe"; Parameters: "--set-default-ime"; \
  Description: "将青简设为默认输入法"; Flags: runasoriginaluser waituntilterminated postinstall skipifsilent unchecked
; ④ 装完立即起一次 Server 见 [Code] 的 NextButtonClick：uiAccess=true 的 exe 不能用
;    CreateProcess / runasoriginaluser 拉起（报 740），必须走 ShellExecute（等同双击）。

[UninstallRun]
; 反向：先删登录任务、杀 Server / 设置程序、反注册 DLL，Inno 再删文件（DLL 若仍被占用，重启后删）。
Filename: "{sys}\schtasks.exe"; Parameters: "/delete /tn ""Qingjian Server"" /f"; \
  Flags: runhidden; RunOnceId: "DelLogonTask"
Filename: "{sys}\taskkill.exe"; Parameters: "/im qingjian-server.exe /f"; \
  Flags: runhidden; RunOnceId: "KillServer"
Filename: "{sys}\taskkill.exe"; Parameters: "/im qingjian-settings.exe /f"; \
  Flags: runhidden; RunOnceId: "KillSettings"
Filename: "{sys}\taskkill.exe"; Parameters: "/im qingjian-clipboard.exe /f"; \
  Flags: runhidden; RunOnceId: "KillClipboard"
Filename: "{sys}\taskkill.exe"; Parameters: "/im qingjian-settings-legacy.exe /f"; \
  Flags: runhidden; RunOnceId: "KillLegacySettings"
Filename: "{sys}\regsvr32.exe"; Parameters: "/u /s ""{app}\{#TsfDll}"""; \
  Flags: runhidden; RunOnceId: "UnregDll"
Filename: "{syswow64}\regsvr32.exe"; Parameters: "/u /s ""{app}\{#TsfDll32}"""; \
  Flags: runhidden; RunOnceId: "UnregDll32"

[InstallDelete]
; 更早版本装在当前用户「启动」文件夹里的自启快捷方式：与机器级那份并存会起两个 Server（两条状态条）。
Type: files; Name: "{userstartup}\Qingjian Server.lnk"
; 更早版本随包的本地模型（三件套、含章·知微与通变的 .qjm）：现在不随包，通变要在设置里下载到用户目录。
; 留着的话没下载的用户照样从这里加载到通变，选了「没下载就不用模型」也不灵，还白占一百来 MB。
Type: filesandordirs; Name: "{app}\data\model"
Type: filesandordirs; Name: "{app}\data\models"
; 0.1.4 开发版的随包码表旧位置
Type: filesandordirs; Name: "{app}\codes"
; 随包五笔的旧位置（scheme.toml + table.tsv），现在是 data\generated\schemes\wubi86.qj
Type: filesandordirs; Name: "{app}\assets\schemes"
; 随包音标表的旧位置，现在是 data\generated\english-ipa.qj
Type: filesandordirs; Name: "{app}\assets\lexicon"
; 笔画码表旧数据来源的许可文件
Type: files; Name: "{app}\data\generated\codes\LICENSE-CNS11643.txt"
; 旧版二元语言模型（已被含章·章句三元语言模型替代），升级时清掉
Type: files; Name: "{app}\data\generated\lm.qj"
; 旧版本随包的领域词库、其他语种释义表与 TSV 词表：现在只随包 dicts.lock 里那几本，别的在设置里下载到用户目录。
; 先清掉再装，成语词库与通用扩展词库随后照样装回 dicts\
Type: filesandordirs; Name: "{app}\data\generated\dicts"
Type: files; Name: "{app}\data\generated\glossary-ja.qj"
Type: files; Name: "{app}\data\generated\glossary-es.qj"
Type: files; Name: "{app}\data\generated\glossary-vi.qj"
Type: files; Name: "{app}\data\generated\glossary-de.qj"
Type: files; Name: "{app}\data\generated\english.tsv"
Type: files; Name: "{app}\data\generated\vietnamese.tsv"
Type: files; Name: "{app}\data\generated\vietnamese-zh.tsv"
; 0.3.3 及更早的 DLL 运行日志逐键记了打的字，新版不再记：升级时删掉旧的，不等它按天过期。
; 以后的升级也照删，只是丢掉升级前几天的 DLL 排查记录。只清得到运行安装程序的这个用户；升级时还开着的应用里旧 DLL 没退出，当天可能再写一点，按天过期。
Type: files; Name: "{localappdata}\Qingjian\logs\tsf.*.log"

[UninstallDelete]
; 历次升级留下的旧版本 DLL（正常在升级时就删了；仍被占用的会留到这里）。
Type: files; Name: "{app}\qingjian_tsf-*.dll"
Type: files; Name: "{app}\qingjian-server.old-*.exe"
; 运行日志只用来排查问题，卸载后没用了；学习数据与设置在别处，照旧保留。只清得到运行卸载程序的这个用户。
Type: filesandordirs; Name: "{localappdata}\Qingjian\logs"

[Code]
function CreateMutex(Attributes: Longint; InitialOwner: BOOL; Name: String): THandle;
  external 'CreateMutexW@kernel32.dll stdcall';

{ 安装 / 卸载期间持有的互斥体，名字与 tsf 的 launch.rs 一致；句柄不关，进程退出时系统收回。 }
procedure HoldInstallerMutex;
begin
  if CreateMutex(0, False, 'Global\QingjianInstaller') = 0 then
    Log('建安装互斥体失败');
end;

function InitializeSetup: Boolean;
begin
  HoldInstallerMutex;
  Result := True;
end;

function InitializeUninstall: Boolean;
begin
  HoldInstallerMutex;
  Result := True;
end;

{ 运行中的 exe 不能覆盖但能改名：改成 qingjian-server.old-<随机>.exe 腾出名字，旧版 DLL 就拉不起它（见文件头）。
  装完由 DeleteStaleFiles 删掉。 }
procedure RetireServerExe;
var
  Path: String;
begin
  Path := ExpandConstant('{app}\qingjian-server.exe');
  if FileExists(Path) then
    if not RenameFile(Path, ExpandConstant('{app}\qingjian-server.old-') + IntToStr(Random(1000000)) + '.exe') then
      Log('改名旧 Server 失败: ' + Path);
end;

procedure KillProcess(const Image: String);
var
  ResultCode: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/im ' + Image + ' /f', '',
    SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

{ 同版本重装（开发期反复装）：目标文件名与已加载的 DLL 撞名，覆盖不了但 Windows 允许改名，
  先把它改成 qingjian_tsf-<版本>.old-<随机>.dll 腾出名字，装完由 DeleteStaleDlls 删掉 / 登记重启后删。 }
procedure RetireLoadedDll(const Name: String);
var
  Path, Retired: String;
begin
  Path := ExpandConstant('{app}\') + Name;
  if FileExists(Path) then
  begin
    Retired := ExpandConstant('{app}\qingjian_tsf-{#AppVersion}.old-') + IntToStr(Random(1000000)) + '.dll';
    if not RenameFile(Path, Retired) then
      Log('改名旧 DLL 失败: ' + Path);
  end;
end;

{ 覆盖前先结束 Server 与设置程序（只有这几个 exe 要覆盖；DLL 按版本并排装，不用关应用）。
  没在跑时 taskkill 返回非 0，忽略。 }
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  RetireServerExe;
  KillProcess('qingjian-server.exe');
  KillProcess('qingjian-settings.exe');
  KillProcess('qingjian-clipboard.exe');
  KillProcess('qingjian-settings-legacy.exe');
  RetireLoadedDll('{#TsfDll}');
  RetireLoadedDll('{#TsfDll32}');
  Result := '';
end;

{ 清掉旧版本建的「登录自启」计划任务（现在改用「启动」文件夹快捷方式，见 [Icons]）。
  计划任务直接拉起 Server 拿不到 uiAccess，升级安装时删掉它，免得它在登录时抢先以非 uiAccess 方式
  起 Server 并占住命名管道，让快捷方式那份起不来。没有旧任务时 schtasks 返回非 0，忽略即可。 }
procedure DeleteLegacyLogonTask;
var
  ResultCode: Integer;
begin
  Exec('schtasks.exe', '/delete /tn "Qingjian Server" /f', '',
    SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

{ 删掉改名腾位的旧 Server；删不掉的登记成重启后删。 }
procedure DeleteRetiredServers;
var
  Dir, Path: String;
  Found: TFindRec;
begin
  Dir := ExpandConstant('{app}');
  if FindFirst(Dir + '\qingjian-server.old-*.exe', Found) then
  begin
    try
      repeat
        Path := Dir + '\' + Found.Name;
        if not DeleteFile(Path) then
          RestartReplace(Path, '');
      until not FindNext(Found);
    finally
      FindClose(Found);
    end;
  end;
end;

{ 删掉旧版本的 DLL（含没带版本号的最早那份）。仍被某个应用加载着的删不掉，登记成重启后删：
  那些应用重启前继续用旧 DLL，Server 两个版本都服务。 }
procedure DeleteStaleDlls;
var
  Dir, Path: String;
  Found: TFindRec;
begin
  Dir := ExpandConstant('{app}');
  if FindFirst(Dir + '\qingjian_tsf*.dll', Found) then
  begin
    try
      repeat
        if (CompareText(Found.Name, '{#TsfDll}') <> 0) and (CompareText(Found.Name, '{#TsfDll32}') <> 0) then
        begin
          Path := Dir + '\' + Found.Name;
          if not DeleteFile(Path) then
            RestartReplace(Path, '');
        end;
      until not FindNext(Found);
    finally
      FindClose(Found);
    end;
  end;
end;

{ 设置程序里点「安装」时静默跑，没有完成页可点 Finish，装完自己起 Server、重新打开设置。
  别的静默安装（winget、批量部署）不带这个参数，照旧什么都不打开。 }
function FromSettings: Boolean;
begin
  Result := ExpandConstant('{param:FROMSETTINGS|0}') = '1';
end;

{ uiAccess=true 的 exe 不能用 CreateProcess / runasoriginaluser 拉起（报 740），
  必须以原（非提升）用户身份 ShellExecute（等同双击），AppInfo 才会授予 uiAccess 高 z-band 权限。 }
procedure OpenAsUser(const Image, Parameters: String);
var
  ErrorCode: Integer;
begin
  if not ShellExecAsOriginalUser('', ExpandConstant('{app}\') + Image, Parameters, '',
    SW_SHOWNORMAL, ewNoWait, ErrorCode) then
    Log('打开 ' + Image + ' 失败: ' + SysErrorMessage(ErrorCode));
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
  begin
    DeleteLegacyLogonTask;
    DeleteStaleDlls;
    DeleteRetiredServers;
  end;
  if (CurStep = ssDone) and WizardSilent and FromSettings then
  begin
    OpenAsUser('qingjian-server.exe', '');
    OpenAsUser('qingjian-settings.exe', '--page about');
  end;
end;

{ 卸载同理：[UninstallRun] 杀 Server 之前先改名，旧版 DLL 拉不起它，文件才删得掉。 }
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    RetireServerExe;
end;

{ 装完在完成页点 Finish 后立即起一次 Server。 }
function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if (CurPageID = wpFinished) and (not WizardSilent) then
    OpenAsUser('qingjian-server.exe', '');
end;
