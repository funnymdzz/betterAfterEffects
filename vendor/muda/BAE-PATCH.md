# vendor/muda：Android 的空菜单后端

这是 crates.io 上的 muda 0.21.2。唯一的改动是 `src/` 里所有 `target_os = "linux"` 的条件
加上 `target_os = "android"`，让 Android 也用 Linux 已有的空菜单后端（不带 GTK 时）。

Android 的菜单栏由应用自己画（`apps/bae/src/shell/menu_bar.rs`），不需要系统菜单；变更只是让
muda 的菜单项类型、状态和遍历在 Android 上可用，和 Linux 不加 GTK 时的行为一样。

升级 muda 时重新应用这几处 `cfg` 改动，并运行 Android 构建检查。其他平台的代码和行为不变。
