# 把插件放进插件市场

> **规范还在定，先别发布。**种类、分类、装好以后放在哪，这几条还会改。现在可以自己做、自己用，也可以让别人从你的 GitHub 地址安装；往插件市场投稿等定稿，定了会写在这里。

照着做，十分钟能发出第一个。要有：一个写好的插件（没有就先看[快速开始](quickstart.md)）、一个 GitHub 账号、BAE 0.2.7 或更新的版本。

## 1. 补上市场要的东西

在 `bae-plugin.toml` 里加一段，再放一张图和一份许可证：

```toml
[plugin]
id = "com.example.halftone"        # 发出去以后不能改
version = "1.0.0"
api = "1.0"
name = "Halftone"
description = "Prints the picture as dots."   # 列表里的一句话
authors = ["Example Studio"]
license = "MIT"

[market]
category = "stylize"
tags = ["print", "dots"]
cover = "images/cover.jpg"
about = "几句话说清楚它做什么、怎么用。"
changes = "First version."
repository = "https://github.com/example/halftone"
```

```text
com.example.halftone/
  bae-plugin.toml
  LICENSE
  images/cover.jpg         640 × 360，不超过 400 KB，最好就是用它做出来的画面
  locales/zh-CN.toml       中文名字和说明，没有也能发，但大多数用户看中文
  shaders/…
```

`category` 有哪些、`[market]` 还能写什么，见[清单参考](manifest.md#market)。

```toml
# locales/zh-CN.toml
[plugin]
name = "半调网点"
description = "把画面印成网点。"

[market]
about = "……"
changes = "第一版。"
tags = ["印刷", "网点"]
```

## 2. 检查，打包

```sh
bae plugin check com.example.halftone
bae plugin pack com.example.halftone      # 得到 com.example.halftone-1.0.0.baeplugin 和 bae-plugin.json
bae plugin install com.example.halftone-1.0.0.baeplugin   # 自己先装上试试
```

`check` 先看能不能装上，再看合不合规矩：分类在不在“效果”菜单里、中英文名字写全没有、上架还缺什么、预设有没有用到别人插件的效果。每一条都写明哪里不对、改成什么。有三种只是提醒，不改也能上架：没写中文名（上架时我们可以帮你补）、“菜单位置不起作用了”，和下面这一条。别的不改，上不了架。

**出新版时，版本号怎么升。**画面和旧版一样，升后面的数（`1.0.0` 到 `1.0.1`、`1.1.0`），用户那边会自己换成新的；画面会变，升第一个数（`2.0.0`；还是 `0.x` 的升第二个，`0.3.0`），用户点了才换，旧工程的画面就不会自己变。拿不准就先把上一版装在自己电脑上，再检查新版：着色器或参数改过、版本却只升了后面的数，`check` 会提醒你用两版画同一帧比一下。

`bae` 就是 BAE 本身：macOS 是 `/Applications/BAE.app/Contents/MacOS/bae`，Windows 是安装文件夹里的 `bae.exe`。

## 3. 放到你自己的 Release

在你的仓库新建一个 Release，标签就是版本号（`v1.0.0`），把打包得到的**两个文件**都传上去：`.baeplugin` 是插件，`bae-plugin.json` 写着它的版本、大小和指纹，两个的名字都不要改。放上去以后不要再换文件：BAE 按指纹认它，换了就装不上。改了东西就发一个新版本。

做到这一步，别人已经能装了，不用等我们：

```sh
bae plugin install example/halftone          # 最新的
bae plugin install example/halftone@1.0.0    # 某一版
```

在 BAE 的插件市场里，把仓库地址贴进搜索框也一样。用户会看到这是谁的仓库、“没有经过我们检查”。

- 一个仓库放一个插件，仓库要公开。
- 忘了传 `bae-plugin.json`，BAE 会去拿这个标签的源代码，`bae-plugin.toml` 在最上面一层才行。

想让人在市场里搜得到，接着做第 4 步。

## 4. 登记

把 BAE 的仓库 fork 一份，在里面运行：

```sh
bae plugin release-entry com.example.halftone-1.0.0.baeplugin \
  --url https://github.com/example/halftone/releases/download/v1.0.0/com.example.halftone-1.0.0.baeplugin
```

它写好 `market/entries/com.example.halftone.json`，图放进 `market/pictures/`。提交这两处，开一个 PR 到 `dev`。别的文件都不用动。

登记文件里有一行 `"follow": "example/halftone"`：以后的新版市场自己到这个仓库来收，你不用再开 PR。不想要就加 `--no-follow`。

## 5. 等检查

机器会查：格式、大小、指纹、名字撞没撞、许可证、源代码在不在，然后在真的 BAE 里装上、画一帧、再卸掉。查出问题会写在 PR 的检查结果里，改完重新推就行。

画一帧是在 Windows 和 Mac 上各画一次。两边的着色器编译器不一样，Mac 上能画的，Windows 上不一定编译得过，手边没有 Windows 就看检查结果。常见的一种：用变量当下标往向量里写，`v[i] = 1.0;`，改成 `select(v, vec3<f32>(1.0), vec3<i32>(0, 1, 2) == vec3<i32>(i))`。

过了以后我们看一眼再合：

| 你的插件 | 我们看什么 |
|---|---|
| 只有效果、预设、模板 | 说明和图对不对得上 |
| 带脚本 | 源代码从头到尾看一遍，写明看的是哪一版 |

合进去以后，我们签名发布，用户的 BAE 半小时内就能看到。

## 更新和撤下

- **新版本**：改 `version`，写 `changes`，打包，发一个新的 Release，就完了。市场每小时来看一次，检查过了自己收下。带脚本的，或者要的权限变多了，要等人看过源代码。
- **版本号有规矩**：同样的参数画出来的画面变了，就升第一位（1.x 到 2.0）。其余的升后面两位。用户的 BAE 会自动装上 1.x 里的新版，到 2.0 要他们自己点：别人的工程不能自己变样。
- **换了许可证、改了插件 ID**：市场不会自己收，照第 4 步重新交。
- **撤下**：开一个 PR 删掉登记文件，写一句原因。已经装了的不受影响。
- **有害的**我们会直接撤下，并在用户的 BAE 里停用，告诉他们原因。

## 什么不收

- 原生代码（`.dll`、`.dylib`、`.aex`、`.plugin`）。以后会开放，由我们从源代码编译。
- 看不懂的脚本（`.jsxbin`、压缩混淆过的）。
- 收费的、只能试用的、要注册的。
- 不是你的东西：破解的插件，Adobe 或别人的素材、图标、预设。
- 名字像别人产品的。
- 偷偷收集信息的。要上网必须写在 `[permissions]` 里，用户装之前会看到。

## 出错对照

| 说什么 | 怎么办 |
|---|---|
| 里面的“……”不是插件可以带的文件 | 删掉它，或者它本来就不该在文件夹里（编译产物、压缩包） |
| 要放进插件市场，这个包还缺：…… | 照第 1 步补上 |
| 这个版本已经发布，不能换成别的文件 | 改 `version`，发新版本 |
| 里面的一个效果可能一直转圈停不下来 | 后面写着是哪个文件哪一行，改法见[着色器说明](wgsl.md#循环要有上限) |
| 用默认参数看不出变化 | 把默认值调到一放上去就看得见 |
| 这个 Release 叫……，里面的插件写的却是…… | 标签和 `version` 改成一样，发一个新的 Release |
| 安装包和它的 Release 里写的不一样 | 两个文件要是同一次打包出来的，重新打包，发新版本 |
