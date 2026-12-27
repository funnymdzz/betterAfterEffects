# BAE 的 Linux / Android 移植

这个分支(`port`)只放构建脚本和补丁,不放 [betterAfterEffects](https://github.com/FELIXDAD/betterAfterEffects) 的源码。编译全部在 GitHub Actions 上进行。

## 目录

| 路径 | 内容 |
|---|---|
| `port/upstream.env` | 对应的上游提交 |
| `port/patches/` | 对上游源码的改动 |
| `port/overlay/` | 加进上游源码树的新文件(窗口内菜单栏、文件对话框、Android 入口) |
| `port/crates/` | Android 上替换 `rfd`、`arboard` 的同名小 crate,和调用 Java 的桥 |
| `port/android/` | Android 的清单、资源、Activity |
| `port/scripts/` | 取源码打补丁、编译 FFmpeg、打包、测试 |

`upstream/` 和 `build/` 由脚本生成,不提交。

## 编译

推送到 `port` 分支就会编译,安装包在 Actions 对应运行的 Artifacts 里。每次的日志另外放在 `log/linux`、`log/android` 分支。

## 跟进上游新版本

1. 改 `port/upstream.env` 里的 `UPSTREAM_REV`。
2. 推送。补丁合不上时,日志会指出是哪个文件。
3. 在 `upstream/` 里改好,再导出:`git -C upstream diff --output=../port/patches/0001-port.patch`(路径相对 `upstream/`)。

## Android 签名

默认用自动生成的调试密钥,密钥存在 Actions 缓存里。缓存过期后密钥会变,那时要先卸载旧版才能装新版。
