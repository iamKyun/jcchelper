<p align="center">
  <img src="src-tauri/icons/icon.png" width="96" alt="金铲铲搭子柯基骑士">
</p>
<h1 align="center">金铲铲搭子 · Golden Spatula Buddy</h1>
<p align="center">
  <a href="https://github.com/iamKyun/Golden-Spatula-Buddy/releases/latest"><img src="https://img.shields.io/github/v/release/iamKyun/Golden-Spatula-Buddy?display_name=tag&amp;style=flat-square&amp;label=%E6%AD%A3%E5%BC%8F%E7%89%88&amp;color=2785d7" alt="最新正式版"></a>
  <a href="https://github.com/iamKyun/Golden-Spatula-Buddy/actions/workflows/windows.yml?query=branch%3Amain"><img src="https://img.shields.io/github/actions/workflow/status/iamKyun/Golden-Spatula-Buddy/windows.yml?branch=main&amp;style=flat-square&amp;label=Windows%20%E6%9E%84%E5%BB%BA" alt="主分支 Windows 构建"></a>
  <a href="#快速上手"><img src="https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-168578?style=flat-square" alt="Windows 10 / 11 x64"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MITNC--1.0-b77819?style=flat-square" alt="MIT + NO CLAUDE License (MITNC-1.0)"></a>
</p>

<p align="center">
  金铲铲之战 PC 版局内教练，提醒你这轮买谁、换谁、D 到多少金停手。<br>
  <sub>本机识别棋盘和商店 · 实时 AI 可选 · 游戏操作由你完成</sub>
</p>
<p align="center">
  <a href="https://github.com/iamKyun/Golden-Spatula-Buddy/releases/latest"><strong>下载 Windows x64 版</strong></a> ·
  <a href="updates/README.md">备用下载</a> ·
  <a href="#快速上手">快速上手</a> ·
  <a href="#局内怎么用">局内怎么用</a> ·
  <a href="#设置-ai-教练">设置 AI 教练</a> ·
  <a href="CHANGELOG.md">更新记录</a> ·
  <a href="TODO.md">版本计划</a> ·
  <a href="docs/DEVELOPMENT.md">开发指南</a> ·
  <a href="https://github.com/iamKyun/Golden-Spatula-Buddy/issues">问题反馈</a>
</p>

![柯基骑士提示如何解锁史密奇。先买商店第 3 格的永恩，确认他在备战席第 4 格后换下吉格斯。解锁后核对位置和星级，再换回吉格斯。](docs/assets/coach-guide-corgi.svg)

## 快速上手

适用于 Windows 10 / 11 x64，需要 WebView2 和简体中文 OCR。**不配 API Key 也能读盘、选阵、算羁绊和看买牌预算。**

