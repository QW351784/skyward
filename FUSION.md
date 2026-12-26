# Skyward Fusion — 以 Skyward 为主体移植 TWRP / OrangeFox / 第三方 Recovery 功能

本文把 TWRP 3.7.1_12、OrangeFox R12.0_10、LR.Team 修改版 TWRP、DFE-NEO / RO2RW、XDA 修改版 Recovery
与 Skyward Recovery v0.6.1 做对照，并把能在通用 Rust 架构里安全落地的独有功能移植进本 fork。

- 上游基线：`kirklin/skyward` v0.6.1（`99785c2`，2026-12-12）
- 本仓库：`QW351784/skyward`，分支 `fusion`
- 主机测试：`skyward-ui` **533 通过 / 0 失败**，`skyward-lp` 16 通过，`skyward-install` 136 通过；UI 与 Android 目标 clippy 零警告。
- 构建：GitHub Actions `Build` 工作流自动构建全机型；交付包为 `socrates`（Redmi K60 Pro，OS3.0.304.0.WMKCNXM）。

## 1. 对照矩阵

### 1.1 已移植：第一轮（OrangeFox 为主）

| # | 功能 | 来源 | 实现位置 | 说明 |
|---|------|------|----------|------|
| 1 | 主题引擎：多强调色 | OrangeFox R12 | `theme.rs::Accent`、设置 `accent` | 天空蓝、橙狐橙、嫩叶绿、葡萄紫、玫瑰红、湖水青 6 套；主页面与分栏双栏同步。 |
| 2 | 恢复模式锁（PIN） | OrangeFox lockscreen | `gate.rs`、`app/gate.rs`、`pages.rs::{lock,gate_pin,gate_setup}` | 4–8 位 PIN，加盐 SHA-256 4096 轮；启动画第一帧前上锁，锁定期间只响应 PIN 键盘。 |
| 3 | Root 与模块管理 | OrangeFox 模块管理 | `app/root.rs`、`pages.rs::root`、`ui.rs::{scan_root,toggle_root_module}` | 识别 Magisk / KernelSU / APatch，列出模块并写/删 `disable` 文件，不删除模块文件。 |
| 4 | 刷机队列 | TWRP Flash queue | `app/install.rs::{Queued,queue_add,queue_start,continue_queue}`、安装页 | 多个 zip 依次自动刷入；失败/拒绝/取消即停，剩余包保留。 |

### 1.2 已移植：第二轮（第三方 TWRP 独有功能）

| # | 功能 | 来源 | 实现位置 | 说明 |
|---|------|------|----------|------|
| 5 | **AVB 与校验开关** | 第三方 TWRP 的 Disable AVB / Disable dm-verity / 去校验 | `skyward-install/commands/avbctl.rs::{Checks,read_checks,set_check}`；`app/avb.rs`；`pages.rs::avb`；`ui.rs::{bootloader_locked,read_avb_status,apply_avb}` | 读取当前槽位顶层 vbmeta（`vbmeta<suffix>` 或 boot 尾部），显示 bootloader 锁定状态、dm-verity、AVB verification；可单项翻转，也可一键禁用全部校验 / 全部启用。写入后回读。**bootloader 锁定时 UI 与运行时都拒绝修改**。入口：高级 → AVB 与校验。 |
| 6 | **超级分区一键扩容（system 等）** | 修改版 TWRP 内置 `rafs` / `raf`、lptools 扩动态分区 | `skyward-lp::grow_to_room`；`app/superpart.rs`；`pages.rs::{super_partitions,super_partition}`；`ui.rs::{super_slot,read_super_space,grow_super}` | 读当前槽位 metadata，列出 super 内逻辑分区「当前 → 最大 (+增量)」，排除 `cow` 组与 `-cow` 快照；选中后滑动确认把该分区扩到 `room()` 上限，只写当前槽位 metadata，不动数据、不格式化。入口：高级 → 超级分区扩容。 |
| 7 | **维护工具：清除锁屏密码 / 清除电池统计** | LR.Team 修改版 TWRP「清除开机密码 / 清除电池信息」 | `app/tools.rs`；`pages.rs::{tools,tool_detail}`；`ui.rs::run_tool` | 清除锁屏：在已打开的数据分区删除 `/data/system` 下 `locksettings.db{,-shm,-wal}`、`gatekeeper.{password,pattern,gesture}.key` 及 `/data/system/users/*/` 下同类 gatekeeper 密钥；清除电池统计：删除 `/data/system/batterystats.bin`。逐项滑动确认，成功/未找到分别提示，失败显示原始错误。入口：高级 → 维护工具。 |
| 8 | **分区镜像备份（全 by-name 物理分区）** | TWRP / XDA 修改版「boot/init_boot/vendor_boot/dtbo 原样备份到 sdcard」 | `app/partimage.rs`；`pages.rs::{part_images,part_image}`；`ui.rs::{read_partitions,backup_partition}` | 遍历 `/dev/block/by-name`（过滤非法名，排除 `super`、`userdata`），列出物理分区及大小；把选中分区逐字节复制到 `/data/media/0/Skyward/partitions/<name>.img`，先写 `.img.part` 再 `sync_all` + rename；还原走安装页选择该 `.img`。入口：高级 → 分区镜像备份。 |

