# 版本计划与待办

当前正式版见 [GitHub Releases](https://github.com/iamKyun/Golden-Spatula-Buddy/releases/latest)。下一批先完善官方 PC 版，MuMu 和雷电排在 1.5.0。

[更新记录](CHANGELOG.md) · [教练设计与验收](docs/ROADMAP.md) · [识别模型实测](docs/VISION.md) · [反馈问题](https://github.com/iamKyun/Golden-Spatula-Buddy/issues)

## 1.4.x · 官方 PC 版

### 1.4.6 · 开发中

- [ ] **同步体验**　榜单先显示，运营攻略和图标在后台补齐。正文更新时保留棋盘、编辑器和阅读位置。
- [ ] **资料一致性**　同补丁统计变化和更新中断时，重新核对攻略、出装和样本。
- [ ] **商店识别**　减少 720p 下紧凑牌名的漏读，复查重复牌、空格、错误读数和延迟。
- [ ] **置顶拖动**　修复快速松开再按住时的位置保存，检查柯基可见却无法点击的情况。
- [ ] **对局名次**　结算稍晚显示时，短暂没有新画面也能继续核对同一局的名次。

### 下一步验收

- [ ] **置顶与结算**　用真实对局核对快速拖动、切窗、动画过渡和结算名次。没有可靠结算证据时保持未知。
- [ ] **连续 D 牌**　用真实 PC 对局核对换店到首次标记的时间。关闭实时 AI 或网络卡顿时也要赶在下次刷新前提示，合星后及时停追。
- [ ] **局内决策**　复测低血稳血、投资类强化留金、升人口补位和史密奇临时换人。核对 AI 置顶的建议与商店、棋盘、备战席的浮层能一起撤回。
- [ ] **识别表现**　继续收集不同分辨率的实战样本。分开记录漏读、错名、错误合星和提示过晚，优先修会影响买牌、换人和花钱的情况。
- [ ] **发布准备**　确定补丁号，核对版本改动与关联 Issue。验证安装包、便携包、应用内升级及备用下载后按[发布流程](docs/DEVELOPMENT.md#发布)收尾。

### 后续优化，按实测排期

- [ ] **本地模型**　给尚未开放补名的 34 个 S19 身份补实录。优先收集阿卡丽·K/DA 和纳什男爵的画面，目前两者只有模拟训练样本。场上、备战席分别验收，换季按新名单重新核对。
- [ ] **对位与站位**　用实录验证对手换边、前排移动和己方主力受威胁的场景。对位可信时才标出当轮来得及做的一步。

## 1.5.0 · MuMu 和雷电模拟器

**仅规划，暂不开发。** 先支持横屏单开，按[模拟器适配方案](docs/ROADMAP-1.5.0.md)分别验收两款模拟器。

- [ ] 自动定位前台模拟器的游戏画面，排除标题栏、工具栏和黑边。无需手填进程名或每局框选。
- [ ] 连续确认己方对局后再提示。识别手游版商店、棋盘、备战席、装备、强化、羁绊和对手信息。
- [ ] AI 置顶和浮层跟随游戏区域。切窗、缩放、切实例或返回安卓桌面时撤回旧提示，不串局、不代操作。
- [ ] **MuMu**　用实机验证 720p、1080p、2K 显示器、系统缩放、跨屏与全屏切换。
- [ ] **雷电**　独立跑同一组实机用例，记录卡槽偏差、漏读、误提示和延迟。

## 已发布

| 版本 | 主要交付 |
| --- | --- |
| [1.4.5](https://github.com/iamKyun/Golden-Spatula-Buddy/releases/tag/v1.4.5) | 单套补载攻略、专属强化核对、快速拖动修复、对手同侧高星提示和复盘显示记录 |
| [1.4.4](https://github.com/iamKyun/Golden-Spatula-Buddy/releases/tag/v1.4.4) | 同步 DataTFT 分阶段攻略并供教练参考，备战侦察提醒、一图流选图补牌、商店快读和复盘对照 |
| [1.4.3](https://github.com/iamKyun/Golden-Spatula-Buddy/releases/tag/v1.4.3) | 修复 AI 置顶拖动和闪烁、增强商店标记、补录名次、识别模型与备用下载源 |
| [1.4.2](https://github.com/iamKyun/Golden-Spatula-Buddy/releases/tag/v1.4.2) | 五个视觉模型随应用安装，修复[阵容同步一直转圈](https://github.com/iamKyun/Golden-Spatula-Buddy/issues/1) |
| [1.4.1](https://github.com/iamKyun/Golden-Spatula-Buddy/releases/tag/v1.4.1) | DataTFT 阵容与图鉴、阿卡丽形态核对、赛季资料折叠与只读保护 |
| [1.4.0](https://github.com/iamKyun/Golden-Spatula-Buddy/releases/tag/v1.4.0) | 合并阵容库、一图流导入、局势分析、换阵确认和浮层联动 |

更早版本见[更新记录](CHANGELOG.md)。勾选表示已完成该项，是否可下载以 [GitHub Releases](https://github.com/iamKyun/Golden-Spatula-Buddy/releases) 为准。