1. 在 [Releases](https://github.com/iamKyun/Golden-Spatula-Buddy/releases/latest) 下载安装包（`-Setup.exe`）。想用便携版就解压整个 ZIP，运行 `GoldenSpatulaBuddy.exe`。
2. 首次启动保持联网，搭子会从 [DataTFT](https://jcc.datatft.com/comps) 同步赛季和阵容数据。两种版本都已内置识别模型，在「设置 → 数据」可以看同步进度和已启用的弈子名单。
3. 到「阵容库」挑几套常玩的阵容，点「加入主玩」。回到「对局」，按你的打法选「均衡」「保前四」或「冲第一」。
4. 点亮 AI 教练旁的「置顶」，进入游戏，露出己方棋盘和商店。读到有效棋盘后，回合栏旁就会出现柯基和本轮建议。

### 这局玩哪套

| 你想怎么选 | 在哪里操作 |
| --- | --- |
| 等来牌再决定 | 保持自动选阵。教练会结合来牌、装备和已选强化，从主玩阵容里挑选。优势明显时，在「本局助手」点「本局锁定」或「继续自动」。 |
| 只玩某一套 | 打开「对局」右上角的「主玩阵容」。开局后点「本局使用」只锁这一局，点「固定主玩」会跨局保留。这里也能调整主玩顺序。 |
| 跟游戏里已应用的阵容走 | 点「识别阵容」，在 30 秒内切回游戏，打开「收藏阵容」。有阶段选项时展开「后期」，等待搭子核对。手头有阵容码时，复制后点「导入码」即可。 |
| 已锁阵，想换方向 | 原阵遇到风险时，先看「本局助手」列出的能留谁、还缺谁和转阵代价。点「改用这套」才会换目标，忽略也能继续原阵。 |
| 从攻略图保存阵容 | 在「阵容库」点「一图流导入」，也可以直接粘贴图片。一张图有多套阵容时先框选一套。核对站位和装备，点「保存阵容」或「继续编辑」。 |
| 看阵容与出装 | 打开「阵容库」，按弈子、别名或羁绊搜索。点「攻略」对照站位读阵容核心、开局条件和前中后期打法。点弈子看技能和出装。「统计」标记的阵容来自对局汇总，可能没有阵容码或站位。 |
| 自己排过渡阵容 | 在「阵容库」点「新建阵容」或「AI 构筑」。前、中、后期可以分别设置站位、主 C、星级和装备。保存后，在同一列表里找带「自定义」标记的卡片。 |

## 局内怎么用

**看 AI 置顶。** 缩略状态先看这轮做什么、花到多少金停。轻点柯基展开，查看血量、连胜连败和经济怎样影响判断。按住柯基拖动，右键复位。大小可在「设置 → 通用」调整到 50%–150%。

**看商店和棋盘。** 金翼皇冠标出主力和关注牌，蓝宝石标出其他目标。看到购物袋旁的「买」字，才是教练建议这轮买的牌。需要盯某张牌时，点英雄头像，在资料里点亮星星。打开 AI 置顶和「棋盘与商店浮层」后，实时 AI 可以把建议直接标在游戏里。青色虚线从要移动的棋子指向落点。「留 3」表示保留备战席第 3 格的棋子。选强化时，看卡片上的「推荐」。

**没看到浮层？** 先看「设置 → 通用 → 棋盘与商店浮层」下方的状态。教练只在前台的己方备战或强化选择画面标出已核对的动作。换店、切窗或进入战斗时会撤回旧标记。对局记录里的「浮层已显示」表示游戏窗口当时确实画出了这条提示。

**以图中解锁史密奇为例。** 先买商店第 3 格的永恩。等搭子读到永恩已经在备战席，再让他换下吉格斯。把吉格斯留在备战席，进度满了也要等游戏结算。确认解锁、看到「换回」标记后，再让吉格斯上场。

**只听关键提醒。** 保持 AI 置顶开启，在「设置 → 通用 → 声音」选择「局内语音」或「局内提示音」。柯基只在置顶显示新动作时提醒你，具体买谁、换谁和停手线看置顶。两项都开时优先播语音，缺少录音时用短音效。锁阵语音和操作音效可以单独开关。四项默认关闭，点「试听」可轮换场景。

读数不对时，回「对局」展开「本局棋盘」核对弈子、羁绊和商店。打完后到「复盘」点选回合，可以对照当时的持牌、金币和建议。没读到名次时，打开这局点「补录名次」。读错了也可以点「更正名次」。本机最多保留 40 局摘要。

## 设置 AI 教练

打开「设置 → AI 教练」，可以直接看知识库里的运营策略。比如搜「连胜」，先看升级能补哪张牌，再决定要不要抢人口。每条策略都可以查看来源。点「编辑策略」选择适用阵容和触发时机，改好的内容会保存在本机的「我的策略」。想查解锁条件、羁绊或装备，打开「赛季资料」按分类查看，也可以直接搜名字。

在「赛季资料 → DataTFT 攻略」可以按阵容或关键词查打法。对局时展开「本阶段攻略」只看当前目标的对应阶段。实时 AI 会参考这一段和开局条件或核心思路。比如攻略建议 4-2 启动，教练仍会核对你选的强化、实际血量、持牌和可用金币，再决定是否花钱。只有统计的阵容不会套用同名攻略。

需要实时 AI 时，再接入模型。

1. 展开「大模型 API 设置」，填写兼容 OpenAI Chat Completions 的接口 URL 和 Key。
2. 点「获取模型」选一个模型，也可以手填模型 ID。思考强度可以先跟随接口默认值。
3. 点「测试连接」，确认可用后点「保存设置」，再打开「实时 AI」。以后可直接在页面顶部开关。测试和实时分析可能产生接口费用。

## 常见问题

- **游戏里看不到提示？** 确认识别没有暂停、置顶已开启，再切回己方棋盘。独占全屏遮挡时可改用无边框全屏。
- **怎么更新？** 识别模型随应用更新。点左下角版本号进入「关于」。安装版下载后点「重启并更新」，便携版点「打开目录」找到 ZIP。更多操作见「设置 → 使用说明」。
- **下载慢或中断？** 首次安装或旧版可用[备用下载](updates/README.md)。如果「设置 → 关于」有「下载源」，可选自动、GitHub、GH-Proxy 或 GHProxy.net。自动模式先直连 GitHub，连接失败或起步过慢时会换源。也可以取消下载，选好线路后重新下载。

搭子是供技术交流的非官方项目。它只看游戏画面，不读写游戏内存，不修改客户端，也不模拟键鼠。**买牌、换人和调整站位都由你在游戏里完成。**

实时游戏画面和本局截图预览只在本机处理。一图流默认在本机识别。排版复杂时可以点「AI 识图」，核对模型和选区再确认发送。所选接口可能收费，请先裁掉个人信息。

[MIT + NO CLAUDE License (MITNC-1.0)](LICENSE) · [第三方组件与数据来源](docs/THIRD_PARTY.md) · [参与贡献](CONTRIBUTING.md)