### 1.3 Skyward 原有已覆盖（不重复移植）

刷 zip / img / OTA / 在线更新；ADB Sideload；MTP；fastbootd；OTG；数据解密；boot/system/data/media/modem 备份还原与压缩校验；文件管理器（复制、移动、重命名、删除、权限、文本编辑）；终端、日志、截图；文件系统重做/转换（ext4/f2fs）；SELinux relabel；挂载管理；OTA 保活；在线更新自身；双系统；slot 切换；EDL；验证启动状态；电池健康/充电循环；15 种语言；搜索、分栏。

补充核对：`skyward-install` 刷镜像时会在 super 里按镜像大小扩大逻辑分区（`Stage::Resizing`）；解压 zip/7z 的底层命令在 `skyward-install/commands/{unzip,sevenzip}.rs` 已有；`ImageKind::Other` 会按首个点前名称选分区，`.bin/.mbn` 理论可刷但尚未实机测试。

### 1.4 网络调研到但**尚未**移植的功能与原因

调研来源：LR.Team / wzsx150 修改版 TWRP（联想社区、MIUI 社区帖）、OrangeFox Wiki / changelog、XDA 修改版 TWRP 与 30 项一键工具帖、DFE-NEO / RO2RW 教程、TWRP 3.7.1 官方更新日志与 4PDA 功能清单。

| 功能 | 来源 | 为什么暂不合并 |
|------|------|----------------|
| 强制去加密（DFE / 修改 vendor fstab、init.rc） | DFE-NEO、XDA DFE、LR.Team「取消强制加密」 | 需要按机型与 ROM 改 fstab/init.rc，写错会开不了机；且真正无加密必须格式化 data 才生效，风险远高于通用 UI 功能，不做自动修改。 |
| RO2RW（系统分区转可读写并扩到最大） | RO2RW / DFE-NEO | 要重写 super 内 ext4/erofs 镜像并刷回，涉及 `bak-super.img` 备份与机型参数；云电脑无法验证，暂不实现。 |
| 清除 root / 恢复官方 recovery / 签名 boot / 手动 root | LR.Team | 各 root 方案目录与 boot 签名格式不同，误删 `/data/adb` 或写坏 boot 风险高；Skyward 已有 root 模块停用与镜像刷入可手动完成。 |
| 应用管理（App Manager）、Remove FRP、加速清理 | OrangeFox FoxAddons | 需要解析包管理数据库并删 `/data/app`、`/data/data`，recovery 下没有 system_server，误删风险大。 |
| 文件管理器解压压缩包 | OrangeFox | 底层解压命令已有，但 UI 侧要给 `filework::Worker` 加解压任务、冲突处理与刷新，尚未接线。 |
| 备份加密（密码保护）、备份 Digest 开关、zip 签名校验开关 | TWRP / LR.Team | 加密要升级 `skyward-backup` 归档格式并兼容旧备份；Digest/签名开关需逐项核对现有设置是否已覆盖后统一补齐。 |
| USB 大容量存储（UMS）、OTG CC 方向切换、HW GUI / USB 鼠标 | TWRP / OrangeFox R12.0_10 / XDA 硬件工具 | 依赖机型内核 gadget、`extcon`/`ucsi` sysfs 节点或输入设备，无真机无法验证。 |
| 一键硬件诊断（触摸 IC、电池电压/电流/温度、CPU 温度、震动、dmesg 导出、UDC 状态等） | XDA 30 项工具修改版 | 节点随机型变化，需逐项做存在性探测；当前已覆盖日志导出与电池健康。 |
| `rm -rf` 代替格式化、跳过备份空间检测、安装后自动重启、24 小时制、底排按钮反转 | LR.Team / TWRP 设置 | 属于设置项补齐，非本轮核心；后续可按现有 settings JSON 逐项加可选字段。 |
| Android 17 QPR2 Synthetic Password v4 解密 | OrangeFox R12.0_10 | 属 `skyward-crypto` 密钥派生兼容，需对照 OrangeFox C++ 并用真机加密 data 验收。 |

