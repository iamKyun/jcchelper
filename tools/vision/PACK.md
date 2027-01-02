# 金铲铲搭子内置识别模型 · S19

适用于金铲铲搭子 Windows x64。安装版和便携版都带有五个 CPU 模型和 Windows x64 推理运行库。程序在本机识别棋子位置、商店卡名、中文文字、已选强化图标和部分弈子的身份。模型随应用更新。首次同步赛季资料仍需联网。

「设置 → 数据」显示与当前赛季名单核对通过的识别能力。打开「对局工具 → 外观校准」可查看本局实际加载的模型。遮挡、缩放和赛季变动都可能影响结果。

## 局内识别范围

- 已选强化图标模型训练时使用 368 条强化，按图案分为 298 组。只启用和当前赛季资料核对通过的图标组。相同图案可能对应不同等级，例如投资+和投资++。缺少其他证据时只认系列，可在「对局工具 → 强化 → 本局已选」补记。未确认的三选一不会直接当作已选强化。
- 商店卡名模型区分当季 94 个条目。卡槽来自游戏画面的边框和间距。小字、同名形态和遮挡需要额外核对，不确定就等下一帧。
- 场上与备战席的弈子身份模型可为本季 94 个条目中的 60 个补名。「设置 → 数据」可以展开查看当前启用的名单。只在己方备战阶段、血条和星级已确认且身份未知时使用。其他位置仍由外观、文字和购买前后的变化核对。模型可能漏认或误认，低置信度会留空，结果不写入外观校准。

## 内容和许可

