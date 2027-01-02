# 金铲铲搭子 v1.4.3 · Windows x64

首次使用推荐安装版。想放在自己的文件夹里，就下载便携版并完整解压。

| 下载源 | 安装版 · 81.2 MiB | 便携版 · 81.6 MiB |
| --- | --- | --- |
| GitHub 直连 | [下载安装包](https://github.com/iamKyun/Golden-Spatula-Buddy/releases/download/v1.4.3/GoldenSpatulaBuddy-v1.4.3-Windows-x64-Setup.exe) | [下载便携包](https://github.com/iamKyun/Golden-Spatula-Buddy/releases/download/v1.4.3/GoldenSpatulaBuddy-v1.4.3-Windows-x64.zip) |
| GH-Proxy | [下载安装包](https://gh-proxy.com/https://github.com/iamKyun/Golden-Spatula-Buddy/releases/download/v1.4.3/GoldenSpatulaBuddy-v1.4.3-Windows-x64-Setup.exe) | [下载便携包](https://gh-proxy.com/https://github.com/iamKyun/Golden-Spatula-Buddy/releases/download/v1.4.3/GoldenSpatulaBuddy-v1.4.3-Windows-x64.zip) |
| GHProxy.net | [下载安装包](https://ghproxy.net/https://github.com/iamKyun/Golden-Spatula-Buddy/releases/download/v1.4.3/GoldenSpatulaBuddy-v1.4.3-Windows-x64-Setup.exe) | [下载便携包](https://ghproxy.net/https://github.com/iamKyun/Golden-Spatula-Buddy/releases/download/v1.4.3/GoldenSpatulaBuddy-v1.4.3-Windows-x64.zip) |

优先使用 GitHub 直连。另两条线路由第三方提供，速度和可用性取决于网络。通过加速站下载后，请先核对文件，再打开安装包或解压。

## 核对文件

在下载目录打开 PowerShell，运行所下载文件对应的命令。对照下表检查 SHA-256，字母大小写不影响结果。摘要不同请删除文件，换条线路重新下载。

~~~powershell
Get-FileHash -Algorithm SHA256 -LiteralPath './GoldenSpatulaBuddy-v1.4.3-Windows-x64-Setup.exe' | Select-Object -ExpandProperty Hash
Get-FileHash -Algorithm SHA256 -LiteralPath './GoldenSpatulaBuddy-v1.4.3-Windows-x64.zip' | Select-Object -ExpandProperty Hash
~~~

| 文件 | SHA-256 |
| --- | --- |
| 安装包 | `d03e1ad1cb37957160262a0d4e8c8f37e8069da3e08c76327955605708b9ab51` |
| 便携包 | `4b4f0fdfb80a97f9548419391e6dc985d2ca0e2f170b4fb931af00358ff292e9` |

[查看本版更新说明](https://github.com/iamKyun/Golden-Spatula-Buddy/releases/tag/v1.4.3) · [查看最新正式版](https://github.com/iamKyun/Golden-Spatula-Buddy/releases/latest) · [返回使用说明](../README.md#快速上手)