> 结论：第二轮把通用、可回退、不动机型私有 blobs 的 **AVB/校验开关、super 一键扩容到上限、清锁屏密码/电池统计、物理分区镜像备份** 四项合入；涉及改 fstab/super 镜像、删 root/应用数据、内核 gadget 的功能没有强行合入，原因逐项列在上表。

## 2. 第二轮改动地图

```
crates/skyward-install/src/commands.rs      avbctl 改为 pub mod
crates/skyward-install/src/commands/avbctl.rs  + Check / Checks / read_checks / set_check
crates/skyward-lp/src/lib.rs                + grow_to_room(super_dev, slot, name)
crates/skyward-lp/tests/ishtar.rs           + 只写当前槽位并在 room 处止步的测试
crates/skyward-ui/src/app/state.rs          + AvbCheck/AvbStatus/SuperPartition/SuperSpace/Tool/PartImage 与状态字段
crates/skyward-ui/src/app/mod.rs            + Screen/Action/Confirm/Effect：AVB、SuperPartitions、SuperPartition、Tools、ToolDetail、PartImages、PartImage
crates/skyward-ui/src/app/{avb,superpart,tools,partimage}.rs  新建：状态机与单元测试
crates/skyward-ui/src/app/{act,nav,split}.rs 路由、进入即刷新、归入高级侧栏
crates/skyward-ui/src/pages.rs              + 7 个页面/详情页、高级页 4 个入口、确认文案
crates/skyward-ui/locales/*.toml (15 个)    + [page] tools/part_images、[confirm]、[avb]、[superpart]、[tools]、[partimg]
crates/skyward/src/ui.rs                    + bootloader_locked / read_avb_status / apply_avb / super_slot / read_super_space / grow_super / run_tool / read_partitions / backup_partition
```

## 3. 验证

| 检查 | 命令 | 结果 |
|------|------|------|
| UI 测试 | `cargo test --locked -p skyward-ui` | **533 通过 / 0 失败** |
| 动态分区与安装库测试 | `cargo test --locked -p skyward-lp -p skyward-install` | 16 + 136 通过 |
| UI 静态检查 | `cargo clippy --locked -p skyward-ui --all-targets` | 零警告 |
| Android 交叉检查 | `cargo clippy --locked -p skyward --bin skyward --target aarch64-linux-android`（NDK r29） | 零警告 |
| 完整镜像 | GitHub Actions `Build` 工作流（自动全机型） | 由本次 push 触发的 run 构建，交付 socrates 刷机包 |
| 第一轮镜像 | run 51916731303（`cca1150`） | 全部成功 |

## 4. 已知限制（上机前请先读）

1. **尚未在真机运行**：以上验证为云主机单测、clippy、Android 交叉检查与 CI 打包；AVB 写入、super 扩容、清锁屏、分区备份都要在具体机型上实测。
2. **AVB 修改有前提**：bootloader 已锁定会拒绝；已启用硬件密钥/机型私有 vbmeta 结构时 `avbctl` 可能返回错误，界面原样显示。禁用校验后部分银行/支付/OTA 可能检测环境，需自行权衡。改前建议先用「分区镜像备份」保存 `vbmeta`、`boot`、`init_boot`。
3. **super 扩容只扩分区边界**：扩到 `room()` 上限不会自动调整文件系统大小，也不改变 super 总大小；要配合文件系统 resize/格式化才有实际空间收益。只写当前槽位 metadata，操作前建议备份 super 或确认可接受回滚方式。
4. **清除锁屏不是解密**：仅对已解密打开的数据分区生效；之前录入的指纹可能仍需在系统设置里删除。清除电池统计只删 `batterystats.bin`，不解决硬件老化。
5. **分区镜像备份范围**：排除 `super` 与 `userdata`，避免生成超大镜像；`/dev/block/by-name` 里非常规名称会被过滤。镜像存到内部存储 `Skyward/partitions/`，所需空间等于分区原始大小。
6. **恢复模式 PIN 不是保险库**：存放于 `/metadata/skyward.json`，擦 metadata 会消失；4–8 位 PIN 不能抵御拿到镜像后的离线枚举。
7. 上游 Skyward v0.6.1 没有 K70（vermeer）官方机型包；本 fork 功能随 Skyward 支持的机型生效。