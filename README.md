# 小程序助手（MiniAppManager）

一个纯 Rust 编写的 Windows 桌面小工具，用于管理多个 uni-app 微信小程序项目的本地开发：不依赖 HBuilderX 界面即可独立启动编译，并可一键打开、关闭微信开发者工具中的对应项目窗口。

界面轻量原生，支持任意数量的小程序项目、每个项目独立切换编译环境、独立启动与停止。

## 功能特性

- **多项目管理**：项目槽位不写死，可在设置中任意添加、删除、编辑，默认项目列表为空。
- **独立编译环境**：每个项目可单独切换 `wx-test`（测试）和 `wx-prod`（生产），互不影响，环境选择自动保存。
- **独立进程控制**：每个项目独立启动、重启、停止编译，状态卡片实时显示 PID、内存占用和启动时间。
- **脱离 HBuilderX 编译**：直接调用 HBuilderX 自带的 node 与 uni-app 编译器，以 watch 模式持续编译，修改源码自动重新编译。
- **开发者工具联动**：启动编译完成后可自动打开微信开发者工具，也可手动打开、关闭项目窗口、查看编译日志。
- **工具路径自动探测**：首次启动自动探测本机 HBuilderX 与微信开发者工具 `cli.bat` 路径并写入配置，设置中也可点击「自动探测」一键补全空项，不覆盖已有配置。
- **遗留进程清理**：自动识别非本工具启动的 uni-app 编译进程，支持一键清理，避免重复编译。
- **本地配置**：所有项目路径、工具路径只保存在本机 `miniapp-config.json`，程序不联网上传任何数据。
- **浅色 / 深色主题**：右上角一键切换。

## 下载使用

