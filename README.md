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

## 手机触控界面

Android 默认进入触控工作区；顶部菜单的「经典界面 / 触控界面」只在本次运行内切换，不改变已保存的桌面工作区和工程。其他平台以及经典界面保持原样。

- **布局**：竖屏上方预览、下方编辑区；横屏左侧预览、右侧编辑区。底部「画布、项目、时间线、属性、效果」切换主面板，「展开 / 分屏」切换单面板或分屏。
- **快捷编辑**：底部「编辑」固定按钮打开新建图层、剪辑图层（复制、拆分、裁剪入出点）和关键帧（位置、缩放、旋转、不透明度、锚点、缓动）快捷面板。
- **手势**：预览区和时间线支持双指缩放与平移；预览区右上角的放大、适配、缩小按钮也可以单指操作。
- **属性**：图层变换使用大号数值卡片，点击输入，横向拖动微调；带动画的属性可用 ◆ / ◇ 在当前时间增删关键帧。
- **键盘与返回**：软键盘弹出时，底部导航移到键盘上方并收起快捷命令行；返回键先收起键盘，再关闭编辑面板或分屏，最后交给对话框或页面。
- **窄屏时间线**：触控界面默认只显示图层名，并把较窄的预览/时间线标题区精简，避免桌面列挤占；需要完整列时切回经典界面。

## 编译

推送到 `port` 分支就会编译,安装包在 Actions 对应运行的 Artifacts 里。每次的日志另外放在 `log/linux`、`log/android` 分支。

## 跟进上游新版本

1. 改 `port/upstream.env` 里的 `UPSTREAM_REV`。
2. 推送。补丁合不上时,日志会指出是哪个文件。
3. 在 `upstream/` 里改好,再导出:`git -C upstream diff --output=../port/patches/0001-port.patch`(路径相对 `upstream/`)。

## Android 签名

默认用自动生成的调试密钥,密钥存在 Actions 缓存里。缓存过期后密钥会变,那时要先卸载旧版才能装新版。
