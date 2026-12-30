# SimpleMAA

Linux x86-64 的「一键长草」首页，使用 Rust 和 iced，直接调用 [MaaCore](https://github.com/MaaAssistantArknights/MaaAssistantArknights) C API。固定深色，默认用 WebGPU 0 推理，无需 maa-cli。

## 启动

需要 Rust、libcurl、ADB、Noto Sans CJK SC 和支持 WebGPU 的显卡驱动。从 KDE 应用菜单打开 SimpleMAA，或在项目根目录运行

```sh
cargo run
```

首次启动会从 GitHub 下载最新稳定版到 `runtime/`。在「设置」里可关闭自动下载，或点「检查并更新」。新版本暂存于 `runtime.next/`，关闭所有窗口后再启动即可切换。

在 KDE 安装桌面入口和 [MAA 官方图标](https://github.com/MaaAssistantArknights/MaaAssistantArknights/blob/v6.23.5/src/MaaWpfGui/newlogo.ico)

```sh
cargo build
icon="$HOME/.local/share/icons/hicolor/256x256/apps/simplemaa.png"
install -Dm644 assets/simplemaa.png "$icon"
gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor"
desktop-file-install --dir="$HOME/.local/share/applications" \
  --set-key=Exec --set-value="$PWD/target/debug/simplemaa" \
  --set-key=Icon --set-value="$icon" assets/simplemaa.desktop
kbuildsycoca6
kstart --application simplemaa
```

## 使用

- 启动不会执行游戏任务。先启动 Waydroid，在「设置」选择连接方式、地址、ADB 和触控方式，点「测试连接并截图」。默认通用模式，关闭 ADB Lite，由核心测速选取截图方式。
- 理智作战可直接选择中文预设，只有自定义关卡需要输入编号。国服信用商店优先招聘许可，排除碳、家具、加急许可及三名信用干员。
- 左上角切换队列。「管理队列」可新建空队列、重命名、复制或删除。每个队列单独保存任务、勾选、顺序和选中行。按住任务名或分隔行拖到蓝线处松开，按 Esc 取消。执行期间锁定切换和编辑。
- 「日常」默认 14 项任务，勾选 12 项，另有 3 条分隔行。「肉鸽」按黑流树海 N1、维什戴尔开局、开启投资、上限 999999 次配置。「生息演算」循环重启锚点 RA-1，先在大地图打开关卡，看到「开启建设」再启动。
- 左侧蓝色表示执行中，绿色完成，灰色跳过，红色失败，橙色停止。右侧可跟随或复制日志。
- 「库存保持」显示最近一次仓库识别的现有量、目标和缺口。点行编辑，点「全部库存」查看所有识别结果。运行时先重新识别再补缺。资源关按国服常规开放日判断，未接入限时全开放日历。
- 独立配置在 `~/.config/simplemaa/config.json`，识别结果和 `debug/asst.log` 在 `~/.local/share/simplemaa/`。

Waydroid 官服实测 MaaCore v6.23.5 完成整轮队列，LS-6 五连，识别到 85 种物品和 342 名干员。剿灭已满 1800/1800，贸易站未识别到加速按钮。本轮后启用了副手换人和回收站，并修正了国服购物名单。首页各测 8 张，原图直传平均 62 ms，Gzip 平均 187 ms。