- `board.onnx` 和 `source/board.safetensors` 为 iamKyun 在 2026 年基于 [Ultralytics YOLO11n](https://github.com/ultralytics/assets/releases/tag/v8.4.0) 微调的棋子定位模型，按 GNU AGPL-3.0 分发。原模型与框架版权归 Ultralytics 及其贡献者。改动包括合并为单一棋子类别、微调、导出 512 × 288 ONNX 和清理路径元数据。模型只给出位置，不能区分英雄身份和阵营。详见 `AGPL-3.0.txt` 和 [上游许可说明](https://www.ultralytics.com/license)。
- 定位训练使用 [Carey8175 的 S13 标注数据](https://huggingface.co/datasets/Carey8175/spatula_s13_yolo_detection/tree/afca42540aca3952b3b7dbf73ee3ac074dd69100)，数据卡标注 Apache-2.0。训练时去除预增强副本及英雄类别。包内没有该数据集或玩家截图。
- `names.onnx` 是使用 94 条 S19 弈子名的合成字图训练的商店卡名分类器。`names.json` 仅含赛季、ID 与卡名映射，名单来自 DataJ 历史资料。卡名分类器及独立原创代码按 MIT 提供，见 `MIT.txt`。游戏名称和素材归原权利人所有，不含字库文件。
- `augments.onnx` 与 `identity.onnx` 是本项目从零训练的两个分类器。各自同名 JSON 仅提供格式、赛季、标签、拒识门槛和模型摘要。本项目原创分类器、对应可编辑参数及原创代码按 MIT 提供。强化训练参考 DataJ 历史资料和[腾讯官方图鉴](https://jcc.qq.com/ingame/#/view-buff-mode19s20-l3)的图标。弈子身份训练使用公开 PC 录像的局部弱标注，训练阶段另加模拟裁片。两个补充分类器以高置信度一致反对原模型时，该位置留空，不使用另一名字替换。包内没有图标、视频、截图、裁片、标注清单或原始训练检查点。游戏素材和录像仍归原权利人所有。
- `rec.onnx` 为 [RapidOCR 1.4.4](https://pypi.org/project/rapidocr-onnxruntime/1.4.4/) 携带的 `ch_PP-OCRv4_rec_infer.onnx`，只改了文件名。上游模型版权归 Baidu 及相关 PaddleOCR 权利人，按 Apache-2.0 分发。详见 `Apache-2.0.txt` 与 [RapidOCR 模型说明](https://github.com/RapidAI/RapidOCR/blob/main/python/MODEL_LICENSES.md)。
- `onnxruntime.dll` 来自 Microsoft [ONNX Runtime 1.22.1](https://pypi.org/project/onnxruntime/1.22.1/) 的 Windows x64 CPU 包。见 `ORT-LICENSE.txt`、`ORT-Notices.txt` 和 `ORT-Privacy.md`。

## 修改和复现

定位模型及其对应源码按 AGPL-3.0 提供，保留各独立组件原许可。将同目录的 `source.zip` 解压到当前目录，可得到 `source`，内含训练、导出和评估脚本、可编辑权重与上游 ultralytics 8.4.260 源码归档。开发者可使用以下方式载入微调参数。请在 `models/builtin` 目录运行，使用上述版本的 Ultralytics 及 safetensors 0.8.0。

```python
from pathlib import Path
from source.tools.vision.restore_board import restore_board

model = restore_board(Path("source/board.safetensors").read_bytes())
```

微调保留了原模型分类分支的 80 个中间通道，最终只输出一个棋子类别。还原脚本先重建这一结构，再严格载入包内参数。

### 复核三个分类器

在 Windows x64 的 Python 3.12 环境复验时使用 PyTorch 2.14.1、NumPy 2.5.4 和 `source/tools/vision/requirements.txt` 所列版本。以下示例在 `models/builtin` 目录执行，仅用包内纯张量、映射和源码还原网络并重新导出。不同的导出器版本可能产生不同的文件摘要。

```python
import hashlib
import json
import sys
from pathlib import Path

sys.path.insert(0, "source/tools/vision")
from classifiers import export, restore
from shop_weights import verify_shop_bytes

roster = json.loads(Path("names.json").read_text(encoding="utf-8"))
weights = Path("source/names.safetensors").read_bytes()
verify_shop_bytes(Path("names.onnx").read_bytes(), weights, len(roster["labels"]))

for name in ("identity", "augments"):
    spec = json.loads(Path(name + ".json").read_text(encoding="utf-8"))
    weights = Path("source", name + ".safetensors").read_bytes()
    network = restore(name, weights, spec)
    graph = export(name, network)
    assert graph == Path(name + ".onnx").read_bytes()
    assert hashlib.sha256(graph).hexdigest() == spec["sha256"]
```

如需自行训练，使用具备相应权限的资料，按[训练和评估](https://github.com/iamKyun/Golden-Spatula-Buddy/blob/main/docs/VISION.md)准备本地赛季库、图标或分组标注。更换样本重新训练会得到不同的权重。

- 商店卡名使用 128 × 32 的字形掩码，随机种子 54702，训练 40 轮。54,615 张合成训练图与 6,585 张合成验证图按字体隔离。另用真实商店裁片和连续换店片段评估。
- 强化训练采用 1,800 步、批量 256、随机种子 1902 和 24 × 24 RGB 输入，包含同图分组与拒识类。
- 弈子身份使用宽 40 高 48 的 RGB 裁片。保留原分类器核准的 21 类，另有 39 类须经两个补充网络共同确认。原分类器用 CPU 训练 54 轮，批量 64，种子 1923。补充网络分别使用 `wide-ema` 和 `classic`，种子 4471 和 11989，训练 92 和 88 轮，选用第 46 和 47 轮，模拟采样占比 9% 和 14%。录像分组留出验证与测试，模拟裁片不进入这两个集合。

[完整应用源码](https://github.com/iamKyun/Golden-Spatula-Buddy) · [训练和评估](https://github.com/iamKyun/Golden-Spatula-Buddy/blob/main/docs/VISION.md)。可从包内 `source/tools/vision/train_board.py` 查看原始权重和数据的固定地址、摘要、分组及训练参数。数值评估只针对注明的样本，不保证真实对局的识别效果。
