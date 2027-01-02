# 本地视觉模型

安装版和便携版都自带五个识别模型及 Windows x64 CPU 运行库。安装程序会写入 `models/builtin/`，使用便携版时请完整解压 ZIP。模型随应用更新，首次联网用于同步赛季和阵容资料。局内识别在本机运行，无需 Python、CUDA 或大模型 API。

## 查看识别能力

- 在「设置 → 数据」查看内置模型状态。展开「弈子身份识别」可按费用查看已启用的弈子。分子是通过核验的身份类别数，分母是当前赛季名单总数。实际命中率要用独立对局测量。
- 同一赛季内，弈子和强化名单分别核对。某个模型缺失、损坏或名录不匹配时，仍可使用其余已核验的模型。若清单、运行库损坏，或赛季不符，整套内置模型都不会加载。修复文件时请重新安装或完整解压便携包。
- 在「对局工具 → 外观校准」查看本次读盘实际加载的模型。模型按需加载，中文补读可能要等遇到难读的卡名才会出现。
- 在「设置 → 关于」检查[应用更新](MAINTENANCE.md#应用更新)。同步阵容资料不会触发训练、下载模型或上传校准样本。

商店卡名和场上身份分别识别。没有列入身份名单的弈子仍可通过外观、文字或购买前后的画面核对。

## 五个模型各看什么

| 任务 | 输入和输出 | 使用限制 |
| --- | --- | --- |
| 棋子定位 | YOLO11n 将完整 16∶9 画面采样到 512 × 288，只输出棋子框 | 不区分赛季、身份、星级或阵营。需要己方绿色血条和暗底复核。重复框、空场、任务面板、战斗和侦察均设防护 |
| 商店卡名 | 赛季 CNN 读取 128 × 32 的二值字形，输出弈子 ID 或未知 | 校验赛季、全部 ID 与名字。置信度或字宽不足时等待补读。单字另核对卡面和赛季费用。商店来牌不计入持有 |
| 中文补读 | RapidOCR 提供的 PP-OCRv4 识别模型读取单行卡名，按模型字典做 CTC 解码 | 完整读盘时最多补两格，按字宽裁剪输入，只接受唯一匹配的多字名称。最近 24 个字形的补读结果在内存中复用，含拒识结果。快读不运行该模型 |
| 已选强化 | 读取己方已选栏的图标，输出可能的强化 ID 组 | 连续确认，共用图标保留歧义。候选卡片不算已选 |
| 弈子身份 | 读取场上和备战席尚未确认身份的弈子裁片 | 仅覆盖部分弈子。复核血条和星级，低置信度留空。不会写入外观校准 |

在宽度 1280 到 1920 像素的 PC 客户区内，本季商店的底色可以否决与费用明显冲突的卡名。只有单字大小和字形都符合要求、两次不同采样的分类结果一致，且同一格底色能印证本季费用时，卡名模型才接受单字。卡面变化后重新核对。底色本身不能确定弈子，未知赛季不套用旧配色。

商店动画的亮点有时会把卡名范围拉到费用栏。常规读取失败后，快读只在已经定位且未裁切的卡槽内复核密集笔画。补读要求两种采样认出同一个名字，字宽与客户区相符，同一格底色也符合该弈子费用。长名字允许中间有一处半字宽的间隔，保留间隔两边的完整笔画。遇到独立文字、上沿截字或底色冲突时放弃补读。依赖底色的结果只复用到当前卡面，不写入通用字形缓存。

商店位置偏移时，整盘与快读按同一组卡框间距和实际像素上沿取字。金币的横向位置跟着卡槽走。能看到卡槽但卡名被画面底部裁掉时，清空旧商店和余额，等待新画面。此时不调用默认位置的补读，也不据此推断已经买牌。

PC 商店的同名弈子先看本格印出的名称。只读到简称时，完整读盘会补读同一张卡的羁绊区。两种阿卡丽都为 5 费，单看费用无法区分。只认当季能唯一确定形态的羁绊，线索冲突或缺失时留空。快读只复核这一格的文字区域是否变化，不另跑羁绊 OCR。依赖羁绊的结果不会进入卡名字形缓存。见[分行识别与回归测试](../src-tauri/src/shop/forms.rs)。

ONNX Runtime 仅使用 CPU。单会话的算子内和算子间线程数均为 1，关闭忙等。会话在读盘线程按需创建，同一个 Reader 内复用。常规整盘定位间隔至少 1.7 秒，一次超过 55 毫秒后下次间隔延长到 4 秒。明确要求重读、首帧和切回游戏可跳过限频。快速刷新只对商店下沿做识别，复用缓存和已加载的小模型。带黑边的窗口还会从同一帧核对边缘。

### 不同画面尺寸的处理

[画面定位](../src-tauri/src/viewport.rs)会核对游戏客户区两侧或上下的黑边。确认有居中黑边时，整盘与商店共用扣除黑边后的有效画面，绘制标记时再加回偏移。原生铺满的宽屏和 16∶10 画面保留原始比例。

商店增强识别适用于有效画面宽度 1280 至 4096 像素。PC 商店定位可靠时，程序会对难辨认的小字和金色卡面尝试重新采样，仍需通过置信度与字宽检查。YOLO11n 定位要求有效画面宽度至少 1280 像素，并且宽高比接近 16∶9。其他比例仍可使用基础血条定位。适配验证范围见[多尺寸测试](DEVELOPMENT.md#测试范围)。

## 复现训练

使用 Windows x64、PowerShell 7、CPython 3.12、已启用 CUDA 的 PyTorch 和匹配的 torchvision。将仓库、基础环境和工作目录放在数据盘。先按[开发与测试](DEVELOPMENT.md)准备 Rust 环境、同步赛季并生成测试素材。训练会占用 GPU，请避开对局。桌面版运行时无需 Python、CUDA 或训练工具。

脚本复用已有 PyTorch 环境，依赖用 `pip --target` 放进隔离目录。基础环境需有 NumPy、Pillow、SciPy、PyYAML、requests、psutil、packaging 和 tqdm。依赖表针对 Windows x64，ORT 运行库和文字模型另有固定摘要。下列命令在仓库根目录运行，将 `$python` 换成实际环境的绝对路径。

```powershell
$python = 'D:\path\to\venv\Scripts\python.exe'
./tools/vision/train.ps1 -Python $python -InstallDependencies
./tools/build-rust.ps1 -Test -CheckOnly
```

1. [训练脚本](../tools/vision/train_board.py)固定[公开金铲铲数据版本](https://huggingface.co/datasets/Carey8175/spatula_s13_yolo_detection/tree/afca42540aca3952b3b7dbf73ee3ac074dd69100)和[基础权重](https://github.com/ultralytics/assets/releases/tag/v8.4.0)，校验 SHA-256。只读取图片和标签，丢弃预增强副本及原始英雄类别。以棋盘中心缩略图的平均像素差分组，组内不跨集合。相似度分组无法保证所有图片都来自不同对局。
2. [卡名训练](../tools/vision/train_names.py)使用本地同步的 [DataTFT](https://jcc.datatft.com/database) 名单和系统字体合成不同大小、粗细、模糊程度的字图。加入非英雄文字作为拒识类。训练和测试使用不同字体文件，均不分发字库。
3. [定位评估](../tools/vision/eval_board.py)从压缩包读留出集的原图，用导出的 ONNX 评估。报告在 `.work/ml/board-eval.json` 和 `.work/ml/names-eval.json`，划分在 `.work/ml/board/split.json`。核对误检、漏检和耗时后，退出正在运行的客户端，再将验证过的文件装入本机。

```powershell
./tools/vision/train.ps1 -Python $python -VerifyOnly -Deploy
```

`-VerifyOnly` 不重训，重跑棋子定位评估并安装本地测试模型。`-Deploy` 另写入本机 `GoldenSpatulaBuddy/models/vision`，不会替换内置模型。再次训练同一数据用 `-ReuseSplit`。只更新卡名可在已有定位权重和测试集时加 `-NamesOnly`，可用 `-Library` 指定同步文件。其他实验请选 `.work` 下全新目录并传入 `-Work`。所有命令都要保留原有第三方许可。

## PC 已选强化图标

已选强化图标 CNN 随应用安装。未能确认时可在「对局工具 → 强化 → 本局已选」按名称补记。模型只在己方备战、有回合和商店定位的 PC 画面里查找蓝色已选强化栏，有效画面的宽高比需接近 16∶9，高度需为 720 至 2880 像素。每次只读取一至三格，缩成 24 × 24 的 RGB 图标后在本机分类。切到侦察、战斗、回放或强化选择页时不沿用这次读数。商店快读不会触发此模型或下载。连胜连败另看商店上方火苗颜色与数字，读不到时保持未知。

### 获取与训练

训练仅用本地赛季库对应的 [DataTFT](https://jcc.datatft.com/database) 与[腾讯官方图鉴](https://jcc.qq.com/ingame/#/view-buff-mode19s20-l3)公开图标。先同步赛季资料并按上文准备 Python 环境。首次同步会下载官网版本表、图鉴和 PNG，训练脚本只补本地缺失的图标。旧库的强化记录如果没有 `icon`，先重新同步。

```powershell
$library = 'GoldenSpatulaBuddy/data/library.json'
$official = '.work/ml/qq19/catalog.json'
& $python tools/vision/official_catalog.py --library $library --work .work/ml/qq19 --reference .work/ml/augments/catalog.json
./tools/vision/train.ps1 -Python $python -Library $library -AugmentsOnly -OfficialAugmentCatalog $official
```

官网模式号、本地赛季与官网页面赛季字样分别保存。对照同版的 ID、名称、等级和规则文本后，再核对官方图标域名、文件名和摘要。保留本地独有条目，相同图案归在同一输出组，同一强化有两种图案则训练到同一组。训练输入中没有对局帧、录像、个人笔记或识别记录。资料、图标、训练检查点和外部样本均留在 `.work/`，不提交、不随包分发。

### 离线复验

训练后 `.work/ml/augments/` 中有本地图标清单、缓存、权重和 `eval.json`。首次生成本地图标清单后，用 `--offline` 据缓存补全两边图标的比较结果。用 `--verify` 只读复验官方清单、图标和对照报告。需要离线重训时再运行第三条，缺图即停。复验同一份缓存需保持赛季库、工作目录和 `--reference` 一致。

```powershell
& $python tools/vision/official_catalog.py --library $library --reference .work/ml/augments/catalog.json --offline
& $python tools/vision/official_catalog.py --library $library --reference .work/ml/augments/catalog.json --verify
./tools/vision/train.ps1 -Python $python -Library $library -AugmentsOnly -OfficialAugmentCatalog $official -AugmentsOffline
```

本地测试安装目录为 `.work/models/augments/`。常规测试检查名单、同图多级、低置信度和文件损坏。带 `--ignored` 的测试另需对应的 `.work/sync-test/library.json`、匹配的本地测试运行库、原生 PC 图、公开对照图和本机录像缩略图。投资系列的裁片测试从 `.work/ml/augment-checks/` 读取 `investment-0610.jpg`、`investment-0700.jpg`、`investment-2479.jpg`、`investment-2515.jpg`、`investment-2533.jpg`、`investment-2569.jpg`、`investment-2587.jpg`。这些 640 × 360 样本按测试帧号命名，原始录像与来源编号留在本机。缺少外部样本时请分开报告已运行的项目。

```powershell
cargo test --release --locked --offline --manifest-path src-tauri/Cargo.toml reader::vision::augment_icons
cargo test --release --locked --offline --manifest-path src-tauri/Cargo.toml pc_augments -- --ignored --nocapture
cargo test --release --locked --offline --manifest-path src-tauri/Cargo.toml bench::pc_sample -- --ignored --nocapture
```

在模式 19、资料版本 19.2d 的一次对照中，本地 368 条强化有 364 条通过官网核实，4 条保留本地版本。原始像素不同的 6 个官方版本均参与训练，其中一个缩到训练尺寸后与本地图案相同。298 个图标组里有 242 组只对应一个 ID，另有 56 组对应多个 ID。模型还保留一个拒识类。

下表按同一批训练图标合成不同扰动的测试图，阈值均为 0.99。`eval.json` 记录 PyTorch 训练检查点。CPU ONNX 复验时，首批有两张图的分数跨过阈值。三次接收结果均未发现错报，低分样本保留未知。

| 推理方式与测试种子 | 合成图总数 | 其中负样本 | 接收总数 |
| --- | ---: | ---: | ---: |
| PyTorch 82041 | 16,384 | 1,357 | 13,659 |
| ONNX 82041 | 16,384 | 1,357 | 13,661 |
| ONNX 92754 | 16,384 | 1,410 | 13,581 |

两批 ONNX 测试里，投资系列分别接收 39／45 和 46／51 张正样本。官网的「投资+」与「投资++」使用同一个 PNG，图标得分再高也只能确认系列。七个未参与训练的同一段录像缩略图裁片都返回这一候选组。测试直接裁取了已知位置，不能据此判断整盘能否找到投资图标或能否区分等级。

原生 PC 测试另用三张备战图和一张战斗图，外加两张公开对照图和遮挡回归。三张备战图中的三格均识别为预期图标组，未覆盖所有强化或所有分辨率。合成测试和少量录像不足以推算全赛季实战准确率。

### 独立模型调试与恢复

单独调试时，使用隔离的测试目录，把审核过的 `augments.json` 和 `augments.onnx` 一起放入 `models/augments/`。同模式训练可用 `-Deploy` 写入这两个文件。手动模型只能复用核验通过的运行库。内置模型优先，调试时请勿直接修改安装目录。

程序按需核对格式、赛季、完整强化 ID 与名称、分组顺序、重复项、权重摘要、输出形状和分数。缺模型或校验失败时跳过图标识别。低置信度的格子留空，后续格子保留原位置。同图多级会保留所有候选，需结合已确认的选择。结束独立调试后，退出程序，成对还原此前备份的清单和权重并重启。

## PC 场上与备战席弈子分类

本次内置模型对 S19 名单中的 **60 / 94** 个身份开放补名。可在「设置 → 数据 → 弈子身份识别」按费用查看。旧模型的 22 个类别中，标为伊莉丝的 27 张训练裁片实际都是希瓦娜。按模型摘要停用该项后保留 21 类。本次另外开放 39 类，包括用更正后的样本重新训练的伊莉丝。补充网络需要分别通过各类别的置信度门槛并认成同一个身份。原分类器有结果时，两个补充网络一致认成另一名弈子且各自置信度都达到 99% 才撤回该次模型补名。不会改填另一个名字，也不改文字、购买记录或校准已经确认的身份。

真实训练裁片来自 25 组录像，覆盖 92 个条目。另有 5,640 张模拟裁片，仅用于训练。阿卡丽·K/DA 和纳什男爵暂时只有模拟训练材料，其他未开放的 32 个条目也还缺少足够的核对证据。商店卡名、文字、购买前后变化和外观校准独立于这个数字。

[停用记录](../src-tauri/season-rules.json)按赛季和模型摘要查找，核对编号与名称。命中时保留未知，不改成希瓦娜，也不递补第二名。模型原始输出和文件摘要保持不变。

定位框回答哪里有弈子，弈子 CNN 只给有己方血条、星级有效且仍未知的位置补名字。它复用 `pieces.rs` 的 40 × 48 RGB 裁片，在文字、校准和跟踪之后运行。已确认的身份不会被覆盖。战斗、侦察和商店快读时不运行，跳过任务面板遮挡和只靠定位框恢复的位置。宽度达到 2400 像素的 PC 画面，对场上裁片向右下各平移一个采样点，备战席保留原取样位置。模型输出不会录入校准样本，置信度低于跟踪继承和卖牌门槛。

### S19 身份模型离线对照

同一批测试裁片共 1,953 张，来自 6 组录像。验证另用 9 组。以下同时保留抽查前后的结果。未知位置可能是弈子，输出名字需要单独核实。

| 核对范围 | 旧模型 | 本次模型 |
| --- | ---: | ---: |
| 原始标注中认对的身份 | 486 / 1,713 | 951 / 1,713 |
| 原始标注中给错的名字 | 3 | 1 |
| 原标未知却报出名字 | 3 / 240 | 12 / 240 |
| 补标后场上认对 | 285 / 1,256 | 606 / 1,256 |
| 补标后备战席认对 | 204 / 469 | 357 / 469 |
| 补标后仍为未知却报出名字 | 0 / 228 | 0 / 228 |

模型冻结后复核了上述 12 张原标未知的裁片。补标前后共用同一批画面。加入冲突检查后，3 次错名中有 2 次改为留空，另 1 次把佐伊认成塔里克。本次启用的 60 类中有 52 类在测试时同时出现场上和备战席，8 类的测试样本少于 5 张。辛德拉 3 张均未认对，需要另补录像。

另在 17 段录像的 794 帧上用原生读盘对照。4,182 个有名字的场上和备战席位置中，正确补名从 868 个增至 1,767 个，错名从 6 次减至 1 次。与未检查冲突的同版模型相比，正确补名数保持不变，少了 5 次错名。连续帧可能包含同一枚弈子。旧标注缺少完整对局编号、视角和近重复分组，多个模型也共用过留出集。这些结果只衡量现有样本，不能推算整局识别率。

冻结冲突检查条件后，另取[一段公开对局](https://www.huya.com/video/play/1135504260.html)的 17 帧己方画面。按来源、整局和图像内容检查，未与训练、验证或原测试材料重合。初标有 131 个已知位置，备战席的凯隐在三处误标为奥拉夫，另漏标八处佐伊。按武器外观、前后帧与参考图复核后，场上正确补名 43 / 83，备战席 40 / 56，3 处遮挡仍留空。开启和关闭冲突检查都补对 83 处，开启后另有一处把金克丝认成芸阿娜的结果改为留空。初标、复核不能计作两组样本。

### 查看每个弈子缺哪些样本

名录是赛季身份对照表，只有训练集里带有明确名字的弈子才有分类输出。未知裁片不会自动产生新类别。商店卡面和头像也不能替代棋盘上的实物裁片。

在下方命令中指定本机标注文件。可选 `-IdentityModel` 核对已有模型与赛季名单，不提供时只检查数据。命令复用训练前的裁片尺寸、分组与重复检查，不训练或改写模型。

```powershell
./tools/vision/train.ps1 -Python $python -IdentityRecords .work/ml/ident19/records.json -IdentityCoverage -IdentityModel .work/models/identity
```

查看 `.work/ml/identity-coverage/coverage.md` 和同目录的 `coverage.json`。每行按训练、验证、测试三组列出场上与备战席裁片数和去重录像数。优先补齐缺少正样本的类别和缺失视角。已知对手画面不计入己方覆盖，旧记录的未知视角单列计数。覆盖表不包含文件路径和录像标识。训练与上线还需要独立验证和事件回放。

「重播核对」按真实裁片的 `time`（秒）和位置比较画面。两段录像需要在两个相隔至少一分钟的时刻各自出现四个以上相似位置，顺序一致且时间间隔相差不超过三分钟，才会列出核对线索。每个位置只与同区相互最相似的裁片配对，不读模型判断或弈子名。结果只标记录序号，不更改分组。缺时间戳的记录无法参与这项检查。

如果确认同一局在不同日期重播，给相关录像填相同的 `session`、`game` 或 `cluster`，按完整分组隔离后重新检查。若训练和留出集重叠，先排除泄漏再评估。未列出的录像仍需核实来源。

### 用本地透明参考图补充训练

先准备有权使用的本机透明 PNG。画布保留统一视野和相对尺寸，同一弈子的多张图来自不同实际观察角度。不要用头像、商店卡面、验证或测试录像制作参考图。清单的 `set` 取自本机赛季库，`roster` 是完整有序名单的摘要，与 `classifiers.fingerprint` 一致。每个 `heroes` 条目填写本季 `id`、`name` 和相对清单的 `views` 文件数组。只列有参考图的弈子即可。

```json
{"set":19,"roster":"替换为本机名单的 SHA-256","heroes":[{"id":"1554","name":"凯南","views":["views/front.png","views/side.png"]}]}
```

```powershell
$lib = 'GoldenSpatulaBuddy/data/library.json'
$dir = '.work/ml/ident19'
./tools/vision/train.ps1 -Python $python -Library $lib -IdentityViews "$dir/views.json" -IdentityRecords "$dir/records.json" -IdentityOutput "$dir/mixed.json"
./tools/vision/train.ps1 -Python $python -Library $lib -IdentityRecords "$dir/mixed.json" -IdentityCoverage
./tools/vision/train.ps1 -Python $python -Library $lib -IdentityRecords "$dir/mixed.json" -IdentityTrial views01 -IdentityRecipe wide-ema -IdentitySyntheticPercent 30
```

脚本在标注文件旁新建清单和同名目录，用程序绘制的场地、阴影和备战席背景生成 40 × 48 裁片。程序只读本机素材，保留原文件。模拟行必须标 `"synthetic": true`，只允许用于命名试验的训练集，不记录真实视角或对局。模拟样本占抽样权重的 1% 到 50%，默认 30%。真实数据必须同时有已知身份和拒识样本。覆盖表分列模拟数量，实战统计只数来自录像的裁片。用同一批独立录像比较增益，缺少独立正例的类别仍标为未验证。模拟覆盖不能代替场上、备战席和整局的验收。

### 准备与训练

1. 使用有权处理的 PC 客户端画面。确认赛季、回合条、键鼠提示与商店位置，排除手游和其他游戏。按整段录像划分训练、验证和测试，尽量把同一场对局或连续切片归入同一组。保留来源、时间点和标注依据，禁止将原始画面放进仓库。
2. 生成与程序相同的血条下方裁片，场上高为客户区的 12.1%，备战席为 11.6%，宽均为 5.6%，上边界在血条下方 1% 屏高处。按像素中心取样，保存为宽 40、高 48 的 PNG。可用 [DINOv2-small](https://huggingface.co/facebook/dinov2-small) 辅助归类，人工检查外观、形态和错分。聚类结果属于弱标注，不能替代游戏内确认。
3. 将裁片和 `records.json` 放在 `.work/ml/ident19/`。文件是 JSON 数组，示例行如下。路径相对标注文件，`zone` 的 `f` 和 `b` 分别代表场上和备战席，`label` 使用该赛季英雄 ID 字符串或拒识类 `?`。三个集合用 `train`、`valid`、`test` 区分。

```json
[{"source":"recording-01","time":90,"path":"raw/0001.png","zone":"b","label":"1554","split":"train"}]
```

4. 在项目根目录用文中同一 Python 环境运行以下命令。试验时加 `-IdentityTrial trial01`，模型写到 `.work/ml/identity-trials/trial01`，不覆盖同名试验。试验仍检查所有裁片的组别与冲突，只对验证集评分。可用 `-IdentityRecipe wide-ema -IdentitySeed 3186 -IdentityEpochs 84` 对照加宽网络、提高稀有类别与拒识类采样权重并对参数做指数移动平均的方案。报告记录训练方案、随机种子和最佳轮次。实验权重不能直接替换发布包。选定候选后用下方的独立评估命令复测。此模式只训练弈子模型，默认双线程 CPU。可选 `-IdentityDevice cuda`，开游戏时避免占用游戏显卡。

```powershell
./tools/vision/train.ps1 -Python $python -IdentityRecords .work/ml/ident19/records.json -IdentityEpochs 54
```

[训练入口](../tools/vision/train_identity.py)检查来源、重复与冲突、名单和图像尺寸，用验证集选择权重和拒识阈值，再用 CPU ONNX Runtime 评估。默认输出在 `.work/ml/identity`。检查 `metrics.json` 时区分有标注位置数、正确、错报和留空。拒识类也可能有遗漏标注，弱标注成绩不能代表全赛季命中率。

### 候选模型和现有模型同场复测

同一场直播拆出的几段录像或转载视频用相同的匿名场次编号 `session`。新标注请带上匿名整局编号 `game`、近重复分组 `cluster` 与视角 `view`（`own`、`opponent` 或 `unknown`）。同一场次、录像、整局、近重复组和相同像素不得分到不同集合。场次、整局或近重复组相同的录像合并计数，即使各段文件名不同。旧样本缺视角时只计入未知组。己方训练拒绝明确标为对手的裁片，对手画面只作独立复测。不要将旧模型的输出当成真值。

要在已有识别结果上补充新弈子，可以把原始训练目录传给 [补充识别试验](../tools/vision/identity_supplement.py)。旧目录需有审核过的权重、ONNX、名单和带录像划分的训练报告。内置模型不附带私人训练记录。

```powershell
./tools/vision/train.ps1 -Python $python -Library $lib -IdentityRecords .work/ml/ident19/records.json -IdentityTrial extra01 -IdentityBase .work/ml/identity -IdentityRecipe wide-ema -BalanceZones
```

试验先核对原有录像的训练、验证和测试分组。默认保留原模型仍启用的名字，只有空缺位置可以补名。停用类别的概率归入未知，其他类别的概率保持不变。新分类器只有按相同标准重新通过验证，才可独立补回这个名字。报告的 `supplement.withdrawn_primary_labels` 记录从原模型撤下的类别。

新名字至少要在两段训练录像中出现，合计八个不同画面，近重复组只计一次。模拟图不计入这个数。每个新名字从 99% 起单独选择阈值，场上和备战席各自至少要有两组独立验证录像补对名字，两个区域都没有新增错报，才会进入候选名单。导出后再用 CPU 逐个位置核对原结果和新增命中。报告中的 `supplement.validation_recordings_by_zone` 列出每个新增身份在场上和备战席通过验证的录像组数。同时保存可编辑权重 `identity.safetensors`，保留训练过但尚未开放的类别顺序。脚本从权重和赛季名单重建两组分类器，逐项检查类别映射、拒识阈值和重新导出的 ONNX 文件。这些门槛用于筛选候选，能否发布还要看留出录像、整盘回放、运行耗时和实战检查。

给上面的命令加 `-IdentityStability`，可在选定权重后复查裁片稍有偏移时的误认。只在命名试验中搭配 `-IdentityBase` 使用。脚本对每个验证位置做八个方向的一像素平移、两次小幅缩放和两次对比度变化。若新分类器把已知弈子判成另一个新身份且置信度达到 99%，就从候选中撤下这个输出类别。未核实名字的位置只能提高门槛或淘汰类别。变换图不计入命中数和独立录像组，也不参加训练。导出的 CPU 模型会重跑这些变换，结果写在 `supplement.stability`。实战每个位置仍只推理一次。

如果两个试验容易认错不同的弈子，可以让它们相互核对。用同一份标注清单、原模型和赛季库先训练两份不同的补名试验。下面以 `extra01` 和 `extra02` 为例，生成第三份独立候选。

```powershell
./tools/vision/train.ps1 -Python $python -Library $lib -IdentityRecords .work/ml/ident19/records.json -IdentityBase .work/ml/identity -IdentityAgreement extra01,extra02 -IdentityTrial pair01
```

程序核对两份试验的样本清单摘要、原模型、身份顺序、可编辑权重和导出文件。相同权重不能重复使用。两边认出同一名弈子时取较低置信度，意见不合时留空。用验证集重新选定可用类别和阈值，自动跑完十二种画面变换。默认保留原分类器的结果。报告的 `parents` 保存两个输入的训练参数与文件摘要。两个分支在同一个 ONNX 会话中运行，会增加 CPU 开销，需复测整盘耗时。建议组合常规和加宽网络。导出后先核对桌面端的 2 MiB 模型限制，超过限制的组合不能进入评估。合并过程不使用留出集，也不会发布模型。

在双模型试验上增加 `-IdentityCheckConflicts`，可以复核原模型的高置信度误认。两票必须指向同一个非未知身份且较低的分数也达到 99%。意见冲突只允许原结果变为未知，不开放额外身份。验证集上每个被撤回的位置都必须有独立标注且与两票一致。导出的 ONNX 若漏撤、额外撤回、改名或改动原有正确结果，验证失败。`supplement.primary_abstained` 记录验证集被撤回的数量。旧权重不启用该检查。

可选的 `-BalanceZones` 只调整同一类内部场上和备战席的抽样权重，输出到独立的 `.work/ml/identity-balanced/`。在训练前固定样本划分、标签和随机种子。每轮只在验证集上选择权重和拒识阈值。没有可用阈值、全部拒识或仍有误认的轮次不参加比较。候选报告的 `validation_by_id` 分开记录每个弈子在场上和备战席的识别结果，未知样本单列。最后才给选定的模型运行留出测试。用错例修改过模型后须准备新的留出录像。

```powershell
$common = @{
  Python = $python
  IdentityRecords = '.work/ml/ident19/records.json'
  Library = '.work/sync-test/library.json'
}
./tools/vision/train.ps1 @common -EvaluateIdentity -IdentityModel .work/models/identity
./tools/vision/train.ps1 @common -BalanceZones
./tools/vision/train.ps1 @common -EvaluateIdentity -IdentityModel .work/ml/identity-balanced -CompareReport .work/ml/identity-eval/identity.json
python -B tools/vision/test_identity_report.py
python -B tools/vision/test_identity_coverage.py
```

[离线报告](../tools/vision/eval_identity.py)保存在工作目录的 `identity-eval/<模型目录名>.json`，按场上、备战席、视角与英雄 ID 拆分。三项比率均保留分子和分母。分母为零表示未验证。已标明但模型没覆盖的英雄仍算漏认或报错。待复核项只写标注文件中的零起始序号与身份 ID。模型文件、名单或阈值无效时拒绝评测。覆盖报告和评测都按当前赛季规则排除停用的身份，在 `withdrawn_ids` 标出编号。计算置信度时保留完整输出列，停用项得分最高时留空。对比须使用相同的标注、留出裁片和名单。

按录像 `source`、对局 `game` 和近重复组 `cluster` 隔离训练、验证和留出样本。用 `view` 区分己方（`own`）、对手（`opponent`）和未知（`unknown`）。旧标注缺少分组或视角时，报告明确保留未知。己方模型的训练清单不能混入对手画面。只有验证或留出样本中出现的身份不能据此新增为可识别类别。

场上与备战席都要有独立正负例。分别检查认对数、把一名弈子错报成另一名的次数、给负例报出名字的次数。按两区和各视角逐项核对，任何一项退步都不通过。对比报告的 `paired` 按原标注行逐个配对，列出新增命中、丢失的正确名字、新增错名和新增未核实名字。即使合计分数上升，出现新的误判或丢失原有命中也不会通过。至少一项改善，才进入整盘回放验证。还要检查关键牌是否有样本、实际买入和合星确认、错误切盘以及提示时机。这里的命令不会安装、打包或登记模型。

### 查看每个弈子的补名结果

新的补名试验通过导出核验后，`metrics.json` 中的 `supplement.screening` 会列出整个赛季名单。`counts` 统计各项原因，`by_id` 按弈子 ID 记录首个未通过的条件。下面以 `pair01` 为例，按实际试验名称和弈子 ID 查询。

```powershell
$report = Get-Content .work/ml/identity-trials/pair01/metrics.json -Raw -Encoding utf8 | ConvertFrom-Json
$report.supplement.screening.counts
$report.supplement.screening.by_id.'1550'
```

- `primary` 表示沿用原模型。`accepted` 表示候选通过本轮筛选，仍须独立验收。
- `no_real_training`、`training_groups`、`training_frames` 分别表示没有有效实拍训练样本、独立录像不足两组、去重后不足八帧。模拟图不计数。
- `validation_positions`、`validation_groups` 表示验证正例不足四个位置，或场上、备战席有一侧不足两组。`primary_reserved` 表示原模型保留部分位置后，剩余位置不足。对照 `validation_groups` 和 `available_groups` 可看出缺哪一侧。
- `prediction_positions`、`prediction_groups` 表示最高分选对名字的位置或分区组数不足。`below_threshold`、`threshold_groups` 表示达到起始阈值的正确结果不足。`validation_conflicts` 表示提高阈值仍无法兼顾零错报和两区覆盖。`missing_output` 表示分类器缺少该类别的输出。
- `stress_named`、`stress_unknown` 表示扰动后出现高分错名，或给未核实位置报出名字导致阈值无法通过。可对照 `gate_before_stress` 与 `gate` 检查压力测试是否抬高了入选门槛。

筛选统计只用训练集与验证集，不包含录像名、文件路径或留出集结果。

### 本机验证和回退

先把审核过的 `identity.json` 和 `identity.onnx` 放到 `.work/models/identity/`，保留匹配的 `.work/models/vision/`。按[开发与测试](DEVELOPMENT.md)准备回放，再运行下列命令，分别检查原生 2K 完整流程与十个位置的推理耗时。计时包括小图解码和预处理，不含抓屏、OCR 和画面渲染。

```powershell
cargo test --release --locked --manifest-path src-tauri/Cargo.toml identity_ -- --ignored --nocapture --test-threads=1
```

对照候选时保留原模型目录。2K 回放同时运行原模型和候选，按同帧血条、格子和裁片核对原有名字是否保留，分别报告新增命中与尚待核对的名字。只在测试进程中设置 `BUDDY_IDENTITY_TRIAL`，值为上面 `-IdentityTrial` 的名称。测试从 `.work/ml/identity-trials/` 的对应子目录读取两份文件，复核名单、摘要和输出形状。候选缺失或校验失败时测试报错。普通构建不读取这个变量。

```powershell
$previous = $env:BUDDY_IDENTITY_TRIAL
try {
    $env:BUDDY_IDENTITY_TRIAL = 'trial01'
    cargo test --release --locked --manifest-path src-tauri/Cargo.toml identity_ -- --ignored --nocapture --test-threads=1
} finally {
    $env:BUDDY_IDENTITY_TRIAL = $previous
}
```

要比较整盘耗时，保留候选变量，把测试名换成 `compare_board_latency`。它用 `.work/sync-test` 的赛季资料、三张 PC 备战图和五张回放图，交替运行两个已预热的读盘器。每次清空身份裁片缓存，核对商店、棋子位置和星级一致后，各统计 80 次强制读盘。P50 和 P95 包括画面解析与本机 OCR，不包括抓屏、文件解码和绘制。重复计时的图片只算八张样本。

同一候选也可运行 `pc_probe_latency` 和下文的 `pc_shop_sequence`，两者都检查商店快读没有调用弈子身份识别。对照身份模型时清空 `BUDDY_NAME_TRIAL`，单独测试小字号补读时再打开。

另有[带标注的棋盘对照](../src-tauri/src/identity_replay.rs)。保留上面的候选变量，测试名换成 `paired_board_names`。它使用 `.work/datatft-test` 的赛季库、原有模型和 `.work/ml/identity-replay/` 中的本机去标识化棋盘与 `labels.json`。保留原始分辨率，遮住棋盘外的身份、聊天和直播区域。每个标注依次为血条中央的原图横坐标、上沿纵坐标、场上或备战席、弈子编号。无法核实的名字填 `?`。

```json
{"set":19,"frames":[{"file":"board-01.png","labels":[[901,425,"f","1554"],[605,693,"b","?"]]}]}
```

多批样本可按录像分目录存放。例如将另一场录像和标注放入 `identity-replay/game02/`，运行测试前设置 `$env:BUDDY_IDENTITY_REPLAY = 'game02'`。用完清除该变量即可重新读取顶层样本。测试输出 `identity_by_label`，按标注编号列出场上、备战席两组识别计数。原模型的错名与未核实名字看 `baseline`，候选新增的看 `review`，星级读数与标注不一致看 `badge`。日志只列从 1 开始的帧序号、标注序号及核对结果，两个模型相同的错误只列一次。`?` 表示未核实的位置。星级试算只看分区汇总。

### 区分旧回放回归与新增验收

同一局的初标、复核、转码与切片只能算一组。把两份模型用过的标注清单都传给[来源核对工具](../tools/vision/replay_sources.py)。`labels.json` 里的 `source`、`session`、`game`、`cluster` 分别是匿名录像、场次、整局和近重复组编号，与原清单使用相同的编号规则。整批相同的字段可以写在顶层，不同的按帧填写。

```json
{"set":19,"source":"rec-08","session":"live-03","game":"match-12","view":"own","frames":[{"cluster":"scene-41","file":"board-01.png","labels":[[901,425,"f","1554"]]}]}
```

用 `view` 标注核实过的视角。己方填 `own`，对手填 `opponent`。未标明或无法核实的记为 `unknown`，不计入己方。己方与对手分别验收，同局切换视角仍属同组。

```powershell
$base = '.work/ml/identity-replay'
& $python -B tools/vision/replay_sources.py --records .work/ml/ident19/records.json --records .work/ml/ident19/expanded.json --previous "$base/game01/labels.json" --require-independent own "$base/game02/labels.json" "$base/game03/labels.json"
```

传入所有用过的原生回放，每份加一个 `--previous`。首次验收没有旧回放时可省略。只输出匿名批次号、计数和核对结果。

- **回归**　默认检查 `separate`。与训练、验证或同次提交的其他批次同组、共享完整画面或裁片时失败。即使通过，也可能是用过的测试回放。
- **新增验收**　加 `--require-independent own`，对手单独用 `--require-independent opponent`。每批都须满足 `independent` 且 `independent_view` 与请求一致。缺分组、未知或混合视角、复用既有测试组或像素、本批重复画面、整套标注裁片重复以及疑似近重画面都会拦截。按 `recordings` 统计关联录像组，连续帧不增加组数。
- **定位原因**　`views` 与 `missing_groups` 分别统计视角和分组缺失。`linked_to_test`、`known_test_pixels`、`known_test_frames` 分别表示命中旧测试组、裁片和整帧。`repeated_frames`、`repeated_views` 是同批重复整帧和重复标注裁片集合。`similar_frames` 用棋盘中部缩略图筛查轻微转码或缩放，命中时回看原录像。

历史回放缺少录像编号时，仍可通过 `--previous` 比对已有像素和剩余分组。`history.missing_source` 与 `history.missing_groups` 会标出此类记录的帧数。新批次必须填写真实的匿名来源。工具只能对照已传入的记录，未登记的同局片段、换裁切或重压缩仍可能漏检。发布前须人工核对录制来源与时间线。对照过模型的回放留作回归，不能换名后再算新样本。

可以在每帧加入和标注逐项对应的 `stars` 数组。用 1 到 3 标出目视核对的星级，无法辨认填 0。测试会单独统计已读错星级的位置。对原先没有读出星级的位置，额外试算补对星级后能多认对几名、又会认错几名。试算使用独立缓存，不改变模型对照结果或真实读盘。

要核对冻结的星级模型，可在上述身份对照测试中加设 `$env:BUDDY_BADGE_TRIAL = 'star01'`。这个名字对应 `-BadgeRecords` 训练和评测时的实验目录。每帧必须有 `stars`，支持 1280 × 720、1920 × 1080 和 2560 × 1440。测试从检测到的血条截取徽标，只补读原先星级和名字都空缺的位置。另行记录补对的星级、同时认对星级和身份的位置、冲突与无法核对的新增结果。试算结束后清除变量。构建、打包和实战读盘都不读取这份候选。

有星级标注的回放还会按原有模型、候选身份模型和可选的星级模型分别统计合星条件。每帧每个弈子只算一次。用原生置顶窗口的持牌核对逻辑试算「如果再来一张，能否升到两星或三星」，并逐一核对参与合星的位置。缺标注单列，不假设商店有牌、余额足够或玩家已经购买。同一局的连续帧可能对应同一次机会，计数不能当作实际买入或提示次数。

未标注区域出现新名字或补出了星级，或新增结果与标注冲突、无法验证时，对照测试会报错。请独立补充标注或另采整局样本，不能把模型猜测写回标注。

只想定位漏标的血条时，可在本机离线运行 `paired_board_names` 前设 `$env:BUDDY_REVIEW_UNLABELLED = '1'`。额外的 `unlabelled` 行只显示帧序号、场上或备战席，以及按千分比表示的血条位置，不显示候选姓名。按原图宽高换算坐标，由另一人核对相邻画面。完成后用 `Remove-Item Env:BUDDY_REVIEW_UNLABELLED` 清除。保留原始标注和初次评测，补标复测单独记录，不计作新录像。

两份模型共用定位和星级结果。场上、备战席分别列出没找到血条、未读出星级、已认对和新增误认的位置数。未标注区域的新增名字单独计数，不能按误判或命中计算。这个测试不包含场景判断、跟踪、买入确认或局内时延。


记录两组测试的场上和备战席命中数、错名数、未标注位置的输出数以及 CPU 用时。即使测试命令通过，任何区域出现更多错名、更多未经确认的输出或更少命中，都要先查明原因。

单独调试时可将 `identity.json` 与 `identity.onnx` 放入隔离测试目录的 `models/identity/`。程序优先加载已通过校验的内置模型。读盘时核对格式、赛季、整份名单、类别顺序及权重摘要，通过已验证的视觉运行库按需加载，一次只用一个 CPU 线程，缓存最近 48 个精确裁片的结果。手动目录与内置模型相互独立。原始训练检查点、录像、标注和测试目录禁止上传。

## 离线实验

[场景](../tools/vision/train_scenes.py)和[星级](../tools/vision/train_badges.py)独立训练，均不写入客户端的模型目录。每个新实验换一个 `-Experiment` 名称，沿用已安装的训练依赖，产物保存在 `.work/ml/experiments/<名称>/`。只用自己有权处理的匿名素材。以下示例的三个阶段需要按顺序单独执行，中间先核对标注。

训练结束后冻结阈值、模型与权重，留出评测只做一次。[评测保护](../tools/vision/frozen_run.py)在开始前核对摘要并占用报告文件名，防止两个进程重复评测。若写报告时中断，先确认进程已退出。只有正式报告缺失、`.pending` 文件可解析且与对应的 `.sha256` 一致，才能去掉 `.pending` 后缀恢复报告。其他情况请恢复已验证的备份，或改用新的独立留出集。

### 场景切换

清单是 UTF-8 JSON，包含 `schema: 1`、标注版本 `label_version` 和 `rows` 数组。只接收脱敏后的 128 × 64 RGB PNG。按左上、右上、左下、右下放四张 64 × 32 局部图，依次是返回己方按钮、阶段指示、回放控件和右栏高亮边缘。最后一张只留左右各 8 列，中央 48 列涂黑。下例是一条记录的结构。

```json
{"source":"clip-01","game":"g-01","cluster":"n-01","path":"001.png","ms":1200,"width":2560,"height":1440,"split":"train","origin":"native","reviewed":true,"baseline":false,"view":"own","phase":"prep","mode":"live","visibility":"clear"}
```

- `source`、`game`、`cluster` 分别是录像、整局和近重复组的匿名编号，不能跨集合。时间从录像开始算，宽高记录原图。来源分 `native`、`letterbox`、`scaled`、`synthetic`。
- `reviewed` 标记是否已核对，`baseline` 是原规则是否撤回。视角、阶段、模式依次用 `own/opponent`、`prep/combat`、`live/replay`，都允许 `unknown`。可见性分 `clear`、`transition`、`covered`。
- `prepare` 先检查来源隔离与分组覆盖，`fit` 仅以训练和验证集选择模型与阈值。冻结后才用 `evaluate` 检查留出集的漏撤、误撤和撤回时机。模拟和原生分开报告。候选最多建议撤回，不能解除回放隔离或恢复己方提示。

```powershell
$scene = @{Python=$python; SceneRecords='.work/ml/scene-data/records.json'; Experiment='scene-01'}
./tools/vision/train.ps1 @scene -Step prepare
./tools/vision/train.ps1 @scene -Step fit
./tools/vision/train.ps1 @scene -Step evaluate
```

### 星级徽标

使用身份标注清单的录像来源与分组。每个 `raw/<来源>-<帧>-<序号>.png` 对应一张 `views/` 下的同名 JPG。按下表核对原生尺寸。训练只取左上角的徽标区域，统一缩放至 40 × 26。颜色规则在原尺寸下对照。报告按分辨率、场上和备战席分开统计，不能用一档的成绩代替其他尺寸。身份小图里没有完整徽标。

| 游戏画面 | 场上裁片 | 备战席裁片 | 血条上沿偏移 |
| --- | --- | --- | --- |
| 1280 × 720 | 83 × 100 | 83 × 96 | 6 像素 |
| 1920 × 1080 | 127 × 150 | 127 × 145 | 10 像素 |
| 2560 × 1440 | 169 × 201 | 169 × 194 | 13 像素 |

```powershell
$badge = @{Python=$python; BadgeRecords='.work/ml/ident19/records.json'; Experiment='badge-01'}
./tools/vision/train.ps1 @badge -Step prepare
# 只看 train 和 valid 拼图，填写 badges/labels.json
./tools/vision/train.ps1 @badge -Step fit
# 冻结后再看 test 拼图并补齐留出标注
./tools/vision/train.ps1 @badge -Step evaluate
```

PC 端在 1280 × 720 和 1920 × 1080 下额外核对单箭头、银色菱形和金色双箭头。伤害数字挡住银色上缘与色带时，颜色冲突就保留位置，星级待核对。仅凭金色边缘不认三星。其他尺寸沿用原判定。这里不加载实验星级模型。

压缩可能让一星色带只剩一个混色像素。常规识别没有结果时，先要求完整血条和上下边缘通过检查，再核对铜色尖角、中间凹口、金属条和暗边。有银色、金色反例或疑似双箭头就放弃补读。仅靠这组轮廓补出一星时，身份模型的分数还须达到 0.99995 且满足模型自己的门槛，缓存命中也要复核。这是模型分数阈值，不能换算成实战准确率。

每个集合单独从 0 编号。星级 `star` 填 1、2、3，不可辨或无弈子填 0，未核实留空。核对来源 `reviewer` 区分 `human` 与 `assistant-visual`。离线裁片只用色带规则做对照。整盘回放另用原生血条和徽章轮廓核验。真实拒识、模拟遮挡、场上、备战席分别验收，缺少独立正例就标未验证。星标判断还需通过整盘定位、持牌和升星时序核验。

## 如何判断效果

- 压缩包中实际可用原图 177 张，训练 149 张共 1,994 个框，验证 19 张共 217 个框，留出测试 9 张 2560 × 1440 图片共 116 个框。部分画面包含视频字幕和黑边。40 轮微调后的导出模型在留出集上命中 92 个框，误检 11 个，漏检 24 个。置信度阈值 0.48，NMS 阈值 0.45，匹配 IoU 至少 0.50。运行时补漏还要求置信度至少 0.62 和己方血条。
- 本次 S19 卡名模型用 10,751 张合成字图训练 24 轮。1,504 张已知名测试字图中，最高分分类正确 1,367 张。加上 288 张负样本，按 0.995 分数阈值接收 1,187 张，其中 1 张错误。应用再做字宽和长度筛选。合成指标不能替代游戏实测。
- Rust 的 `local_models_2k` 验证真实 DLL 加载、名单变更、模拟五格和部分遮挡、无己方血条时拒绝补框。需准备本地测试模型与对应素材。另在不含模型的隔离测试目录运行同一套样本做对照。
- 游戏帧率需要在同一分辨率、画质和场景下分别测量关闭助手、普通识别和增强识别的游戏帧时间。单次推理耗时不代表游戏掉帧。现有测试未验证 S19 实战的三维英雄分类或游戏帧率。

## 小字号卡名训练

只训练候选卡名模型时，指定当前赛季库和未使用过的试验名。下面的命令复用本机 Python 环境。没有可用 GPU 时把 `cuda` 改为 `cpu`。

```powershell
./tools/vision/train.ps1 -Python $python -NameTrial small01 -NameDevice cuda -Library .work/datatft-test/library.json
```

[训练脚本](../tools/vision/train_shop_names.py)先将字形缩到游戏中的像素高度，再模拟模糊、亮度和压缩，按快读的两种取样方式生成输入。使用独立字体评估小、中、大三档，分开报告拒识样本和判错数量。结果、可编辑权重、ONNX 和完整名单写入 `.work/ml/name-trials/small01/`。导出后用 CPU 复核图和原网络的输出。合成字形的分数只用于训练对照，不能代替录像验证。该命令不安装模型，不覆盖已有试验和内置模型。

## PC 商店连续快读

在仓库根目录准备 `.work/datatft-test/library.json`、本季测试模型目录 `.work/models/vision` 和一段脱敏素材。每段使用独立的 `.work/ml/shop-replay/<片段名>/` 目录。PNG 只保留游戏客户区从 `floor(高度 × 0.73)` 开始的下沿，原宽不变。遮掉无关内容，保留卡框、金币和五个完整卡位。首帧须能定位商店，后面可包含拖牌、卖牌和遮挡。按原始采样顺序写同目录的 `labels.json`，例如下列三帧。

```json
{
  "set": 19,
  "width": 1920,
  "height": 1080,
  "frames": [
    {"file":"001.png","ms":0,"gold":52,"slots":["1563","1563","","3558","4550"]},
    {"file":"002.png","ms":65,"gold":null,"slots":["1563","?","","3558","4550"]},
    {"file":"003.png","ms":130,"gold":null,"slots":null}
  ]
}
```

时间戳按毫秒严格递增。弈子 ID 须在当季名单内。空字符串代表核实的空槽，问号表示单格无法核对，整排被挡时将 `slots` 设成 `null`。读不清金币也填 `null`，不能用前一帧余额补齐。

```powershell
$env:BUDDY_SHOP_REPLAY = 'shop01'
cargo test --manifest-path src-tauri/Cargo.toml --release pc_shop_sequence -- --ignored --nocapture
```

只在本机测试进程加载。首帧预热小模型后清空快读结果，整段禁用异步补读。每次同格新出现的卡牌记一次，持续出现的相同牌不重复累计，换槽或重新露出会重新计数。报告区分首帧命中、130 毫秒内命中、完整五格、缺读、误读、未核对槽位有结果和整排遮挡后的残留。时间按素材时间戳计算，`cpu_p95_us` 只统计本机快读调用。游戏中从来牌到标记显示的时间要另外核对绘制回执。设置 `BUDDY_SHOP_TRACE=1` 可在本机逐项核对读数变化。素材和日志不提交。

连续回放和独立截图都将未标注格次的读数 `unverified` 分为卡名 `unverified_named` 和空槽 `unverified_empty`。拖牌时会短暂露出空槽，两项都不计作读对。连续回放还会把相邻读数放到同一份模拟棋盘和备战席上核对扣款。持牌不变时不允许确认购买。此项检查没有观测真实购买或合星。

### 卡槽和金币位置

PC 版先找商店顶边和四道分隔线，核对相邻卡槽的间距。常规范围找不到整排时再小幅扩大搜索。右移且底边被裁去的宽屏商店用实测卡距还原卡高，卡名、形态、空槽和 OCR 补读共用这套位置。缺少分隔线时不推算第五格。发牌时紧贴上沿的文字须由两种不同的字形取样方式读出相同结果。

金币只占很小的区域。整盘和快读每帧从相同的商店下沿读取余额，避免细小笔画的变化被整片缓存过滤。能定位卡框时排除硬币、连胜图案和光标。没有卡框时只核对旧布局的居中数字，位置、字形或明暗阈值不一致就留空。余额本身不能证明买牌或合星。

## 商店独立截图与模型对照

离散截图使用同一份 `labels.json` 格式和下沿裁片，首张允许被遮挡。每张都重新定位商店，清空快读缓存。定位失败时仍按实际快读逻辑走固定格回退。原图时间戳只作记录，不计算首次来牌、130 毫秒内命中或购买。不要把同一局的截图、连续片段或重复裁片分别放进调参与留出集。

以下命令使用同一批截图对比原模型、候选补位和候选单独替换。将 `shop01` 和 `small01` 换成本机试验名。验证连续换店时，将测试名改为 `pc_shop_sequence`，并改用按时间连续采样的素材。

```powershell
$env:BUDDY_SHOP_REPLAY = 'shop01'
$test = 'pc_shop_snapshots'
Remove-Item Env:BUDDY_NAME_TRIAL,Env:BUDDY_NAME_MODE -ErrorAction SilentlyContinue
try {
  cargo test --manifest-path src-tauri/Cargo.toml --release $test -- --ignored --nocapture
  $env:BUDDY_NAME_TRIAL = 'small01'
  cargo test --manifest-path src-tauri/Cargo.toml --release $test -- --ignored --nocapture
  $env:BUDDY_NAME_MODE = 'replace'
  cargo test --manifest-path src-tauri/Cargo.toml --release $test -- --ignored --nocapture
} finally {
  Remove-Item Env:BUDDY_SHOP_REPLAY,Env:BUDDY_NAME_TRIAL,Env:BUDDY_NAME_MODE -ErrorAction SilentlyContinue
}
```

仅本机测试进程支持这些选项。候选先核对摘要、有序赛季名单和输出维度。未指定候选时输出 `baseline`。指定候选后默认 `fill`，只补读原模型未接收且顶部笔画未截断的卡名。`replace` 在测试进程内仅用候选，保留相同的卡槽、费用、字宽和单字复核规则。两种模式都不会修改安装文件。

独立截图每行 `snapshot` 后输出 JSON，按片段 `group`、从 1 开始的 `frame` 和 `file` 对照五格标注 `expected` 与结果 `got`。空字符串表示已核实空槽，`?` 表示未知，整排遮挡时 `expected` 为 `null`。汇总行 `snapshots` 分开统计以下项目。

- 有牌格的正确、误读与漏读分别为 `correct`、`wrong`、`missing`。误认空槽的 `false_empty` 已计入 `wrong`。空槽单列在 `vacant` 及其子项。
- `complete` 只统计五格都能核对的截图，`exact` 要求五格和空槽全部一致。`unknown` 和 `unverified` 分别统计未知格及其中有读数的格数。`covered` 和 `covered_read` 按整排遮挡帧及其中仍有读数的帧计。
- 每张图的 `expectedGold` 和 `gold` 分别为人工核实的金币和实际读数。汇总用 `gold_labels`、`gold_missing`、`gold_wrong` 分开统计标注、漏读和误读。`gold_unverified` 表示没有金币标注却读出了数字，需单独核对。0 金是有效读数，遮挡或动画中无法核实的金币填 `null`。
- `no_rail` 统计全部未定位帧，`no_rail_visible` 排除整排遮挡，`no_rail_correct` 统计未定位时仍正确认出的有牌格。离散对照即使有误读也输出完整报告，测试正常退出不代表通过发布验收。

### 小字号商店离线对照

用 6 组独立截图和 14 段连续换店录像分别比较原版本、卡框校准和卡名分类器。独立截图每张重新定位，连续段沿用真实快读缓存。校准范围和贴边检查参考过这些材料，适合做回归检查。下表统计可核对的读数。

| 500 张截图 | 原版本 | 校准与小字号模型 |
| --- | ---: | ---: |
| 读对卡名 | 937 / 1,703 | 1,645 / 1,703 |
| 确认空槽 | 154 / 361 | 226 / 361 |
| 五格全部符合 | 98 / 408 | 268 / 408 |
| 读对金币 | 297 / 403 | 349 / 403 |
| 金币误读 / 留空 | 58 / 48 | 0 / 54 |

只调整卡框和位置时读对 1,377 个卡名，配合小字号模型后读对 1,588 个。继续校正贴边位置并排除亮点后，五费卡从 51 / 96 增至 82 / 96。两端未出现已标注卡名误读，80 张遮挡截图均无残留。未标明余额的画面中仍有 3 次报数，需单独核对。

连续录像共 3,756 帧。17,051 个有标注的格次中，正确读数从 11,259 个增至 16,330 个。增加 5,072 个，原先读对的 1 个格次改为等待。817 次连续出现的目标牌中，第一帧命中从 499 次增至 765 次，130 毫秒内从 513 次增至 773 次。已核对的格次没有错名。334 帧整排遮挡时没有残留。

另有 17 个未标注格次读到了空槽，未报出卡名。其中 13 帧连续读到同一个空槽，不能据此推断买下了这张牌。3,341 帧有金币标注，其中 52 帧留空，没有误读。另有 2 帧无金币标注但读出了数字。以上时间按录像采样点计算，未包含采集、绘制和玩家实际操作。

另外用两组各 31 张原图模拟商店上下偏移，含部分故意移出画面的卡名。806 张派生图里，4,017 个已标注卡槽中读对的从 1,268 个增至 2,335 个，金币正确读数从 183 次增至 479 次。未出现新增误读或原先正确的读数丢失。原图已用于校准，派生图只检查位置变化，不计作新增实战样本。

### 小字号与单字补读复测

这轮只改读图规则。原来的分类器没认出卡名时，核对分隔线、笔画范围和卡面费用，再用两种采样复核。单字两次分类置信度都要达到 0.9995，多字为 0.995。无可靠框线且卡名混入上方亮光时留空。Windows 后台补字另有一次性核对，只有同一格白字掩码仍然完全一致才接收。以下对照只测快读，关闭了异步补字。

两次构建使用同一份 S19 发行权重。先核对 `models/builtin/names.onnx` 与试验目录 `hud-lowres01` 的 SHA256 相同，两者均为 `9B7E52EB3249BB7595BE1F6B8BE496E16A6CABD3E3300EA972271F09064E6A25`。按上面的候选对照命令设置 `BUDDY_NAME_TRIAL=hud-lowres01` 和 `BUDDY_NAME_MODE=replace`，用同一份赛季库和脱敏材料，在修改前后分别运行 release 测试。仅使用本机 `models/vision` 的默认权重可能得到不同结果。

| 连续回放 `pc_shop_sequence` | 修改前 | 修改后 |
| --- | ---: | ---: |
| 正确格次，含已核实空槽 | 16,330 / 17,051 | 16,387 / 17,051 |
| 五格全部正确 | 2,724 / 3,363 | 2,775 / 3,363 |
| 同一格出现一张牌的首帧命中 | 765 / 817 | 770 / 817 |
| 在 130 毫秒内命中 | 773 / 817 | 778 / 817 |

连续回放共 14 段、3,756 帧，使用 `flow27-c2`、`sale27-c2`、9 段 `review28-*` 和 3 段 `short27-*`。两轮均无已标注卡名误读，334 帧整排遮挡均无残留。17 个未标注格次识别为空槽，未计入正确数。

再用 `pc_shop_snapshots` 对 22 组、5,061 帧逐帧重新定位。将上面的 `flow27-c2` 换成 `flow27-c2trim`，并加入 6 组 `sample38-*` 和 2 组 `geometric51-*`。19,235 个有牌格中，正确数从 17,106 增至 17,163。原有 4 次错名均改为留空，原先读对的格次没有丢失。未标注格次另有 1 个卡名和 15 个空槽。该组复用了连续录像，也含模拟偏移图，两组分数不能相加。

14 段共增加 126 次卡名小模型推理，9 段未触发补读。另关掉计数，按原版、改后、改后、原版顺序串行重放 3 段。新增推理最集中的金色单字片段 `review28-e131`，每帧快读 CPU P95 从 2.19–2.28 毫秒升至 2.62–2.81 毫秒。`flow27-c2` 和 `review28-d545` 改后分别为 1.88–1.97 和 2.37–2.42 毫秒。时间仅覆盖本机快读调用，采集、异步补字、浮层绘制和玩家操作均未计入。

### 720p 连续来牌补读

当两个字框吻合且卡面费用一致，常规读法仍没认出 1280–1366 像素宽画面中的紧凑多字牌名时，按像素中心重采样到 23 像素高。近邻和三次卷积两种结果须一致，沿用原有卡名置信度、字宽和费用检查。未更换模型。按上节相同的发行权重、14 段连续录像和 22 组离散截图对照。

| 1280 × 720，6 段共 1,785 帧 | 调整前 | 调整后 |
| --- | ---: | ---: |
| 已标注的有牌格次 | 6,820 / 7,217 | 6,882 / 7,217 |
| 同一格连续出现同一张牌，首帧读对 | 263 / 302 | 269 / 302 |
| 130 毫秒内读对 | 268 / 302 | 274 / 302 |
| 整段没有认出 | 28 / 302 | 24 / 302 |

其余 8 段为 1920 × 1080，读数不变。14 段合计读对 16,449 / 17,051 个已标注格次，含空槽。817 次连续来牌中，776 次首帧读对，784 次在 130 毫秒内读对。22 组离散截图的有牌格次从 17,163 / 19,235 提升到 17,218 / 19,235。两组均无已标注卡名误读、原有正确格次丢失或遮挡残留。离散截图仍有 1 个未标注格次报出卡名。两套材料有重叠，只用于回归。

连续回放增加 252 次卡名推理。按原版、改后、改后、原版串行复测，`review28-g4531` 每帧快读 CPU P95 从 2.53–2.61 毫秒增至约 3.01 毫秒，`short27-316` 从 3.03–3.06 毫秒增至 3.38–3.40 毫秒。首帧和 130 毫秒按录像采样点计算，不含采集、异步补字或浮层显示。没有 2K、4K 的连续录像真值或真实购买、合星标签。

补读参数只用开发侧合成字体样本选择。冻结后另用 3 种字体生成 10,170 个去重字形。6,185 个有牌样本仅多认出 1 个，原有 1 次错名和 3,985 个非弈子词中的 4 次误报未增加。没有独立来源的新实拍留出集，不据此推算其他画风或分辨率的准确率。

## 本机 2K 回放对照

用同一个 release 测试程序、相同的 2560 × 1440 素材和隔离的数据目录，按基础、增强、增强、基础的顺序各跑两组。基础目录没有附加模型。下表为两轮的耗时范围，单位为毫秒。强制重读会跳过限频，游戏正常运行时按画面变化和时间间隔触发。

| 测试项 | 基础识别 | 加载识别模型 |
| --- | ---: | ---: |
| 模拟商店的五格首次变化，每轮 1 次 | 7.01–7.23 | 1.49–1.53 |
| 商店不变，每轮 100 次取平均 | 0.091–0.101 | 0.092–0.093 |
| 仅商店交替变化的完整读盘，每轮 18 次取平均 | 8.58–8.89 | 9.06–9.08 |
| 轮换三张棋盘的常规读盘，每轮 18 次取平均 | 82.12–83.23 | 84.12–84.73 |
| 强制重读完整棋盘，每轮 18 次取平均 | 94.20–125.57 | 123.27–126.71 |

在一张公开画面缩放到 2K 后，单次棋子定位的 15 次平均耗时为 28.8 毫秒。正常画面识别到 8 枚棋子。在同一张图上人为遮挡部分血条后，血条路径单独检出 0 枚，结合模型恢复 6 枚，均与原位置对应。该结果只描述这组实验。

## 更新内置模型

在仓库根目录指定审核过的本机训练目录。`-CheckVision` 只在内存中核验已有文件。`-PackageVision` 在 `.work/vision-candidates/review-*/models/builtin/` 生成独立候选目录，不覆盖项目或应用中的模型。两种方式都需要提前备好训练产物、对应源码和本地依赖。

```powershell
$models = @{
  Python = $python
  IdentityModel = '.work/ml/identity-trials/s19-guard61'
  AugmentModel = '.work/ml/hex19/official'
  NameModel = '.work/ml/name-trials/hud-lowres01'
}
./tools/vision/train.ps1 @models -CheckVision
./tools/vision/train.ps1 @models -PackageVision
```

商店模型逐项核对卡名与赛季 ID，保留正式 `names.json`。使用 `source/names.safetensors` 在 CPU 恢复分类器，逐字节比对重新导出的 ONNX，再用字形和空白输入对比结果。旧版独立下载包使用冻结的摘要，不能混用新旧权重。

1. 在隔离目录完成训练、独立回放和实战验证。比较新旧模型的错报、漏认、未核实输出与 CPU 耗时。只使用已审核的权重和来源，候选试验保留在 `.work/`。
2. 按[模型说明](../models/builtin/README.md)复核适用赛季、完整弈子名单、强化图标组、类别顺序和拒识阈值。同步变更对应的 ONNX、标签文件及摘要。更换 CPU 运行库时还需更新 [vision.rs](../src-tauri/src/vision.rs) 中的固定摘要。
3. 保留[第三方许可](THIRD_PARTY.md)。把对应训练脚本、可编辑权重与上游源码放进 `models/builtin/source.zip`，按模型说明还原并验证。不可带入私人目录、原始检查点、标注、游戏截图或录像。
4. 更新 [manifest.json](../models/builtin/manifest.json) 中各文件的 SHA-256。当前目录共 18 个文件，包含清单本身。文件增减时同步修改 [Get-BuddyBuiltinNames](../tools/fixtures.ps1) 和相应测试。清单编译进主程序，修改后需要重新构建。
5. 运行[内置模型测试](DEVELOPMENT.md#内置模型测试)，确认安装版和便携版都能离线加载，再按[应用发布流程](DEVELOPMENT.md#发布)发布。旧客户端使用的 [index.json](../tools/vision/index.json) 和历史附件保持不变。新版只发布应用安装包、便携包与两份校验文件。

## 排查加载问题

- **文件缺失或损坏**　退出搭子，重新运行同版安装程序，或把同版便携包完整解压到程序目录。只替换主程序可能让清单和模型不匹配。
- **赛季资料不匹配**　在「设置 → 数据」同步阵容资料。若仍不匹配，到「关于」检查新版。期间可继续使用血条定位、Windows 中文 OCR、字形缓存和 MobileNetV3 外观校准。
- **旧目录还在**　程序不再读取或删除旧版自动下载的 `models/vision-auto/` 缓存。升级、卸载都会保留手动安装的 `models/vision/`、`models/identity/` 和 `models/augments/`。这些目录与内置文件隔离，无需手动合并。
