# 开发与测试

## 环境

目标是 Windows x64。前端是原生 HTML、CSS 和 JavaScript，由 Tauri 编译时嵌入，无需前端开发服务器。

- PowerShell 7 和 Node.js 22。常规构建、单元测试和打包无需执行 npm install。
- Rust 稳定版，目标为 `x86_64-pc-windows-msvc`。使用仓库的 Cargo.lock。本地验证使用 Rust 1.101.0。
- MSVC C++ 生成工具、Windows SDK。启动程序需要 WebView2，识别需要简体中文 OCR。外观特征测试还会用到 Windows ML。
- 源码目录需要可写。依赖首次编译和在线数据同步分别需要访问 crates.io 和数据源。

### 使用 D 盘存放工具链

已有可用 Rust 环境时直接使用。若需要独立安装，先进入项目根目录，在同一个 PowerShell 窗口设置以下变量，再运行从 [Rust 官网](https://rustup.rs/)取得的 Windows x64 安装器。

```powershell
$work = Join-Path $PWD '.work'
$env:RUSTUP_HOME = Join-Path $work 'rustup'
$env:CARGO_HOME = Join-Path $work 'cargo'
$env:TEMP = Join-Path $work 'temp'
$env:TMP = $env:TEMP
New-Item -ItemType Directory -Force -Path $env:TEMP | Out-Null
./.work/rustup-init.exe -y --no-modify-path --profile minimal --default-host x86_64-pc-windows-msvc
$env:PATH = "$env:CARGO_HOME\bin;$env:PATH"
rustc --version
```

构建脚本优先使用项目内的 `.work/cargo/bin/cargo.exe`，否则查找 PATH 上的 Cargo。临时目录默认为 `.work/temp`，目标目录默认为 `.work/target`，可提前设置 `CARGO_TARGET_DIR` 复用缓存。

## 常用命令

| 命令 | 结果 |
| --- | --- |
| `./tools/build-rust.ps1 -CheckOnly` | 仓库一致性、样本隔离、JavaScript 语法、合成棋盘和 Rust 常规测试，不覆盖运行目录 |
| `node tests/season-rules.cjs` | 核对跨赛季同名羁绊、已选强化、卡池版本与本地规划权限，使用合成赛季测试 WebView 规则入口 |
| `node tests/rounds.cjs` | 在固定的合成回合上核对本地决策、运营目标、预算和升后落点。也包含在 `node tests/coach.cjs` 中 |
| `node tests/outlook.cjs` | 比较同盘不同目标、掉血、提前升级、投资与来牌后的条件分析。验证改选以及假设与操作隔离 |
| `node tests/decision.cjs` | 分开检查升级建议、原生显示回执、上场、羁绊与未知结果。桌面检查再核对复盘切换与历史选择 |
| `node tests/position-study.cjs` | 离线比较原位和同排空格，检查前排挡路、己方保护、朝向、过期和抢牌优先级。可加参数 `.work/sync-test/library.json` 对照 S19 19.2d 的三套参考站位 |
| `node tests/scouting.cjs` | 检查匿名记录、不同对手同阵容、同一对手换阵、过期与拒绝。指定对手的问询仅在合成输入中验证 |
| `./tools/build-rust.ps1 -Channel alpha` | 仅供本地开发，生成带 `-alpha` 的主程序 |
| `./tools/build-rust.ps1` | 构建 beta 测试版到 `GoldenSpatulaBuddy/`。启动时按需获取数据 |
| `./tools/build-rust.ps1 -Test -Package` | 运行测试，生成 beta 便携包和 SHA-256 |
| `./tools/build-rust.ps1 -Test -Installer` | 生成 beta 安装包、便携包和各自的 SHA-256。首次构建从 Tauri 二进制发布页下载 NSIS 3.13，校验后缓存在 `.work/installer-tools/` |
| `./tests/installer.ps1` | 在没有既有安装或同名快捷方式、已安装 WebView2 的测试账户运行。实际写入用户卸载项和快捷方式，校验中文路径安装、占用拦截、拒绝降级、同版修复、保留资料卸载和重装后清理 |
| `./tools/build-rust.ps1 -SyncData -CheckOnly` | 主动联网验证数据与知识库，并将 DataTFT 同步结果写入 .work/datatft-test |
| `./tools/build-rust.ps1 -Test -Smoke` | 使用额外画面和交互桌面跑完整回归，详见下节 |

已有本季头像缓存时，运行 `cargo test --release --locked --manifest-path src-tauri/Cargo.toml preview_conditional_plans -- --ignored`，会调用 `node tests/outlook.cjs --preview`，将六组本地合成棋盘的实际规划结果交给原生置顶，在 `.work/temp/hud-conditional.png` 核对缩略与展开。图片留在本机。

对照旧版时，给 `node tests/rounds.cjs` 传入含旧版 `ui/` 的本地目录，例如由 `git archive v1.3.5 ui` 导出的目录。带参数时逐盘打印旧决策，不运行新版断言。固定输入见 [rounds.json](../tests/rounds.json)，只测试当时的选择，不测识别耗时和名次。

版本按 **alpha（开发）→ beta（测试）→ release（正式发布）** 推进。

- 直接用 Cargo 开发默认带 `-alpha`，Rust 的 `--release` 只控制优化。构建脚本不打包 alpha。
- 测试、桌面回归和试装使用 `-beta`。构建脚本和安装验收默认选 beta，无需额外指定渠道。
- 正式打包使用 `-Channel release`，兼容旧参数 `-Channel stable`。测试阶段仍用 beta，最终发布包使用三段数字版本号，写入 `dist/`，不覆盖开发目录的程序。

关闭正在占用输出文件的金铲铲搭子后再覆盖构建。仅检查代码时可保留主程序。脚本不自动下载或安装 Rust。如果你日常使用的是另一份助手，注意单实例机制可能激活已经运行的窗口。

## 本地视觉训练

常规构建直接从 [models/builtin](../models/builtin/) 复制内置模型，无需 Python 或 CUDA。训练工具在 `tools/vision/`，使用数据盘上的隔离目录，详见[模型训练与验证](VISION.md)。若存在 `.work/models/vision/manifest.json`、`.work/ml/board/split.json` 和固定测试素材，`-Test` 还会运行 `local_models_2k`。

[腾讯官方图鉴核对](OFFICIAL_CATALOG.md)和[强化识别训练](VISION.md)均为可选步骤。桌面测试按 [fixtures.ps1](../tools/fixtures.ps1) 的固定清单复制基础模型和内置模型，再按需准备 `.work/models/` 下的 `vision`、`identity`、`augments` 和 `.work/ml/qq19/official.json`。手动模型仅在对应内置模型不可用时参与回退，不完整的模型组不会沿用上次的文件。

### DataTFT 攻略测试

运行 `node tests/season-book.cjs` 检查正文排版、阶段高亮、赛季隔离和只读权限。`cargo test --release --locked --manifest-path src-tauri/Cargo.toml -- data:: knowledge:: coach::tests::datatft` 覆盖名单变化、缺段、来源、旧缓存和动作限制。

运行 `node tests/library-sync.cjs`、`node tests/guide-review.cjs` 核对首批阵容可用后再补正文。确认过期批次整批丢弃，当前阶段的文字变化会撤回失效标记，阅读位置与待采纳的构筑保留。`data::datatft::tests::cached_catalog` 还会模拟在攻略加载前退出，再打开时能读取榜单并继续补缺。

有完整联网测试库时，下面的验证会逐套对照实战工具 `read_state` 和 `plan_rounds`，另查未选专属强化的情形。只读测试目录，无需模型接口。

```powershell
./tools/build-rust.ps1 -SyncData -CheckOnly
$env:BUDDY_DATATFT_SYNC = (Resolve-Path .work/datatft-test).Path
cargo test --release --locked --manifest-path src-tauri/Cargo.toml coach::tests::datatft::checked_library -- --ignored --nocapture
Remove-Item Env:BUDDY_DATATFT_SYNC
```

### 应用更新测试

更新 AI 置顶头像或动作图集后，用 `npm install --prefix .work sharp@0.35.6` 准备绘图依赖，再运行 `node tools/coach-guide.cjs` 刷新 README 操作示意图。文字和排版仍可在 SVG 里直接编辑。`node tests/repository.cjs` 会核对头像、图集来源和动作引用。

打包时分别校验主程序和安装器里的所有图标尺寸。也可在打包后运行 `node tools/verify-icon.cjs <主程序路径>` 和 `node tools/verify-icon.cjs <安装程序路径> --installer`。前者读取 Tauri 使用的资源编号，并核对主程序嵌入的柯基头像和动作图集，后者读取 NSIS 的首个图标组。

运行 `./tests/installer-update.ps1` 检查安装版无向导升级。先运行一次 `./tools/build-rust.ps1 -Installer` 准备已校验的 NSIS 缓存。脚本用多版同名测试程序、临时目录和独立的 HKCU 测试项，覆盖更新交接、自动重启一次、个人阵容保留、对局中撤回、路径不符、alpha 和 beta 升级到同号正式版、版本降级、文件占用和暂存文件损坏。加 `-TestTimeout` 另测旧进程 30 秒不退出时取消更新。`./tests/installer.ps1` 会在完整安装测试后运行此隔离检查，完整安装测试仍需独立的干净账户。

`cargo test --release --locked --offline --manifest-path src-tauri/Cargo.toml app_update::` 使用合成版本和本地文件，覆盖版本顺序、下载中断、错误摘要、注册标记、重复点击与实战拦截。自动检查另核对默认开启、启动检查、6 小时间隔、失败 15 分钟后重试和对局中推迟。确认失败不会改写最近成功时间，关闭自动检查或跳过当前版本提醒后仍能手动检查。

运行 `node tests/release-notes.cjs`，用合成 Markdown 检查[更新说明](../ui/release-notes.js)的排版与外部内容限制。桌面回归仅注入更新状态，禁止联网查询、打开链接或启动安装器。检查设置齿轮红点、「关于」侧栏提示和左下角版本入口。确认「关于」显示安装方式、版本和应用更新，「数据」允许同步阵容资料，并只读展示内置模型状态及已启用的身份名单。另在窄窗核对主界面、编辑器和设置的中文按钮、确认操作和键盘焦点。

单独执行 `cargo test --release --locked --manifest-path src-tauri/Cargo.toml app_update::release::tests::github_latest -- --ignored --nocapture` 可读取本项目实际的 GitHub 最新正式版和校验文件，不启动安装。历史发布早于安装器时只核验便携包。

需要验证下载全程时，单独运行 `cargo test --release --locked --manifest-path src-tauri/Cargo.toml app_update::release::tests::github_portable_download -- --ignored --exact --nocapture`。此测试通过应用更新代码下载完整的正式版 ZIP 到临时目录，检查进度、大小、SHA-256、下载后的复验和 ZIP 文件头。测试结束后删除临时文件，不安装或运行下载内容。

**下载源与备用清单**

「设置 → 关于」里的下载源只控制更新包和同名校验文件。自动模式优先 GitHub，失败后依次尝试 GH-Proxy 和 GHProxy.net。手选只走该条线路。取消或本机写入失败时停止，网络中断或校验失败时清理临时文件，自动模式才会换源。自动模式下，若开始接收文件 15 秒后进度不足 5%，且均速不足以在时限内完成，会提前改试下一条线路。每条线路重新从头下载，不拼接不同来源的内容，换源不重置总时限。

版本信息先查本仓库的 GitHub 最新正式版。遇到网络或 HTTP 错误时，最多再请求一次本仓库的 [备用清单](../updates/latest.json)。有效响应中的格式、版本或附件异常直接报错。备用清单必须提供两种包及校验文件的完整 SHA-256，不能覆盖已查到的更新版本。清单可能略有延迟，后台会在 15 分钟后或 GitHub 限流结束后重查，取两者中较晚的时间。

两家第三方加速站只能接收已核定的公开附件地址，不能提供版本、文件名或校验依据。缺少任一 GitHub 摘要时只允许直连。可用以下命令测试一条线路。它读取公开备用清单，把安装包和便携包分别下载到临时目录，检查进度、大小、SHA-256、文件头与落盘后的复验，随后清理，不执行安装。可将线路改为 `github`、`ghproxy-net` 或 `auto`。

```powershell
$env:BUDDY_TEST_UPDATE_SOURCE = 'gh-proxy'
cargo test --release --locked --manifest-path src-tauri/Cargo.toml app_update::release::tests::public_update_source_pair -- --ignored --exact --nocapture
```

### 内置模型测试

运行 `./tests/fixtures.ps1` 检查复制清单与损坏模型拒绝路径。`node tests/vision-status.cjs` 检查设置页状态、名单和停用项。构建后可用 `node tools/verify-vision.cjs <主程序路径>` 比对 EXE 内的清单、五个模型、运行库和随附文件，打包时会自动执行。用以下命令单独检查内置模型，常规测试无需访问 GitHub。

```powershell
python -X utf8 -B -S tools/vision/test_package.py -v
cargo test --release --locked --offline --manifest-path src-tauri/Cargo.toml reader::vision::builtin
```

第一条只需 Python 标准库，Windows CI 会核对训练代码、权重、名单和发布摘要。模型换版时，在[本地视觉环境](VISION.md#复现训练)用 `$env:BUDDY_TEST_SHOP_WEIGHTS = '1'` 后执行 `& $python -B tools/vision/test_package.py -v`，额外复验卡名网络的 CPU 导出和推理。常规玩家安装无需 Python。

另备好 `.work/datatft-test/library.json`、`.work/pc-reference-1.png` 和 `.work/pc_replay/s27.png`，运行 `cargo test --release --locked --offline --manifest-path src-tauri/Cargo.toml installed_models_recognize_local_pc_frames -- --ignored --nocapture`。默认检查仓库内置模型，设置 `BUDDY_VISION_TEST_HOME` 可改为已安装或解压的应用根目录。`BUDDY_VISION_TEST_WORK` 和 `BUDDY_VISION_TEST_LIBRARY` 分别指定样本目录和含有 `library.json` 的资料目录。

在空目录安装或解压 beta，核对两种版本的 `models/builtin/` 文件与摘要一致。用已同步的赛季资料离线启动，展开「设置 → 数据 → 弈子身份识别」，核对名单和停用项。在实际备战画面中查看外观校准页，确认模型按需加载。另运行 `./tests/installer-update.ps1` 检查从无内置模型的目录升级、运行库占用、暂存模型损坏、旧缓存和手动模型保留。

## 测试范围

- `node tests/sounds.cjs` 随仓库检查运行，覆盖空语音目录、部分录音、逐项试听、偏好、操作去重和保存失败。用 `cargo test --manifest-path src-tauri/Cargo.toml --release --locked -- sound::tests voice::tests overlay::cues::tests` 检查内嵌 WAV、局内动作、失效和限频。单元测试和 `smoke` 不调用音频设备，试听效果请用预发布版「设置 → 通用 → 声音」核对。
- `node tests/repository.cjs` 离线核对版本号、前端入口、原生与 WebView 共用的字体、桌面截图名称和本地文档链接。它还会运行 `tests/appearance.cjs`，模拟系统外观变化，检查手动固定、重开恢复和偏好保存失败时的行为。无需安装 npm 依赖。
- `./tests/fixtures.ps1` 用合成文件检查跨季图标、旧配置、可选模型缺件和完整模型组的隔离。两个检查都随 `-CheckOnly` 和 `-Test` 运行。

- `node tests/coach.cjs` 包含 `tests/tempo.cjs`。覆盖连胜升级、连败保息、侦察失效、危险对子、投资跨线、经验和利息强化。单跑 `node tests/tempo.cjs` 不需要赛季库。
- `cargo test --manifest-path src-tauri/Cargo.toml --release --locked -- coach::` 用合成输入和回环服务测试模型列表声明、按接口保存、思考参数、拒绝后的兼容路径、到期计划的多轮试算与最终动作。默认跳过真实接口。不要无过滤地运行所有忽略的测试。只有玩家主动要求读取已选接口的列表时才可单独跑 `selected_model_metadata`，它发送一次获取模型请求。真实聊天探测另需明确授权，可能计费。
- `-Test -Smoke` 另检查思考档位与接口切换、工具比较进度、2K 置顶预告和备战席联动。实机图标样本与原生 PC 画面测试见[训练和验证](VISION.md)，合成评估和录像裁图不能代替完整实战复测。

**羁绊与解锁试算**　`node tests/coach.cjs` 用合成棋盘对照独立穷举的最少换人结果，并检查零至两张缺牌、备战席与商店分离、同名和星级、不同目标、锁阵与临时跟踪、等级、预算及任务栏冲突。Rust 的 `verified_trait_projection_separates_draws_and_deployments` 检查 Rig 重算、无效路径和购买限制。桌面测试的 `traitOptions.png`、`traitLookup.png`、`traitNearbyCard.png`、`traitNarrow.png` 和 `traitBench.png` 分别检查多种补法、按羁绊查牌与关注、顺带解锁、窄窗和拿到牌后的槽位提示，并验证明细展开、悬停提示、换店撤回与清局。画面由测试数据构造。

**主玩与构筑**　`node tests/coach.cjs` 覆盖主玩筛选、跨局固定、本局覆盖、专属强化、热门回退和记忆评分。桌面测试同时检查 `mainPool`、`notebook`、`studio`、`autoSea` 与 `learnedTeam`。`studioBoards` 核对三阶段草稿预览、采纳与回填，`allBoardCells` 检查 28 格保存。`node tests/coach.cjs` 另测阶段切换、站位、换人和装备交接。构筑单元测试使用合成内容和回环服务验证工具补查、接口不支持工具、引用筛选、非法弈子及装备、阶段坐标和启用等级、保留原队。实战工具测试检查阶段名单与过渡目标一致性及笔记隔离。默认测试不调用公网搜索或真实模型。

单独运行 `cargo test --release --locked --manifest-path src-tauri/Cargo.toml coach::search::tests::public_search -- --ignored --nocapture` 可检查公开攻略检索。依赖网络和站点页面结构，不使用模型配置。结果为空时检查补丁、站点变动或搜索可用性。

实战日志可用 `cargo test --release --locked --manifest-path src-tauri/Cargo.toml diagnostics::tests` 在临时目录验证。覆盖重复牌和空格、同回合换人、过期回复、预览和对手隔离、换局、按份滚动及关闭记录。桌面回归检查设置开关与 WebView 生成的换阵建议经过 Rust 字段筛选后的结果。测试数据只用模拟输入。

`node tests/coach.cjs` 使用合成棋盘验证 S19 的场上弈子去重、星级、备战席、互斥任务、强化来源、任务读数过期、纠错及下一步建议。Rust 测试另行验证同版本旧库替换、工具上下文和刷新限制。联网测试核对任务与数据完整性。

**常规检查**使用本机已有模型、合成输入和本地回环模拟服务。不会使用个人接口。CI 在 Windows 上运行 `-Test -Installer`，构建两个分发包。本地可快速单独执行 `node tests/coach.cjs`。

**联网测试**会访问最新赛季。数据源只在有样本时返回过渡和出装。断言失败时，先核对网站当前版本、结构与样本量，再判断是否需要调整解析器。知识库集成断言有 S19 数据假设。

**图形与 OCR 测试**需要交互桌面及额外数据。为避免发布游戏图像和本机数据，仓库不包含这些输入。完整回归使用 S19 的固定基线，换赛季要同时更新样本、预期值与脚本。

1. 在 `.work/sync-test` 准备固定桌面回归用的 library.json、knowledge.sqlite3 与 img 目录。此目录独立于联网同步测试，保留原始场景以便比较识别结果。
2. 提供 12 张基线图，文件名格式为 `.work/test-{宽度}-{序号}.png`。宽度为 1280、1920、2560，每组序号 0 到 3 依次验证护卫、五杀摇滚、高能流行和非棋盘画面。另需提供 `.work/full-sim.png`。
3. 如需生成 2K 模拟图，在 `.work/research/jinchan-tft-assistant/tests/images` 放入有权使用的 board_ingame、reward_balls、bench_forge、augment_choose 四个 PNG。开发辅助脚本通过 `npm install --prefix .work sharp@0.35.6` 安装图像处理依赖。运行 `node tools/game-2k.cjs`。再用 `./tools/task-fixtures.ps1` 在模拟图上生成左、右、中间任务栏、缩放、数字变化、遮挡和干扰图。它们用于测试 OCR 和去重，不能代替当前客户端实拍。样本齐全时 `./tools/build-rust.ps1 -Test -CheckOnly` 会自动执行这两步并跑离线识别测试，不会覆盖正在使用的程序。
4. 关闭助手，在可用的 2560 × 1440 桌面运行 `./tools/build-rust.ps1 -Test -Smoke`。每次在 `.work/temp/buddy-test-*` 新建空目录，包括测试专用的 WebView 和接口配置。验证使用当次生成的报告、图片与阵容库。成功后将报告和图片复制到 `.work/smoke/`，再移除当次临时目录。失败时控制台会给出保留目录，可以运行 `node tests/verify.cjs <目录>` 定位失败的断言。不要把之前的成功报告当成本次结果。

**PC 客户端回放**　单独运行 `cargo test --release --locked --manifest-path src-tauri/Cargo.toml bench::pc_replay -- --ignored --exact`。在上述资料外，还需本机的 `.work/pc_replay/s12.png`（原生 2560 × 1440，1-2，100 血，花式射手和五杀乐队各 1，倍速按钮可见）与 `.work/pc-reference-2.png`（PC 商店 4-2）。此用例离线核对正常画面切入回放、时间轴遮挡、返回正常商店、重复帧缓存和缩放画面。

同一命令去掉 `--exact` 会一并运行 `bench::pc_replay_playing`。另需 `.work/pc_replay/` 下六张收起时间轴的 2K 备战图。`s22-before.png`、`s22-after.png` 对应第三格塔里克购买前后，金币 15、14，备战席 1、2 名。`s26.png`、`s27.png`、`s35.png`、`s36.png` 分别核对场上和备战席数量 4+5、5+5、7+2、7+5，以及小小英雄遮挡、星级和 3-5 与 3-6 的区别。测试只在本机读图，不控制游戏或调用在线服务。不要提交这些图片。

**商店与合星**　常规 Rust 测试包含 `overlay::rolling_checks` 和 `reader::tracking::tests`，分别核对停手线、重复来牌与买后直接合星。在配齐原生 PC 样本及简体中文 OCR 后运行 `cargo test --release --locked --manifest-path src-tauri/Cargo.toml reader::shop::tests::native_slots_and_async_names -- --ignored --nocapture`。该项只测离线卡槽、缺字补读与过期丢弃，不能代替实战显示延迟。

**单套补载**　设置 `BUDDY_DATATFT_SYNC` 为独立的测试资料目录。用 `cargo test --release --locked --manifest-path src-tauri/Cargo.toml data::datatft::tests::online_guides -- --ignored --nocapture` 同步，确认有内容完整的攻略后，改用 `data::datatft::tests::online_single_guide`。后者在内存移除一段文字，再向 DataTFT 请求这套资料，断言补回时不改站位和其他字段。不要使用安装目录里的个人资料。用 `node tests/season-book.cjs` 和 `node tests/library-sync.cjs` 检查计数、错版本、缺段、重复点击和限流恢复。

**商店快读和本机绘制**　用 `python tools/vision/test_shop_timing.py` 检查重复格、换店、补字、图像复用和过期回执。用 `python tools/vision/shop_timing.py --records 单局.jsonl --budget-ms 100` 汇总启用诊断时保存的本机记录。100 毫秒只作示例，实战是否在下次刷新前提醒仍需独立的录像标注。

**侦察与复盘**　用 `node tests/scouting.cjs` 检查自愿切盘、无效回合、备战倒计时和未知身份。`node tests/position-study.cjs 路径/library.json` 使用本机资料验证六边格、换边与挡路，几何结果不表示实际胜负。用 `node tests/decision.cjs` 和 `node tests/review-settlement.cjs` 验证两种运营目标的花费、反馈和名次补录。

**商店基准与回合评分**　在相同样本目录用 `cargo test --release --locked --manifest-path src-tauri/Cargo.toml reader::shop::benchmark::pc_probe_latency -- --ignored --nocapture --test-threads=1`。比较有无预热卡名模型、冷缓存、同店复读和强制整盘。静帧重复次数只用于测耗时，还要查看缺格、错格和金币。单个局部遮挡样本由内存模拟。

`python -B tools/vision/event_report.py --rounds` 运行三个不计时的合成决定。实录对照用 `--records .work/events.json --out .work/scores.json`，清单示例见[事件评分脚本](../tools/vision/event_report.py)。同局每个机会只算一次，提前标好允许的动作与可见时间窗，分开填写不同版本的实际观测。无观测填空数组，允许动作填空数组表示应保持安静，填 `null` 表示证据不足。同一来源、模式、对局、版本下，同一毫秒的同一观察动作只能归到一个机会。`timely_rate` 统计按时给出正确动作的机会，`clean_rate` 还要求这次机会没有错报、提前报或重复确认。按时纠正过的错格仍会计入误导。两项均用应提醒的机会作分母，无分母则留空。清单不接收玩家名称、截图或原始日志。

**教练回归**　`node tests/coach.cjs` 覆盖阵容分工、装备适配、同行时效、相邻回合失血、当级过渡、解锁留牌、位置去重、二三星预估、买前买后升级缺口、复核条件、智能体调度、关键事件打断和强化原始位置。`tests/verify.cjs` 对同步库中每套阵容构造 5、7、8、9 人口的局势，核对目标归属、可购优先级、停手线和持有张数。`coach::tests` 用回环服务检查首次直接回复、补查、工具兼容和过期取消。`-Test -Smoke` 另检查两轮分析合计 2 + 1 次模型请求、余额变化撤回动作、同局势合并、历史定位，以及 `transition.png` 中的 6 级过渡和换回条件。另核对头像、持有与商店标记、聚焦提示、展开名单、角标边界和模型选牌后的余额。

**决策与复盘测试**　`node tests/coach.cjs` 检查过渡与换人、任务保护、卖牌门槛、散件消耗、卡池版本隔离和站位。桌面测试的 `decisions.png`、`carousel.png`、`review.png` 分别展示追牌与装备、选秀和结算后复盘。`tactics.png` 使用固定棋盘，核对上下场组合、备战席编号、装备合成与接收者、D 牌目标和停手预算。降低下场者识别置信度后，新建议应撤回换人组合。另用合成的对手、选秀、结算、已选强化面板测试中文 OCR。仅用固定假数据验证场景切换，不能据此推断实战识别率。测试包禁止自动启动实时捕获，联调使用回环服务。

**弈子身份**　使用上面的五张备战图（不含购买前）和同目录的 `targets.json`，将本机审核过的弈子模型放在 `.work/models/identity`。运行 `cargo test --release --locked --manifest-path src-tauri/Cargo.toml bench::identity_2k -- --ignored --nocapture` 分别统计场上与备战席的有标注数、认对数、错名数、未标注但输出名字的位置。标注按帧存放回合和各位置的千分比坐标、英雄 ID、星级、备战席索引，身份不确定用 null。标注和图像都不入库。

**教练设置**　桌面测试覆盖「AI 教练」中默认收起的「大模型 API 设置」、运营策略的检索与重复编辑、赛季资料分组与只读分页、独立开关和未保存草稿。切换实时开关不应写入表单中的新地址或密钥。

**多接口**　`-CheckOnly` 检查旧配置迁移、独立的 DPAPI 密钥、切换持久化、过期表单和删除。桌面测试用两个不同端口的回环服务检查添加、切换、连通性和删除，并验证切换后旧的连接测试结果不会覆盖新表单。一个验证测试专用的密钥与模型，另一个拒绝任何鉴权头。模型列表测试覆盖新表单和已保存的密钥、手填和筛选、鼠标与键盘选择、过期结果和失败回退。截图见 `.work/smoke/profiles.png` 和 `.work/smoke/modelPicker.png`。另用 20 秒的模拟等待验证新回合立即复核。

**浮层标记**　`-CheckOnly` 验证 Rig 提案、最终动作不一致时的撤回、原生行列换算、装备接收人、备战席身份和换位时效。用离屏原生窗口在 1280 × 720、2560 × 1440 和 3840 × 2160 核对标记像素、无效落点隐藏和日志撤回。`overlay::marker_checks::preview_mark_tools` 可在 `.work/temp/field-tools/` 导出透明浮层和对应的 AI 置顶。`mark_bench` 测试核对真实格号、星级与换位撤回。`mark_augment` 测试保留空位、同名冲突和重刷撤回。`-Smoke` 通过回环模型调用 `mark_board`，核对教练记录和浮层计划，下一回合不沿用旧标记。另用同一局的四次读盘检查 `mark_shop` 买牌、`mark_board` 临时换人、满进度等待、确认解锁后反向换回。将 WebView 的四份浮层方案交给原生绘制，查看 `.work/smoke/hud-linked.png`。图中商店卡槽和棋子排列为模拟示意，AI 置顶、标记和头像使用实际绘制代码。另有一次直接返回购买动作的回环请求，用于检查本地联动不会额外调用模型。在 2K 测试棋盘注入同一组弈子与标记，检查原生窗口目标格中心像素及日志中的弈子和行列。模拟数据不代表实战精度。

**主窗口外观和对局页**　对照 `main.png` 和 `daylight.png` 检查深浅色，再检查「跟随系统」和手动选择的持久化。核对运营目标及局内提醒与「设置 → 通用」双向同步。测试 `mainPool.png` 的主玩弹窗开合、选阵、收藏与焦点，确认弹窗不重启教练分析。用 `timeline.png`、`match.png` 和 `narrow.png` 核对本轮决策优先、锁定和预算，再从「阵容详情」进入阵容库并返回原对局。

**图标动效**　通过 `node tests/repository.cjs` 检查图标映射、透明通道和尺寸。用鼠标和 Tab 依次移入「对局」「阵容库」「复盘」，应看到双剑分开后交击、翻书和分段升起的图柱。停留时不循环，禁用动效后保留完整静态图标。浅色和深色下都要核对，窄窗关注图标与相邻文字。

**顶部导航**　依次切换「对局」「阵容库」「复盘」，再回到「对局」。只在「对局」显示左侧 AI 教练，另外两页的列表、详情和复盘内容应占用整个工作区。检查窄窗和返回后的滚动位置，确认切页不影响后台识别、AI 置顶和游戏浮层。单独检查切出游戏窗口时按前台规则隐藏提示。

**榜单与自定义阵容**　`node tests/coach.cjs` 检查样本门槛、无码阵容和同出场率顺序。`-Smoke` 逐项核对首页阵容 ID 与全库数量，检查锁定页增删弈子、修改出装、保留原始阶段、仅保存及主动应用到本局。`formationEditor` 以 WebView 指针事件检查 28 个格子的命中、拖入、互换、拖出、装备、跨阶段复制、独立撤销和保存后重开。`formationSplit` 检查九人解锁参考和八人成型组的隔离。手动验收时还应在 800 × 590 窗口用鼠标拖动弈子和装备，检查棋盘、阶段选择和保存按钮能否同时看全。

**锁阵与变阵**　`node tests/lock-offer.cjs` 核对场上与备战席、主 C、成装及专属强化。`node tests/team-choice.cjs` 覆盖换局、忽略、手动记录与过期确认。两项已接入 `node tests/coach.cjs`。桌面回放 `matchLockOffer` 与 `matchPivot` 还检查中文按钮、拒绝后不再追问、换店、预算变化、倒计时和跨局固定。

**阵容码**　`node tests/coach.cjs` 验证分享文字、空标题、换行、重名、多条码、歧义码和自选名单。`-Smoke` 用隔离阵容库模拟剪贴板和游戏详情，检查未开局锁定、旧结果隔离、主 C 调整、名单记忆与删除、主窗口与教练栏同步和换局清除。该测试默认使用模拟 ID，若 `.work/lineup-2k.png` 存在则从图片读取。

单独验证中文 OCR 时，在 `.work/lineup-2k.png` 准备一张 2560 × 1440 的模拟图，包含「S19 阵容详情」标题和从左到右的「凯尔」「凯南」「纳尔」名字。准备好 `.work/sync-test/library.json` 与模拟棋盘 `.work/test-2560-1.png` 后运行 `cargo test --release --locked --manifest-path src-tauri/Cargo.toml bench::lineup_2k -- --ignored --nocapture`。

**任务与留牌**　运行 `node tests/coach.cjs` 核对临时上场、替补、过期读数、缺金与解锁时机。Rust 测试 `temporary_nine_is_checked_separately_from_the_locked_team` 复核解锁计划、可买名单和动作限制。桌面回归同时检查 8/9、满格等结算、明确解锁三种状态。

**隔离桌面**　测试窗口最小化后没有可捕获的客户区。截屏前测试程序会尝试恢复自身窗口，不激活窗口。只有在非活动 Windows 桌面无法提供窗口捕获画面时，才在独立测试进程中设置 `BUDDY_SMOKE_FIXTURE=1`。此时验证窗口尺寸，并用固定的 2K 棋盘图验证读盘、商店分区和原生浮层。报告的 `board.fixture` 会标记为 `true`。该模式不生成窗口截图，不覆盖 Windows Graphics Capture 和前台鼠标命中测试，默认测试仍要求真实抓窗。

**任务与工具回归**　`overlay::mission_checks` 用独立棋盘验证当前任务、商店预览、备战席换人和确认后的换回顺序，同时检查换店、金币不足、卡槽重复、过期消息和 720p 到 4K 的整窗缩放。桌面测试用 `hud-tempo.png` 核对 2-3、5 级、0 金时的过渡牌和下一档利息，再检查来牌、金币和经验变化后的提示。用 `hud-missions.png` 对照 AI 置顶的缩略与详情，`board.hud.missions` 记录场景数。WebView 测试还覆盖旧字号迁移、窗口大小的保存与还原、柯基托腮与举铲、动效开关、主玩排序入口、手动追踪、专项多步换阵和目标不变。完成桌面测试后可运行 `cargo test --release --locked --manifest-path src-tauri/Cargo.toml overlay::mission_checks::preview_mission_steps -- --ignored`，在 `.work/temp/hud-sizes.png` 对比 50%、100% 和 150% 的置顶窗口，使用相同的商店与上场场景。回环服务检查扩展工具注册和按需查询。Rust 单元测试分别核对换人试算、任务比较以及商店提案与最终购买的一致性。

**置顶连续性与结算**　运行 `overlay::continuity::tests` 和 `overlay::control::tests` 核对快速跨窗体边界、刷新时保留抓手及旧建议撤回。使用 `node tests/review-settlement.cjs` 复核同场延迟补录、同时间戳、手动修改和新局隔离。桌面回归检查窄窗的取消、保存和回合选择。Windows 中文 OCR 另用 `settlement_sequence` 测试结算动画与名次顺序，合成画面不替代实战验收。

**AI 置顶与浮层测试**　`cargo test --release --locked --manifest-path src-tauri/Cargo.toml overlay::control::tests` 用屏幕外的原生测试窗口和 `WindowFromPoint` 验证把手命中、文字与留白穿透、拖动旧位置及隐藏后点击归属，不向系统发送鼠标输入。`worker::tests` 检查切窗恢复和商店快读时序。`-Smoke` 检查主界面为教练与阵容两栏、棋盘可收起、截图及单帧按钮已移除、教练栏只有一个图钉，验证与设置页同步、重载后保留布局和显隐偏好、旧版自动小窗设置失效。切换时保留本局状态，同时检查顶部四项读数、消息向下追加、回看与返回底部。`-Test` 在有完整样本时检查 2K 商店首读、重复画面 OCR 次数、买牌后空槽和金币。`-Smoke` 使用独立的 2560 × 1440 客户区验证 AI 置顶（默认 100% 时缩略 401 × 106 像素，详细同宽、按内容调整高度）、玻璃边缘与柯基入口、透明边缘、商店标记尺寸、内嵌字体加载、原生窗口位置、鼠标命中、焦点和隐藏，输出 `.work/smoke/hud.png` 和 `smoke.json` 的 `board.hud`。`hud-focus.png` 对比同一模拟棋盘上鼠标移入前后的详细教练框。正文区域的 `board.hud.alpha` 三次均为 255，`board.hud.rimAlpha` 随移入和移出按半透明、不透明、半透明变化，`dragged` 验证从六点抓手拖到原区域外的位置变化和松手保存。`hud-tempo.png` 使用 WebView 输出的真实结构核对 2-3 到 2-5 的判断。`hud-plans.png` 用测试输入和原生绘图展示缩略与详细模式的原因、取舍和改判时机、换人、分装、D 牌、升级时机、关注头像和悬停名称。单元测试检查切换前后复用原窗口、柯基中心不动、计划不变且隐藏后不再响应。用离屏原生窗口验证负坐标拖动、松手保存、边缘缩放和右键复位。验证拖动不改变缩略或详细偏好，单次按键状态缺失不会提前松手。通过离屏窗口传入模拟坐标，核对不同缩放、头像行距、同一接收人的装备分组、负屏幕坐标、错季清理及移开隐藏。重新加载时验证旧版配色键不再影响单一玻璃样式，其他偏好照常保留。另检查知识库策略目录与搜索、本轮策略匹配、同店旧动作失效以及连续刷新时的停手线。图片只合成测试窗口与程序自己的绘制表面。若测试窗口没有获得前台，离屏检查不会验证命中游戏窗口，此时查看 `foreground` 和 `hitTest`。读图耗时不代表游戏帧率。

**来牌与解锁**　运行 `node tests/coach.cjs` 检查艾希出现后立即买走、失去识别、手动纠错和换局清空。`worker::tests::quick_shop_needs_a_fresh_full_read_in_the_same_slot` 检查错位、过期、对手和回放隔离。`-Smoke` 检查海之歌过渡的解锁记录进入本轮教练上下文，商店证据不计入持有。

**AI 置顶与浮层字体**　`-CheckOnly` 检查两款字体的实际选用、缺字回退、空文本和缓存命中，并在 720p、1080p、1440p 和 2160p 下核对换人、动态任务缺口、读数来源和长标题。`overlay::wing::tests` 用临时图标检查头像裁切、缩放、缓存命中与赛季隔离。`node tests/coach.cjs` 检查上场目标、换人和商店动作对应的头像。`-Smoke` 同时检查 `board.hud.fonts`、`miniFonts` 和 `dockFonts`。更换字体时更新 [字体目录](../ui/fonts/)、原生字体名称、CSS 和 [分发声明](../tools/notices.cjs)。

有上述素材时，`cargo test --release --locked --manifest-path src-tauri/Cargo.toml preview_hud_2k -- --ignored` 在屏幕外创建原生分层窗口，在 `.work/` 生成 `hud-preview-sim.png` 和 `hud-preview-board_ingame.png`。`bench::more::season_boundary` 将模拟的 S19 棋盘换成 S16 羁绊，再遮挡羁绊并恢复原图，检查隔离与自动恢复。

**一图流导入**　`node tests/poster-photo.cjs` 检查图片格式、尺寸与框选，`node tests/poster-draft.cjs` 检查赛季、组队、多人同格、分人口备选、同名另存和写入失败。桌面测试用隔离图鉴生成棋盘，模拟主动粘贴，检查本机预览、AI 二次确认、切换、取消、窄窗、连续点击保存与编辑器。AI 只调用测试回环接口。

可另外用本机实图检查站位和装备。设定两个绝对目录，`BUDDY_POSTER_DATA` 下放测试用 `library.json` 和 `img/`，`BUDDY_POSTER_FIXTURES` 下放原图与 `cases.json`。清单顶层要求 `set`、`version` 与非空 `cases`。每例用 `file` 指定目录内的文件名，按读盘行列顺序填写 `slots`，每格为 `[弈子ID, 行, 列, 星级, 装备ID列表]`，行列从 1 开始，未知星级填 0。另填 `level`、`carry`（可为 `null`）、`lineups` 和 `extras`（均为含 `level` 和 `ids` 的列表，缺省填空数组）。可选 `title` 核对标题，`confirmName` 填一个可读出完整名字的弈子 ID，同时验证单格和一整排的 OCR。请手工核对期望值，原图和清单留在仓库外或 `.work/`。

```powershell
cargo test --release --locked --manifest-path src-tauri/Cargo.toml coach::poster_local::tests::known_examples -- --ignored --exact
```

**自定义阵容文件**　运行 `node tests/roster-file.cjs` 和 `./tools/build-rust.ps1 -CheckOnly`。用合成记录检查多赛季隔离、同目录旧键迁移和模板删除保护。首次成功创建或打开 `profile/rosters.json` 后，检查 `buddyRosterFile1Migrated` 标记。分别用空列表、损坏文件和迁移后移走文件验证旧键都不会回填。已有文件时只核验已登记模板的更正，不额外添加目标目录的模板。另检查手改棋盘、明确清空的出装、收藏和置顶能在重启后保留。

跨目录验收请使用两个隔离测试目录。先在来源目录启动新版生成文件，退出两边，备份目标同名文件，只复制 `profile/rosters.json`。重启目标程序，检查各赛季的记录和模板标记，确认没有混入目标旧阵容，也没有带入来源的主玩固定、接口或复盘。安装包和便携包均不得包含个人阵容文件。

**我的阵容**　普通测试覆盖异季、重复候选、混合界面、说明文字过滤和切源重置。`-Smoke` 使用合成的 `lineupSaved` 事件，核对阶段合并、暗色站位、编辑保护、删除、锁定及教练上下文隔离。桌面测试使用独立配置，避免触碰玩家资料。

- `cargo test --release --locked --manifest-path src-tauri/Cargo.toml bench::archive_target -- --ignored --exact` 需要本机私有的三张 2560 × 1440 对局图 `.work/pick-pc-{0,1,2}.png`，依次为前期、带折叠名单的已应用行和左右分区的后期页。核对连续帧、遮挡隔离、成型与解锁参考分组、装备。WebView 测试另用合成事件验证请求过期、取消、同名不同名单、关闭自动收录和手动覆盖。
- `cargo test --release --locked --manifest-path src-tauri/Cargo.toml bench::archive_pc -- --ignored --exact` 在本地读取 `.work/roster-pc-0.png` 至 `roster-pc-3.png`，依次为 S19「摇滚恶魔·薇恩」前期 4 人、中期 7 人、后期 9 人及后期解锁任务。保留原 1440 高度和两个完整页签，可将裁片按原尺寸放进 2560 × 1440 画布。需要本机 S19 测试库和头像、装备图标。断言包含额外占位、主 C、出装和攻略关键词。
- 在已准备的 S19 测试库、模拟棋盘及 Pillow 环境运行 `python tools/vision/roster_fixtures.py`，再运行 `cargo test --release --locked --manifest-path src-tauri/Cargo.toml bench::archive_2k -- --ignored --exact`。模拟图覆盖姓名行、头像行、页面补充、跨季和普通棋盘。两组均不需要在线服务。不要上传测试图或玩家数据。

**海之歌九五教练**　`node tests/coach.cjs` 和 Rust 共用 [S19 测试数据](../tests/smeech.json)，覆盖参考组分区、过渡、升级预留、备战席路径、解锁证据和十级补位。桌面测试的 `seaBridge.png` 用模拟棋盘检查三步换阵。另检查任务满进度停手、解锁后换回、努努和加里奥补羁绊、十级按来牌换人、攻略检索与重复导入。`seaRoster` 核对已手动调整顺序时的后期页更新和冲突保护。个人阵容文件不作测试夹具。`worker::tests::pc_level_survives_only_a_short_same_round_gap` 检查同回合短缺、超时和切换视角，`heldLevel` 检查主窗口等级提示。另可运行 `cargo test --release --locked --manifest-path src-tauri/Cargo.toml readouts::pc_xp_label -- --ignored`，只核对 `.work/pick-pc-0.png` 可见的 6 级与 20/36 经验。

**原生 PC 版浮层校准**　上面的 `board_ingame` 只用于旧布局回归，`full-sim` 是模拟棋盘。验证 PC 版请用完整客户区，保留顶部回合条、底部商店和左右边缘。运行 `cargo test --release --locked --manifest-path src-tauri/Cargo.toml bench::pc_sample -- --ignored --nocapture` 需要匹配的 S19 模型和四张本地授权图。按 [测试中的数据表](../src-tauri/src/bench.rs) 准备 `.work/pc-reference.png` 和 `pc-reference-1.png` 至 `pc-reference-3.png`，分别覆盖战斗开始、空槽与四张重复牌、五种来牌和相邻重复牌。测试分别检查整盘、经验数字褪色、遮挡己方血量与经验条、清空缓存后的商店快读和连续不变的画面，预览写入同目录的 `hud-pc-reference*.png`。行动文案为测试输入。源图及合成图都不入库。只有局部资料时可用 `preview_pc_shop` 单独检查 `.work/pc-public-0.png` 和 `.work/pc-public-1.png` 两张按测试坐标排好的商店裁片，不能用来推断全屏识别率。

**多分辨率回归**　以下用例在本机离线运行。第一条需要上述 S19 商店样本与模型、`.work/pc_replay/s12.png` 和 `s22-before.png`。第二条需要 `.work/pc-reference-2.png`，以及 `.work/pc_replay/` 中的 `s27.png`、`s35.png` 和 `s36.png`。

```powershell
cargo test --release --locked --manifest-path src-tauri/Cargo.toml bench::pc_resolutions -- --ignored --exact --nocapture
cargo test --release --locked --manifest-path src-tauri/Cargo.toml reader::readouts::low_resolution_xp_needs_matching_gauge -- --ignored --exact
```

[九种布局](../src-tauri/src/bench/resolutions.rs) 包含 2560 × 1440 原图、1280 × 720、1366 × 768、1600 × 900、1694 × 953、1920 × 1080、3840 × 2160 的缩放图，以及 1920 × 1200 上下黑边、3440 × 1440 左右黑边两种居中画面。另用 2301 × 1435 满幅原图防止误裁。核对整盘与独立快读、空槽和重复牌、金币、经验、已选强化及回放隔离。四组经验数字先读清晰画面，再遮住三列笔画，错误读数应留空。这些结果不能外推为各分辨率的实战识别率。

`-Smoke` 另用测试程序自己的窗口展示同一模拟棋盘，在 1366 × 768、1920 × 1200 居中和铺满、2304 × 1080 居中四种布局检查有效区域。正常模式逐像素比较 Windows 图形捕获整盘与商店区域的 RGB，并验证旧范围会被拒绝。检查报告里的 `boardHD`、`boardLetter`、`boardNative`、`boardPillar`。隔离模式只测尺寸和图片裁切，`verified`、`staleRejected` 保持为假。

**单图回放**　在未运行金铲铲搭子时，可通过 `GoldenSpatulaBuddy.exe --preview-stdin` 从标准输入传入一张完整 PNG（原始字节，最多 40 MiB、4000 万像素，写入后关闭流）。仅首次启动时主动传入该参数才读取，复用剪贴板的本地预览，不会改写剪贴板、保存截图或调用模型。常规操作仍使用剪贴板按钮。测试图片须有使用授权，不能提交入库。

仅在明确要用本机真实接口联调且接受费用时，才设置 `GOLDEN_SPATULA_BUDDY_LIVE_PROVIDER_TEST=1` 并单独运行被忽略的 provider_probe。日常检查不要批量运行全部被忽略的测试。

## 发布

每次发布先做[发布与 Issue 核对](#发布与-issue-核对)。将版本变化写入 [更新记录](../CHANGELOG.md) 和 GitHub Release。README 只在通用功能、安装或使用方式变化时更新，保留指向更新记录的链接。

1. 同步修改 [Cargo.toml](../src-tauri/Cargo.toml)、[tauri.conf.json](../src-tauri/tauri.conf.json) 和 [更新记录](../CHANGELOG.md)。执行 `cargo check --manifest-path src-tauri/Cargo.toml`，检查并提交 Cargo.lock。
2. 先在干净工作树执行 `./tools/build-rust.ps1 -Test -Installer`。在干净 Windows 测试账户运行 `./tests/installer.ps1` 对比 beta 安装器和便携包中的文件。
3. 解压 beta 便携包到空目录，确认首次联网能加载阵容与英雄、离线能使用缓存。再运行 `./tools/build-rust.ps1 -Test -Installer -Channel release`。脚本校验版本、原生图标、内嵌音效与语音、模型摘要和 ZIP 每项内容。替换录音后可用 `node tools/verify-sounds.cjs <主程序路径>` 单独核对。核对两份 `.sha256`、Git 状态与更新记录。正式包只用于发布，不在维护者日常使用的安装目录试装。
4. 对已验证的 main 提交创建 `vX.Y.Z` 标签。创建 GitHub Release 草稿，标题只写「金铲铲搭子 X.Y.Z」，功能摘要写在正文。上传 `dist/` 中的 `GoldenSpatulaBuddy-vX.Y.Z-Windows-x64-Setup.exe`、`GoldenSpatulaBuddy-vX.Y.Z-Windows-x64.zip` 和两个同名的 `.sha256` 校验文件。四件齐全后再发布正式版。下载后用 `Get-FileHash -Algorithm SHA256` 复核。核对 `releases/latest` 和 README 下载链接。
5. 下载和校验通过后，从本项目 GitHub Release 的公开 API 取得刚发布版本的 JSON，保存到本机 `.work/release.json`。在主分支执行 `node tools/release-index.cjs --write .work/release.json dist`，核对并提交 [备用版本清单](../updates/latest.json) 和 [备用下载页](../updates/README.md)。用 `node tools/release-index.cjs --check` 确认链接和摘要一致。这里只记录正式版、更新说明、四个附件的永久地址、长度和 SHA-256。不要改动已经发布的标签。推送后核对[公开清单](https://raw.githubusercontent.com/iamKyun/Golden-Spatula-Buddy/main/updates/latest.json)与正式版一致。
6. 按实际发布标签复查 Issue 并处理已修复项。核对[版本待办](../TODO.md)，只归档已随正式版交付的条目，保留未完成项与后续计划。

模型随应用一起发布。如需更新权重，先完成[内置模型验证](VISION.md#更新内置模型)，保留历史附件、校验文件和标签。

### 发布与 Issue 核对

修复已登记的问题时，在提交正文每行写一个 `Refs #编号`，标题照常描述功能变化。避免使用会在默认分支合入时自动关闭 Issue 的关键字。不同会话都从 Git 历史读取修复编号。版本待办只记录交付进度，不维护另一份待关闭的 Issue 清单。

1. 用 GitHub 插件查看已发布的正式版，确定上次正式标签，排除草稿与预发布。使用有完整历史和标签的工作树。打包前执行 `node tools/release-issues.cjs <上次正式标签> <已验证提交的 SHA>`。检查范围不含起点，包含终点。工具会合并标题与正文里的多次引用，也识别旧写法「关联 #编号」和 `ref#编号`。
2. 用 GitHub 插件逐条读取 Issue 和评论。核对提交差异、后续撤销、用户的复现步骤和对应测试，检查有无遗漏编号的修复。单纯提及、部分修复、已回退或还不能验证的条目保持开放。发布说明中链接确认修复的条目。
3. 发布并验证四个附件后，执行 `node tools/release-issues.cjs <上次正式标签> <本次正式标签>`。比对提交 SHA，避免把打包后合入的修复算进本版。再用 GitHub 插件检查最新回复与状态，给已解决且仍开放的 Issue 回复简短的改动、版本和发布链接，按 `completed` 关闭并回读。已有相同版本的回复时跳过留言。重试只处理未完成的步骤。

命令只读取本机历史，可用 `HEAD` 代替提交 SHA 预览。运行 `node tests/release-issues.cjs` 检查编号提取和合并。

[返回首页](../README.md) · [维护指南](MAINTENANCE.md)