无需自己编译，直接到 [Releases](https://github.com/faaa84494-design/miniapp-manager-rust/releases) 下载最新的 `MiniAppManager.exe`，放到任意固定目录后双击运行即可。

> 程序为未签名可执行文件，首次运行如遇到 Windows SmartScreen 提示，点击「更多信息」→「仍要运行」即可。

配置文件 `miniapp-config.json` 与状态目录 `miniapp-state` 会自动创建在 exe 所在目录，请把 exe 放在有写入权限的固定目录。

## 使用前准备

1. **安装 HBuilderX**：本工具复用 HBuilderX 自带的 node 与 `uniapp-cli-vite` 编译器，需要本机已安装 HBuilderX。
2. **安装微信开发者工具**：用于预览和调试小程序。
3. **开启微信开发者工具服务端口**：在微信开发者工具中打开「设置 → 安全设置」，开启服务端口，CLI 才能正常调用。
4. **确认每个小程序项目可被 uni-app 正常编译**：项目根目录下需要有 HBuilderX 可识别的 uni-app 工程结构（含 `manifest.json` 等）。

## 快速开始

1. 双击运行 `MiniAppManager.exe`。首次启动会在同目录生成默认的 `miniapp-config.json`（项目列表为空），并自动探测本机 HBuilderX 与微信开发者工具路径写入配置。
2. 点击右上角「设置」核对或修改配置：
   - 「HBuilderX 安装目录」启动时会自动探测常见安装位置，例如 `C:\HBuilderX`、`D:\HBuilderX`、`Program Files\HBuilderX` 等，探测不到时可点击「自动探测」或手动选择；
   - 「微信开发者工具 cli.bat 路径」通常会自动探测到，例如 `C:\Program Files (x86)\Tencent\微信web开发者工具\cli.bat`，探测不到时可点击「自动探测」或手动选择；
   - 「自动探测」只填充当前为空的路径，不会覆盖已经填写的配置；
   - 点击「添加项目」，填写项目名称并选择项目路径；
   - 测试 / 生产环境 API 提示可以留空，仅用于界面展示；
   - 点击「保存」。
3. 回到主界面，每个项目卡片上都有独立的编译环境切换按钮：
   - `wx-test 测试`：测试环境；
   - `wx-prod 生产`：生产环境。
4. 点击项目卡片上的按钮：
   - **启动**：停止旧的编译进程（如有）后以当前环境开始编译，等待首次编译完成后自动打开微信开发者工具；
   - **重启**：停止并重新按当前环境编译，切换环境后点击它生效；
   - **停止**：结束该项目的编译进程并关闭对应的开发者工具窗口；
   - **仅编译**：只启动编译，不自动打开开发者工具；
   - **打开工具 / 关闭窗口**：手动控制微信开发者工具中对应项目的窗口；
   - **日志**：在下方日志面板查看该项目的编译输出尾部。

## 热更新说明

点击「启动」后编译进程会持续运行（watch 模式），日志出现 `Build complete. Watching for changes` 即表示首次编译完成。之后修改源码会自动重新编译到对应项目的 `unpackage/dist/dev/mp-weixin`。

要在微信开发者工具中自动看到更新，请在微信开发者工具中开启「热重载」或「自动刷新」。切换 `wx-test` / `wx-prod` 属于重新编译，需要点击「重启」才会按新环境生效。

本工具只负责本地编译与开发者工具窗口控制，不包含代码上传、体验版或正式版发布。

## 配置文件说明

配置文件为 exe 同目录的 `miniapp-config.json`，首次启动自动生成，默认内容如下：

```json
{
  "Projects": [],
  "HBuilderRoot": "",
  "DevToolCli": "",
  "TestApi": "",
  "ProdApi": "",
  "Theme": "light"
}
```

字段说明：

| 字段 | 说明 |
| --- | --- |
| `Projects` | 小程序项目列表，默认为空数组 |
| `HBuilderRoot` | HBuilderX 安装根目录 |
| `DevToolCli` | 微信开发者工具 `cli.bat` 完整路径 |
| `TestApi` | 测试环境 API 提示文案（可选，仅用于界面展示） |
| `ProdApi` | 生产环境 API 提示文案（可选，仅用于界面展示） |
| `Theme` | 界面主题：`light` 或 `dark` |

每个项目包含以下字段：

```json
{
  "Id": "p1234567890abcdef",
  "Name": "我的小程序",
  "Path": "D:\\workspace\\my-miniapp",
  "Mode": "wx-test"
}
```

- `Id`：程序自动生成的唯一标识，用于区分各项目的状态文件和日志文件；
- `Name`：项目显示名称，不能重复；
- `Path`：小程序项目根目录；
- `Mode`：当前编译环境，`wx-test` 或 `wx-prod`。

`miniapp-config.json` 和 `miniapp-state/` 属于本机个人数据，已在 `.gitignore` 中忽略，不会被提交到仓库。

## 常见问题

**自动探测不到工具路径**

程序会自动检查注册表中的安装信息以及各盘符常见目录（如 `HBuilderX`、`Program Files\HBuilderX`、`Program Files (x86)\Tencent\微信web开发者工具` 等），非标准目录可能无法探测，此时在「设置」中手动选择目录或 `cli.bat` 即可。

**提示未找到 HBuilderX 自带 node 或 uni-app 编译器入口**

请检查设置中的 HBuilderX 安装目录是否正确，目录下应存在 `plugins\node\node.exe` 与 `plugins\uniapp-cli-vite`。

**提示未找到微信开发者工具 CLI**

请检查 `cli.bat` 路径是否正确，并在微信开发者工具「设置 → 安全设置」中确认已开启服务端口。

**启动失败并提示编译进程已提前退出**

点击项目卡片上的「日志」查看编译输出尾部，常见原因是项目路径错误、项目不是 uni-app 工程或依赖未安装。

**界面提示发现外部编译进程**

通常来自 HBuilderX 或其他方式启动的 uni-app 编译进程，点击「清理遗留」即可终止，避免与本工具重复编译。

**切换了环境但编译没有变化**

环境切换后需要点击「重启」，卡片会提示「已切换编译环境，点击「重启」后生效」。

## 从源码构建

普通用户直接下载 Releases 中的 exe 即可，无需构建。

开发者如需自行构建：

1. 安装 Rust 工具链（Windows 推荐 stable 工具链）。
2. 在项目根目录执行：

```powershell
cargo build --release
```

3. 构建产物位于 `target\release\MiniAppManager.exe`，复制到任意目录运行即可。

## 项目结构

```text
MiniAppRust/
├── Cargo.toml
├── Cargo.lock
├── .gitignore
├── README.md
└── src/
    ├── main.rs      # egui 界面与交互逻辑
    ├── config.rs    # 配置文件读写与项目配置规范化
    ├── manager.rs   # 编译进程、状态采集、开发者工具 CLI 控制
    └── lib.rs       # 库入口
```

## 隐私与说明

- 程序不包含统计、上报或远程请求逻辑，配置与项目路径只保存在本机。
- 仓库源码与发布产物不包含任何个人项目路径、公司名称、内部域名等敏感信息。
