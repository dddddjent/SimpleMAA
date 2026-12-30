# SimpleMAA

Linux x86-64 的「一键长草」首页，使用 Rust 和 iced，直接调用 [MaaCore](https://github.com/MaaAssistantArknights/MaaAssistantArknights) C API。固定深色，默认用 WebGPU 0 推理，无需 maa-cli。

## 安装与启动

需要 Rust、Make、libcurl、ADB、Noto Sans CJK SC 和支持 WebGPU 的显卡驱动。KDE 6 安装还需 `desktop-file-install`、`gtk-update-icon-cache` 和 `kbuildsycoca6`。在项目根目录安装或更新当前用户的应用，无需 sudo。

```sh
make install
```

在 KDE 应用菜单搜索 SimpleMAA，启动后右键 [MAA 图标](https://github.com/MaaAssistantArknights/MaaAssistantArknights/blob/v6.23.5/src/MaaWpfGui/newlogo.ico) 即可固定到任务管理器。也可直接运行 `~/.local/bin/simplemaa`。开发时用 `cargo run`。

首次启动从 GitHub 下载最新稳定版 MaaCore 和资源到 `~/.local/lib/simplemaa/`。「设置」中可关闭自动下载，或点「检查并更新」。更新暂存于 `~/.local/lib/simplemaa.next/`，关闭所有窗口后再启动即可切换。

## 使用

- 启动不会执行游戏任务。先启动 Waydroid，在「设置」选择连接方式、地址、ADB 和触控方式，点「测试连接并截图」。默认通用模式，关闭 ADB Lite，由核心测速选取截图方式。
- 理智作战可直接选择中文预设，只有自定义关卡需要输入编号。国服信用商店优先招聘许可，排除碳、家具、加急许可及三名信用干员。
- 左上角切换队列。「管理队列」可新建空队列、重命名、复制或删除。每个队列单独保存任务、勾选、顺序和选中行。按住任务名或分隔行拖到蓝线处松开，按 Esc 取消。执行期间锁定切换和编辑。
- 「日常」默认 14 项任务，勾选 12 项，另有 3 条分隔行。在「干员培养 → 添加计划」可为三个技能分别设置专精目标，也可以只做专精。每次任务最多启动一级训练，后续等级需等训练结束再运行。
- 「肉鸽」可选六个主题，按模式配置分队、开局干员、助战、投资和结束条件等。默认黑流树海 N1、维什戴尔开局、开启投资，上限 999999 次。
- 「生息演算」支持重启锚点 RA-1（默认）、RA-4、RA-15，按面板提示准备好编队，看到「开启建设」再启动。沙洲遗闻可选有存档组装道具或无存档反复开局，已有存档请勿选择无存档模式。
- 左侧蓝色表示执行中，绿色完成，灰色跳过，红色失败，橙色停止。右侧可跟随或复制日志。
- 「库存保持」显示最近一次仓库识别的现有量、目标和缺口。点行编辑，点「全部库存」查看所有识别结果。运行时先重新识别再补缺。资源关按国服常规开放日判断，未接入限时全开放日历。
- 独立配置在 `~/.config/simplemaa/config.json`，识别结果和 `debug/asst.log` 在 `~/.local/share/simplemaa/`。

Waydroid 官服实测 MaaCore v6.23.5 完成一轮日常队列，LS-6 五连，识别到 85 种物品和 342 名干员。剿灭已满 1800/1800，贸易站未识别到加速按钮。之后启用了副手换人和回收站，并修正了国服购物名单。首页各测 8 张，原图直传平均 62 ms，Gzip 平均 187 ms。

同版 MaaCore 已离线接受 32 组肉鸽主题与模式组合、5 种生息演算模式和专精计划的参数。这些新增选项尚未在游戏内实跑。
