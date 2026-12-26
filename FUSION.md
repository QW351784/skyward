# Skyward Fusion — 以 Skyward 为主体移植 TWRP / OrangeFox 独有功能

本文分析 TWRP 3.7.1_12、OrangeFox R12.0_10 与 Skyward Recovery v0.6.1 的功能差异，
并把适合移植的独有功能用 Skyward 原生的 Rust 架构实现到这个 fork 里。

- 上游基线：`kirklin/skyward` v0.6.1（`99785c2`，2026-12-12）
- 本仓库：`QW351784/skyward`，分支 `fusion`
- 设计原则：
  1. **Skyward 是主体**：沿用现有的页面状态机（`skyward-ui::app`）、设置 JSON 和 Android 运行时，不引入 TWRP 的 C++ 树或 OrangeFox 的脚本。
  2. **设置向后兼容**：只给设置 JSON 增加可选字段，旧版 `skyward.json` 读入后保持默认值。
  3. **15 种语言**：所有新界面文案都补齐 `skyward-ui/locales` 的全语言，缺一条构建脚本就会拒绝编译。
  4. **可回退**：没有破坏 Skyward 现有流程；刷机队列、恢复锁都是附加行为，关闭时不参与。

## 1. 对照矩阵：独有功能去哪了

### 1.1 已移植（本轮实现）

| # | 功能 | 来源 | 实现位置 | 说明 |
|---|------|------|----------|------|
| 1 | 主题引擎：多强调色 | OrangeFox R12 主题引擎 / Material 3 Expressive 配色 | `theme.rs::Accent`、`pages.rs::accent`、设置 JSON 的 `accent` | 提供 天空蓝（Skyward 默认）、橙狐橙、嫩叶绿、葡萄紫、玫瑰红、湖水青 6 套强调色；浅色/深色各自取保证对比度的墨色，并同步重算 `badge` 底色；主页面和分栏侧/详情两栏同时生效。 |
| 2 | 恢复模式锁（PIN） | OrangeFox 的密码 / PIN 保护恢复模式访问（alternative lockscreen） | `gate.rs`（加盐哈希）、`app/gate.rs`（状态机）、`pages.rs::{lock, gate_pin, gate_setup}` | 4–8 位数字 PIN；设置里可设置、修改、关闭（修改/关闭都要先验证当前 PIN）。设置只保存 salt 与 4096 轮加盐 SHA-256，不存明文。启动时在读完设置、画出第一帧之前由运行时 `app.arm_lock()` 上锁；锁定期间 `act()` 只响应 PIN 键盘，返回键/滚动/任何按钮都不起作用。Fastboot 页、CantStart、Unhandled 不拦截。 |
| 3 | Root 与模块管理 | OrangeFox 的 Magisk / KernelSU / APatch 管理与模块管理 | `app/root.rs`、`pages.rs::root`、`skyward/src/ui.rs::{scan_root, toggle_root_module}`、高级页入口 | 从 `/data/adb` 识别 Magisk、KernelSU、APatch；读取 `/data/adb/modules/*/module.prop` 列出模块名称、版本、作者；每行一个开关，写入或删除该模块的 `disable` 文件，下次启动生效，**不删除模块文件**；支持重新扫描。数据分区未解密时提示先解密；只读/失败时原样显示错误。 |
| 4 | 刷机队列 | TWRP 的 Flash queue（Add more zips） | `app/install.rs::{Queued, queue_add, queue_start, continue_queue}`、`pages.rs::install` 队列区、`skyward/src/ui.rs` 自动接续 | 安装页新增「刷机队列」：添加安装包（内部存储/U 盘自动选择来源）时点击文件不再立即刷入，而是加入队列；队列可逐条移除、清空、开始刷入。每个包成功后运行时自动开始下一个；失败/拒绝/取消会停止队列并把剩余包留在队列里。脚本要求擦除缓存时，等 `eraser_told` 擦完再继续。 |

### 1.2 Skyward 原本已有（不重复移植）

这些是 TWRP / OrangeFox 的核心卖点，但 Skyward v0.6.1 已经原生具备，因此不算「独有功能」：

- 刷入 zip / img / OTA / 在线更新安装包；ADB Sideload；MTP 文件传输；fastbootd；OTG U 盘读写
- 用户数据解密（PIN、密码、图案）、备份/还原（boot、system、data、media、modem/EFS）、压缩与校验
- 文件管理器（复制、移动、重命名、删除、权限位、文本编辑）、终端、日志导出、截图
- 分区修复、重做/转换文件系统（ext4/f2fs 互转已在 Filesystems 页）、SELinux relabel、挂载管理
- OTA 后恢复 Skyward（`KeepRecovery` / Flash Skyward again）、在线检查并更新自身
- 双系统（Skyward 独有）、boot slot 切换、EDL、验证启动状态、电池健康/充电循环
- 15 种语言、浅/深主题、亮度/息屏/震动、搜索、分栏平板界面

### 1.3 未移植的功能与原因

| 功能 | 来源 | 为什么这一轮不做 | 后续路线 |
|------|------|------------------|----------|
| USB 大容量存储（UMS） | TWRP | 需要改 kernel configfs 的 `mass_storage` gadget、在 MTP / UMS / fastbootd 间切换 USB 控制器，并依赖各机型内核；Skyward 的 USB 栈只面向 MTP/fastbootd，云电脑无法做真机 gadget 调试 | 单独立项，先在目标机型验证 `/config/usb_gadget/*/functions/mass_storage` |
| 备份加密（密码保护） | TWRP | 需要升级 `skyward-backup` 归档格式（KDF + 流式 AEAD），同时保证旧备份可读、可校验、可还原；改动面在备份格式而非 UI | 设计归档 v2：`header with salt+nonce`，ChaCha20-Poly1305 分块流；保留 v1 读取 |
| 修复权限（Fix permissions） | TWRP | TWRP 用的是设备树自带的 `fix_permissions.sh`，UID/GID 与 SELinux 规则随机型不同；通用 Rust 实现容易把数据分区权限改坏。Skyward 已有更现代的 SELinux relabel | 等有真机后按机型脚本/`fs_config` 数据实现，限制为 `/data/media` 与明确白名单 |
| 全分区 Nandroid（persist、dtbo、vbmeta、vendor_boot、init_boot、recovery 等任意分区） | TWRP | Skyward 备份模型固定为 boot/system/data/media/modem 五类，并有自己的 manifest 与还原流程；扩展需要新设备份格式与还原校验 | 增加「分区镜像备份」页：按 by-name 列表 dd 到 `/.skyward/partitions/<name>.img`，独立于现有系统备份 |
| 应用管理（App Manager） | OrangeFox | 需要解析已安装包、删除 `/data/app` 与 `/data/data`，误删风险大；recovery 里没有 system_server，冻结等操作不可靠 | 只读应用列表 + 清除缓存/数据；卸载单独做滑动确认 |
| OTG CC 方向切换 | OrangeFox R12.0_10 | 依赖各机型 `extcon` / `ucsi` sysfs 节点，无真机无法验证；Skyward 已支持 OTG U 盘读取 | 真机确定节点后做成按设备配置的 sysfs 开关 |
| Android 17 QPR2 Synthetic Password v4 解密 | OrangeFox R12.0_10 | 属于 `skyward-crypto` 的密钥派生兼容，不是 UI 移植；需要对照 OrangeFox C++ 实现逐段验证，且必须真机有锁屏密码的数据分区才能验收 | 在 `skyward-crypto` 补 SP v4 派生并用真机抓取校验 |
| 文件管理器解压压缩包 | OrangeFox | 需要给异步文件任务（`filework::Worker`）加解压任务、冲突处理与刷新；本轮优先级低于以上四项 | 复用 `zip` crate 增加 `Extract` 任务 |

> 说明：TWRP 的文件系统类型转换（ext4↔f2fs）经核对，Skyward 的「文件系统」页已经可以「重做成」列出的其他文件系统，视为已覆盖；OTA 保活也已有 `KeepRecovery`。

## 2. 改动地图

```
crates/skyward-ui/
  Cargo.toml                  + sha2 0.10.9
  locales/*.toml (15 个)       + [accent] + [queue] + [gate] + [root]
  src/gate.rs                 新建：Gate { salt, hash }、derive() 4096 轮 SHA-256、new_salt()
  src/theme.rs                 + Accent / ACCENTS / Theme::with_accent()
  src/settings.rs              + accent、lock 字段（旧 JSON 默认 Skyward / None）
  src/app/state.rs             + accent、lock、locked、gate、root、queue、queue_mode、queue_active
                               + GateMode / GateError / GateInput / RootStatus / RootModule / RootError
  src/app/mod.rs               + Action::{Accent, GateKey, GateSet, GateRemove, RootScan, RootToggle, QueueAdd, QueueRemove, QueueClear, QueueStart}
                               + Screen::{Accent, GateSetup, GatePin, Lock, Root}
                               + Effect::{ScanRoot, ToggleRootModule}
  src/app/act.rs               + 锁定期间动作隔离；Root 打开即触发扫描；动作路由
  src/app/gate.rs              新建：恢复模式锁状态机（上锁、解锁、设/改/关 PIN）
  src/app/root.rs              新建：root_scanned()、module.prop 解析（带单元测试）
  src/app/install.rs           新建 Queued 与 queue_add / queue_start / continue_queue
  src/app/split.rs             侧栏分组覆盖新页面
  src/pages.rs                 accent()、gate_setup()、lock()、gate_pin()、root()、安装页队列区、设置页锁入口、高级页 Root 入口
crates/skyward/src/ui.rs
  + arm_lock() 启动上锁；installer_told / eraser_told 队列自动接续
  + scan_root() / toggle_root_module()（/data/adb 文件操作，仅在数据分区打开时响应）
```

## 3. 构建与验证

| 检查 | 命令 | 结果 |
|------|------|------|
| 主机目标编译 | `cargo check --workspace --all-targets` | 通过 |
| 主机测试 | `cargo test --locked -p skyward-ui` | 523 通过 / 0 失败（新增恢复锁 6 项、模块解析 1 项、刷机队列 2 项） |
| Android 目标编译 | `cargo check -p skyward --target aarch64-linux-android`（NDK r29） | 通过 |
| 静态检查 | `cargo clippy --locked -p skyward-ui --all-targets -- -D warnings`、`cargo clippy --locked -p skyward --target aarch64-linux-android -- -D warnings` | 通过 |
| 完整镜像 | GitHub Actions `Build` 工作流（arm64-v8a，platform 30），手动指定 `socrates` | 通过：run 51915488099 的 Lint and test、Build the recovery service and the packer、Recovery for socrates 全部 success，产物 `skyward-fbf28da-socrates-OS3.0.304.0.WMKCNXM.zip`（内含 100 MiB recovery.img） |

## 4. 已知限制（上机前请先读）

1. **恢复模式锁是访问门槛，不是加密保险库**。它和 OrangeFox 的 lockscreen 一样存放于 `/metadata/skyward.json`：恢复出厂/擦除 metadata 后锁会消失；4–8 位 PIN 的熵有限，4096 轮加盐哈希只能提高离线猜解的代价，不能防御拿到分区镜像后的暴力枚举。忘记 PIN 只能擦除 metadata（或恢复出厂）解决。
2. **模块启停需要可写的 `/data` 挂载**。若数据分区只读或未解密，页面会提示原因（锁定时「请先解密数据分区」，写入失败时显示原始错误）。模块的删除仍可通过文件管理器完成，本轮有意不提供一键删除以免误操作。
3. **刷机队列不绕过交互步骤**：队列里若混入镜像包（要手动选分区）或脚本包（要滑动确认脚本），仍会停在对应确认处等待操作；失败、拒绝或用户取消会立即停止队列，剩余包保留在队列中。
4. **尚未在真机运行**：云电脑上完成的是主机测试、clippy、Android 目标检查，以及 CI 里 socrates 的完整镜像打包（全部通过）；但镜像没有刷入真机，PIN 键盘手感、分栏模式下锁屏页、`/data` 可写性需要在具体机型上验收。
5. 上游 Skyward 的 `v0.6.1` 本身仍没有 K70（vermeer）官方机型包；本 fork 的 fusion 功能对 Skyward 支持的机型生效，K70 仍需机型树适配后才谈得上刷入。