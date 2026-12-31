# Skyward Fusion — 以 Skyward 为主体移植 TWRP / OrangeFox / 第三方 Recovery 功能

本文把 TWRP 3.7.1_12、OrangeFox R12.0_10、LR.Team 修改版 TWRP、DFE-NEO / RO2RW、XDA 修改版 Recovery
与 Skyward Recovery v0.6.1 做对照，并把能在通用 Rust 架构里安全落地的独有功能移植进本 fork。

- 上游基线：`kirklin/skyward` v0.6.1（`99785c2`，2026-12-12），第十二轮已合入上游 `origin/main` 的 10 个新提交至 `0fce28d`（2026-12-26）
- 本仓库：`QW351784/skyward`，分支 `fusion`
- 主机测试：`skyward-ui` **561 通过 / 0 失败**，`skyward` 26、`skyward-crypto` 60 通过（第十二轮重跑）；`skyward-block` 54、`skyward-vab` 16、`skyward-lp` 19、`skyward-install` 205、`skyward-pack` 12 沿用既有结果；主机与 Android 目标严格 clippy 零警告。
- 构建：GitHub Actions 仍为 disabled，本轮只在云主机本地重建 `dipper`（小米 8）与 `lmi`（Redmi K30 Pro）两个镜像（第十二轮代码提交 `6eaaf2a`）。

## 1. 对照矩阵

### 1.1 第一轮（OrangeFox 为主）

| # | 功能 | 来源 | 实现位置 | 说明 |
|---|------|------|----------|------|
| 1 | 主题引擎：多强调色 | OrangeFox R12 | `theme.rs::Accent`、设置 `accent` | 天空蓝、橙狐橙、嫩叶绿、葡萄紫、玫瑰红、湖水青 6 套；主页面与分栏双栏同步。 |
| 2 | 恢复模式锁（PIN） | OrangeFox lockscreen | `gate.rs`、`app/gate.rs`、`pages.rs::{lock,gate_pin,gate_setup}` | 4–8 位 PIN，加盐 SHA-256 4096 轮；启动画第一帧前上锁，锁定期间只响应 PIN 键盘。 |
| 3 | Root 与模块管理 | OrangeFox 模块管理 | `app/root.rs`、`pages.rs::root`、`ui.rs::{scan_root,toggle_root_module}` | 识别 Magisk / KernelSU / APatch，列出模块并写/删 `disable` 文件，不删除模块文件。 |
| 4 | 刷机队列 | TWRP Flash queue | `app/install.rs::{Queued,queue_add,queue_start,continue_queue}`、安装页 | 多个 zip 依次自动刷入；失败/拒绝/取消即停，剩余包保留。 |

### 1.2 第二轮（第三方 TWRP 独有功能）

| # | 功能 | 来源 | 实现位置 | 说明 |
|---|------|------|----------|------|
| 5 | **AVB 与校验开关** | 第三方 TWRP 的 Disable AVB / Disable dm-verity / 去校验 | `skyward-install/commands/avbctl.rs::{Checks,read_checks,set_check}`；`app/avb.rs`；`pages.rs::avb`；`ui.rs::{bootloader_locked,read_avb_status,apply_avb}` | 读取当前槽位顶层 vbmeta（`vbmeta<suffix>` 或 boot 尾部），显示 bootloader 锁定状态、dm-verity、AVB verification；可单项翻转，也可一键禁用全部校验 / 全部启用。写入后回读。**bootloader 锁定时 UI 与运行时都拒绝修改**。入口：高级 → AVB 与校验。 |
| 6 | **超级分区一键扩容 + 文件系统扩容（system 等）** | 修改版 TWRP 内置 `rafs` / `raf`、lptools 扩动态分区、TWRP Resize File System | `skyward-lp::grow_to_room`；`skyward-vab::{grow_partition,finish_growing}`；`skyward-block::resize`；`app/superpart.rs`；`pages.rs::{super_partitions,super_partition}`；`ui.rs::{super_slot,read_super_space,grow_super}` | 读当前槽位 metadata，列出 super 内逻辑分区「当前 → 最大 (+增量)」，排除 `cow` 组与 `-cow` 快照；选中后滑动确认把该分区扩到 `room()` 上限，只写当前槽位 metadata，随后卸载该分区并把映射临时切成可写，对 ext4/ext2/ext3 调 `resize2fs`、对 f2fs 调 `resize.f2fs` 扩到新边界，再恢复只读映射与挂载；erofs 等不能原地扩容的文件系统只扩分区边界并提示原因。不动数据、不格式化。入口：高级 → 超级分区扩容。 |
| 7 | **维护工具：清除锁屏密码 / 清除电池统计** | LR.Team 修改版 TWRP「清除开机密码 / 清除电池信息」 | `app/tools.rs`；`pages.rs::{tools,tool_detail}`；`ui.rs::run_tool` | 清除锁屏：在已打开的数据分区删除 `/data/system` 下 `locksettings.db{,-shm,-wal}`、`gatekeeper.{password,pattern,gesture}.key` 及 `/data/system/users/*/` 下同类 gatekeeper 密钥；清除电池统计：删除 `/data/system/batterystats.bin`。逐项滑动确认，成功/未找到分别提示，失败显示原始错误。入口：高级 → 维护工具。 |
| 8 | **分区镜像备份（全 by-name 物理分区）** | TWRP / XDA 修改版「boot/init_boot/vendor_boot/dtbo 原样备份到 sdcard」 | `app/partimage.rs`；`pages.rs::{part_images,part_image}`；`ui.rs::{read_partitions,backup_partition}` | 遍历 `/dev/block/by-name`（过滤非法名，排除 `super`、`userdata`），列出物理分区及大小；把选中分区逐字节复制到 `/data/media/0/Skyward/partitions/<name>.img`，先写 `.img.part` 再 `sync_all` + rename；还原走安装页选择该 `.img`。入口：高级 → 分区镜像备份。 |

### 1.3 第三轮（继续补齐第三方功能）

| # | 功能 | 来源 | 实现位置 | 说明 |
|---|------|------|----------|------|
| 9 | **清除 Root 数据** | LR.Team「清除 root」 | `Tool::ClearRoot`；`app/tools.rs`；`pages.rs::{tools,tool_detail}`；`ui.rs::run_tool` | 删除整个 `/data/adb`（模块、配置、授权记录）。滑动确认；只对已打开的数据分区生效。界面明确提示不会还原被改过的 boot，彻底回官方仍需刷回官方 boot/镜像。 |
| 10 | **一键清理缓存与垃圾** | OrangeFox Speed Up Device / 第三方清理 | `Tool::CleanJunk`；`app/tools.rs`；`ui.rs::{run_tool,empty_dir}` | 清空 `/data/dalvik-cache`、`/data/cache`、`/data/system/dropbox`、`/data/system/package_cache`、`/data/resource-cache`、`/data/tombstones`、`/data/anr`、`/data/local/tmp` 的内容，保留目录本身和应用数据；符号链接按链接删除，不跟随。 |
| 11 | **文件管理器解压 ZIP** | OrangeFox 文件管理器解压压缩包 | `skyward-install/src/archive.rs::extract_zip`；`FileTask::Extract`；`Action::ExtractEntry`；`Effect::ExtractZip`；`filework::Task::Extract`；`skyward/src/ui.rs` | `.zip` 文件信息页新增「解压到这里」。解压到同目录下去掉 `.zip` 扩展名的新文件夹；目标已存在则报错不改动旧文件；拒绝越出目标目录的路径、跳过符号链接；异步 worker 带字节/条目进度并可停止；完成后自动刷新目录。 |
| 12 | **安装/刷机队列完成后自动重启** | TWRP / LR.Team「安装完成后自动重启」 | `Install.auto_reboot`、`Switch::AutoReboot`、安装页开关；`app/install.rs::auto_reboot_ready`；`skyward/src/ui.rs::installer_told / eraser_told` | 设置 JSON 持久化。单个包或整个刷机队列全部成功后，等脚本要求的擦除/清缓存完成，再自动重启到系统；失败、拒绝、取消、包未装完或仍有队列项时都不重启。 |

### 1.4 第四轮（刷机向：刷前校验 / 备份与刷后动作）

| # | 功能 | 来源 | 实现位置 | 说明 |
|---|------|------|----------|------|
| 13 | **刷前自动备份启动分区** | TWRP / OrangeFox 刷机前备份习惯 | `Install.backup_before_flash`、`Switch::BackupBeforeFlash`、安装页开关；`ui.rs::preflash_backup`、`before_package` | 每次打开安装包前，把当前槽位的 `boot`、`init_boot`、`vendor_boot`、`recovery` 原样复制到 `/data/media/0/Skyward/preflash/<毫秒时间戳>/`，先写 `.part`、`sync_all` 后重命名；数据分区未打开或机型没有这些分区时跳过；备份失败会提示但不阻止继续刷机。 |
| 14 | **安装前 SHA-256 校验** | TWRP / LR.Team「Zip 校验 / MD5 强制校验」 | `skyward-install/src/archive.rs::verify_sha256_sidecar`；`Install.verify_digest`、`Switch::VerifyDigest`、安装页开关；`ui.rs::before_package`、`package_digest_ok` | 若安装包旁边有同名 `.sha256` 或 `.sha256sum` 文件，先解析首个 64 位十六进制摘要并流式计算文件 SHA-256；不一致或校验文件格式错误立即停止刷机并提示，队列停在该包；没有校验文件时直接放行。 |
| 15 | **刷机后自动清理缓存** | OrangeFox / 第三方 TWRP 刷后清缓存 | `Install.clean_after_flash`、`Switch::CleanAfterFlash`、安装页开关；`ui.rs::clean_junk_caches`、`after_flash` | 安装或队列全部成功后，清空与「一键清理缓存与垃圾」相同的 8 个缓存/日志/临时目录，保留目录本身和应用数据；脚本要求的擦除先执行；单步失败只提示并记录，不阻断后续动作。 |
| 16 | **刷机后自动禁用 AVB 校验** | 第三方 TWRP「刷完自动去校验 / Disable AVB」 | `Install.avb_after_flash`、`Switch::AvbAfterFlash`、安装页开关；`ui.rs::after_flash` | 安装或队列全部成功后调用 `apply_avb(Some(false), Some(false))`，把当前槽位顶层 vbmeta 的 dm-verity 与 AVB verification 都关掉并回读；bootloader 锁定或写入失败会提示并记录，不影响自动重启设置。 |

### 1.4 Skyward 原有已覆盖（不重复移植）

刷 zip / img / OTA / 在线更新；ADB Sideload；MTP；fastbootd；OTG；数据解密；boot/system/data/media/modem 备份还原与压缩校验；文件管理器（复制、移动、重命名、删除、权限、文本编辑）；终端、日志、截图；文件系统重做/转换（ext4/f2fs）；SELinux relabel；挂载管理；OTA 保活；在线更新自身；双系统；slot 切换；EDL；验证启动状态；电池健康/充电循环；15 种语言；搜索、分栏；24 小时制时间格式；zip 签名校验开关（`check_signature`）；备份 SHA-256 与写后校验（`verify`）。

补充核对：`skyward-install` 刷镜像时会在 super 里按镜像大小扩大逻辑分区（`Stage::Resizing`）；`ImageKind::Other` 会按首个点前名称选分区，`.bin/.mbn` 理论可刷但尚未实机测试。

### 1.6 第七轮（分区表回滚）

| # | 功能 | 来源 | 实现位置 | 说明 |
|---|------|------|----------|------|
| 17 | **super 分区表备份与恢复** | TWRP / 第三方改分区表时的 `bak-super.img` 回滚思路 | `skyward-lp::{backup_region,restore_region}`；`skyward/src/settings.rs::{read_super_metadata,write_super_metadata}`；`app/superpart.rs`；`pages.rs::super_partitions`；`ui.rs::{backup_super_table,restore_super_table}` | 把 super 开头的 geometry 与所有槽位 metadata 原样保存到 recovery 存储（`/metadata/skyward/super-metadata.img`，没有 metadata 时放 `/cache/skyward/super-metadata.img`），覆盖回滚全部槽位；恢复前逐槽校验至少一份 metadata 可解析，拒绝损坏备份，A/B 还有未合并更新快照时拒绝恢复。只改分区表，不备份任何分区数据；恢复后需重启，UI 会立即重新读取分区表。逻辑分区扩容前会自动先备份当前表。入口：高级 → 超级分区扩容 → 备份 super 分区表 / 滑动恢复分区表。 |

### 1.7 第八轮（指定大小扩容 / 文件 SHA-256）

| # | 功能 | 来源 | 实现位置 | 说明 |
|---|------|------|----------|------|
| 18 | **逻辑分区自定义目标大小扩容** | TWRP 分区工具 / lptools / `resize` 工具思路 | `skyward-lp::grow_to`；`skyward-vab::grow_partition_to`；`app/superpart.rs::super_resize_typed`；`pages.rs::super_resize`；`ui.rs::grow_super(name, target)` | super 内逻辑分区详情页新增「自定义大小」入口，数字键盘输入目标 MiB（初值为最大可扩容容量）；校验必须大于当前大小且不超过 `room` 上限。滑动确认后先自动备份分区表，再按目标字节（按 logical block 向上取整）修改当前槽位 metadata、重映射，并对 ext4/f2fs 扩容文件系统；erofs 只扩分区边界并提示原因。原来的「滑动扩到最大」保持不变。 |
| 19 | **文件 SHA-256 计算** | TWRP / 第三方 Recovery 的文件 Digest / 校验功能 | `skyward/src/filework.rs::{Task::Hash,hash_file}`；`app/manager.rs::{FileTask::Hash,JobEnd::Hashed}`；`pages.rs::{file_info,file_job}`；`ui.rs::Effect::HashFile` | 文件详情页对普通文件新增「计算 SHA-256」。后台线程按 1 MiB 分块读取并显示字节进度，可随时停止；完成后停留在任务页，用小写十六进制展示 64 位摘要，点「完成」返回文件列表。只读文件，不修改内容；其他操作仍走原任务页。 |

### 1.8 第九轮（ZIP 完整性校验与内容清单）

| # | 功能 | 来源 | 实现位置 | 说明 |
|---|------|------|----------|------|
| 20 | **ZIP 完整性校验（手动 + 刷前自动）** | TWRP / 第三方 Recovery 的 Zip 校验、Digest 检查思路 | `skyward-install/src/archive.rs::verify_zip`；`filework::Task::VerifyZip`；`app/manager.rs::{FileTask::VerifyZip,JobEnd::ZipChecked}`；`pages.rs::{file_info,file_job}`；`Install.verify_zip`、`Switch::VerifyZip`；`ui.rs::before_package` | 文件详情页对 `.zip` 新增「测试压缩包完整性」：后台按 1 MiB 分块把所有条目读到末尾，由 zip 校验每个条目的 CRC，显示字节/条目进度并可停止；完成后显示条目数、文件数、解压后总大小和通过说明，损坏包停在任务页显示具体失败条目。安装页选项新增「刷前校验压缩包完整性」（默认关闭、随设置保存）：开启后 `before_package` 在打开 `.zip` 安装包前先完整校验，失败时提示原因、停止刷机并暂停队列，行为与 SHA-256 sidecar 校验失败一致。 |
| 21 | **ZIP 内容清单** | OrangeFox / TWRP 文件管理器查看压缩包内容 | `skyward-install/src/archive.rs::list_zip`；`app/ziplist.rs`、`Screen::ZipList`、`Action::ListZipEntry`、`Effect::ListZip`；`pages.rs::zip_contents` | 文件详情页对 `.zip` 新增「查看压缩包内容」：只读中央目录，不解压不修改任何文件；页面显示压缩包名、路径、条目总数以及每个条目的名称和解压后大小，最多列出前 500 项，超过时提示「仅显示前 N 项，共 M 项」，空压缩包也有明确提示。 |

### 1.10 第十一轮（自定义界面字体）

| # | 功能 | 来源 | 实现位置 | 说明 |
|---|------|------|----------|------|
| 22 | **自定义界面字体** | 用户新增需求（自定义字体） | `skyward-ui/src/font.rs::{check_bytes,load_owned}`；`skyward-ui/src/settings.rs`（`custom_font` 持久化）；`pages.rs::{custom_font,file_info,settings,font_license}`；`app::{Action::UseFontEntry,ResetFont,Effect::UseCustomFont,ResetFont}`；`skyward/src/settings.rs::{load_custom_font,write_custom_font,remove_custom_font}`；`skyward/src/ui.rs::{set_custom_font,reset_custom_font,install_font}` | 文件详情页对 `.ttf/.otf/.ttc` 文件新增「设为界面字体」：校验字体可解析、字体族/版本齐全、覆盖基本拉丁字母/数字/常用标点且不超过 64 MiB，通过后原子写入恢复存储 `skyward/custom-font.ttf` 并立即换用，失败保留原字体并提示原因。设置页新增「界面字体」入口，显示当前字体族、版本、来源，自定义字体可「恢复默认字体」；字体许可页同步显示自定义授权说明。设置 JSON 新增 `custom_font`，下次启动从恢复存储读取，文件缺失或损坏自动回退内置 MiSans 并提示；内存装载避免卸载存储分区时被映射占用。15 种语言新增文案，终端仍固定使用 KirkMono 等宽字体。 |

### 1.9 调研到但**尚未**移植的功能与原因

调研来源：LR.Team / wzsx150 修改版 TWRP（联想社区、MIUI 社区帖）、OrangeFox Wiki / changelog、XDA 修改版 TWRP 与 30 项一键工具帖、DFE-NEO / RO2RW 教程、TWRP 3.7.1 官方更新日志与 4PDA 功能清单。

| 功能 | 来源 | 为什么暂不合并 |
|------|------|----------------|
| 强制去加密（DFE / 修改 vendor fstab、init.rc） | DFE-NEO、XDA DFE、LR.Team「取消强制加密」 | 现代机型 fstab 多在 vendor_boot ramdisk，部分在只读 vendor/odm；要按机型解包重打包并改 fstab/init.rc，写错会开不了机，且真正无加密必须格式化 data，风险过高，不自动修改。 |
| RO2RW（系统分区转可读写并扩到最大） | RO2RW / DFE-NEO | 要重写 super 内 ext4/erofs 镜像并刷回，涉及机型参数与 `bak-super.img` 回滚；云电脑无真机验证。 |
| 恢复官方 recovery / 签名 boot / 手动 root | LR.Team | 需要机型原厂镜像/AVB 签名密钥与 boot 结构；Skyward 安装页可刷任意 stock recovery.img，签名 boot 无法通用生成。清除 root 数据已由 #9 覆盖。 |
| 应用管理（App Manager）、Remove FRP | OrangeFox FoxAddons | 需解析包管理数据库并删 `/data/app`、`/data/data`，或改 FRP 持久分区；recovery 下无 system_server，误删风险大。 |
| 备份加密（密码保护） | TWRP | 要升级 `skyward-backup` 归档格式（KDF + 流式 AEAD）并兼容旧备份，改动面大；现有备份已有 SHA-256 与写后校验。 |
| USB 大容量存储（UMS）、OTG CC 方向切换、HW GUI / USB 鼠标 | TWRP / OrangeFox R12.0_10 / XDA 硬件工具 | 依赖机型内核 gadget、`extcon`/`ucsi` sysfs 节点或输入设备，无真机无法验证。 |
| 一键硬件诊断（触摸 IC、电池电压/电流/温度、CPU 温度、震动、dmesg 导出、UDC 状态） | XDA 30 项工具修改版 | 节点随机型变化；Skyward 现有电池健康、日志导出与终端可手动查看。 |
| `rm -rf` 代替格式化、反转底排按钮、跳过备份空间检测 | LR.Team / TWRP 设置 | 属于行为偏好设置；其中 `rm -rf` 会绕过文件系统重建语义，不默认移植。24 小时制已固定为 24 小时格式。 |
| Android 17 QPR2 Synthetic Password v4 解密 | OrangeFox R12.0_10 | 属 `skyward-crypto` 密钥派生兼容，需对照 OrangeFox C++ 并用真机加密 data 验收。 |

> 结论：通用、可回退的功能已分轮合入 22 项；仍需改机型私有分区/内核 gadget 或需要真机加密分区验收的项目逐条列在上表，没有用假按钮冒充完成。

## 2. 第二轮改动地图

```
crates/skyward-install/src/commands.rs      avbctl 改为 pub mod
crates/skyward-install/src/commands/avbctl.rs  + Check / Checks / read_checks / set_check
crates/skyward-lp/src/lib.rs                + grow_to_room(super_dev, slot, name)
crates/skyward-ui/src/app/state.rs          + AvbCheck/AvbStatus/SuperPartition/SuperSpace/Tool/PartImage
crates/skyward-ui/src/app/{avb,superpart,tools,partimage}.rs
crates/skyward-ui/src/pages.rs              + 7 个页面/详情页、高级页 4 个入口
crates/skyward/src/ui.rs                    + AVB / super / tools / partition image 运行时
```

## 3. 第三轮改动地图

```
crates/skyward-install/src/archive.rs       新建：extract_zip（路径逃逸拦截、跳过符号链接、取消与进度）+ 2 项测试
crates/skyward-install/src/lib.rs           导出 extract_zip / ExtractProgress / ExtractCancelled
crates/skyward-ui/src/app/state.rs          Tool::{ClearRoot,CleanJunk}；State::auto_reboot
crates/skyward-ui/src/settings.rs           Install::auto_reboot 持久化（旧 JSON 默认 false）
crates/skyward-ui/src/app/prefs.rs          Switch::AutoReboot
crates/skyward-ui/src/app/mod.rs            Action::ExtractEntry；Effect::ExtractZip
crates/skyward-ui/src/app/manager.rs        FileTask::Extract（路径、完成提示）
crates/skyward-ui/src/app/install.rs        auto_reboot_ready() + 测试
crates/skyward-ui/src/app/act.rs            解压动作路由（同目录去扩展名文件夹）、自动重启开关
crates/skyward-ui/src/pages.rs              4 项工具列表/详情、安装页自动重启开关、文件信息页「解压到这里」、解压任务页
crates/skyward-ui/locales/*.toml (15 个)    + [confirm] clear_root/clean_junk、[tools] 4 键、[files] extract、[install] auto_reboot/note
crates/skyward/src/filework.rs              Task::Extract（取消标记映射为 Stopped）
crates/skyward/src/ui.rs                    run_tool 增 ClearRoot/CleanJunk + empty_dir；Effect::ExtractZip；擦除完成后自动重启
```

## 3.1 第四轮改动地图

```
crates/skyward-install/src/archive.rs        + verify_sha256_sidecar 流式校验 + 测试
crates/skyward-install/src/lib.rs           导出 verify_sha256_sidecar
crates/skyward-ui/src/app/state.rs          State 新增 backup_before_flash / verify_digest / clean_after_flash / avb_after_flash
crates/skyward-ui/src/settings.rs           Install 新增 4 个布尔字段（旧 JSON 默认 false）
crates/skyward-ui/src/app/prefs.rs          Switch 新增 BackupBeforeFlash / VerifyDigest / CleanAfterFlash / AvbAfterFlash
crates/skyward-ui/src/app/install.rs        install_succeeded / after_flash_wanted / report_digest_failed / report_backup_failed + 测试
crates/skyward-ui/src/app/act.rs            4 个开关路由
crates/skyward-ui/src/pages.rs              安装页 5 个开关列表（自动重启 + 新增 4 项）
crates/skyward-ui/locales/*.toml (15 个)    + [install] 6 个键
crates/skyward/src/ui.rs                    preflash_backup / package_digest_ok / clean_junk_caches；before_package 接管刷前校验与备份；after_flash 串行执行清缓存、关 AVB、自动重启
```

## 4. 验证

| 检查 | 命令 | 结果 |
|------|------|------|
| UI 测试 | `cargo test --locked -p skyward-ui` | **536 通过 / 0 失败** |
| 动态分区与安装库测试 | `cargo test --locked -p skyward-lp -p skyward-install` | 16 + 139 通过（含解压 2 项、SHA-256 边车 1 项） |
| 工作区静态检查 | `cargo clippy --locked --workspace --all-targets -- -D warnings` | 零警告 |
| Android 交叉检查 | `cargo clippy --locked -p skyward --bin skyward --target aarch64-linux-android -- -D warnings`（NDK r29） | 零警告 |
| 完整镜像 | GitHub Actions `Build` 工作流（自动全机型） | 由本次 push 触发的 run 构建，交付 socrates 刷机包 |
| 前三轮镜像 | run 51941199016（`85f156f`） | 全部成功，22 个机型构建通过 |
| 前两轮镜像 | run 51916731303（`cca1150`）、run 51923949149（`3b5c56a`） | 全部成功，22 个机型构建通过 |

## 5. 已知限制（上机前请先读）

1. **尚未在真机运行**：验证为云主机单测、clippy、Android 交叉检查与 CI 打包；AVB 写入、super 扩容、清锁屏、分区备份、清 root、解压和自动重启都要在具体机型上实测。
2. **AVB 修改有前提**：bootloader 已锁定会拒绝；已启用硬件密钥/机型私有 vbmeta 结构时 `avbctl` 可能返回错误，界面原样显示。改前建议先用「分区镜像备份」保存 `vbmeta`、`boot`、`init_boot`。
3. **super 扩容与文件系统**：ext4/ext2/ext3 与 f2fs 会自动扩到新分区边界；只读 erofs 等不能原地扩容的文件系统只扩分区边界并在结果里显示原因。不改变 super 总大小，不提供缩小、删除或重建分区表；erofs 想用新增空间仍需刷入更大的系统镜像（RO2RW 不在本轮范围）。第七轮补了分区表备份/恢复：只保存 geometry 与 metadata，不包含分区里的数据；扩容前会自动备份一次，恢复后需要重启。
4. **清除锁屏不是解密**：仅对已解密打开的数据分区生效；之前录入的指纹可能仍需在系统设置里删除。清除电池统计只删 `batterystats.bin`，不解决硬件老化。
5. **清除 Root 数据不是完整 unroot**：只删除 `/data/adb`，不改 boot/init_boot；要彻底回官方系统需再刷回原厂 boot 或镜像。操作前可用 Root 页面确认当前方案。
6. **清理缓存会延长下次首次开机**：只删缓存/日志/临时目录内容，不动应用数据；清理过程中不要断电。
7. **解压限制**：目标文件夹已存在时不会合并或覆盖；不创建符号链接；加密 zip、分卷 zip 不支持；超大压缩包需要目标存储有足够空间，可中途停止但已解出的文件会保留。
8. **自动重启条件**：仅在包或刷机队列全部成功、且脚本要求的擦除完成后触发；失败/取消/被拒绝会停下并保留队列，不会自动重启。勾选刷后清缓存或关 AVB 时，这些动作也在同一时机按「清缓存 → 关 AVB → 重启」顺序执行。
8.1 **刷前备份与 SHA-256**：备份只在数据分区已打开时写入，自动保留多份按时间戳分目录；备份失败提示后仍继续。SHA-256 只在包旁边存在 `.sha256` / `.sha256sum` 时校验，没有边车文件视为跳过，不算错误。
9. **分区镜像备份范围**：排除 `super` 与 `userdata`；镜像存到内部存储 `Skyward/partitions/`，所需空间等于分区原始大小。
10. **恢复模式 PIN 不是保险库**：存放于 `/metadata/skyward.json`，擦 metadata 会消失；4–8 位 PIN 不能抵御拿到镜像后的离线枚举。
11. 上游 Skyward v0.6.1 没有 K70（vermeer）官方机型包；本 fork 功能随 Skyward 支持的机型生效。
## 6. 第五轮：小米 8（dipper）与 Redmi K30 Pro（lmi）适配

以 Skyward v0.6.1 为基底合入上游单槽位 PR #131（`YatogamiRaito/skyward` 的 `s20fe-r8q`，`686c172`），并补齐两台 A-only
小米机型的配置与启动链；此前四轮 16 项刷机功能全部保留。

### 6.1 单槽位基础设施

- `crates/skyward-vab/src/partitions.rs`：新增 `set_super_partition` / `super_device_path`，`super_device()` 不再写死
  `by-name/super`，支持小米 retrofit dynamic partitions 把 super 元数据放在 `system` 分区开头。
- `crates/skyward/src/main.rs`：`load_config()` 统一把 `[device] super_partition` 传给 skyward-vab；非 A/B 启动走
  `prepare_single()`：`mount_single()` 挂载逻辑分区后经 `bring_up()` 加载模块、service、owners、密钥与 WLAN，并修复
  fastbootd 返回恢复模式后不重新挂载的问题。
- `crates/skyward/src/keys.rs`：新增无槽位密钥发现 `found_without_slots()`，从单槽位挂载分区读取 KeyMint/Keymaster 描述。
- `crates/skyward-crypto/src/encryption.rs`：`whole()` 优先选显式 `metadata_encryption`，没有时把带 `keydirectory` 的
  fstab 项按 fstab 默认 `aes-256-xts` 识别（`wrappedkey` 标记为硬件包裹），适配 lmi 的 metadata 加密 userdata。
- `crates/skyward/src/settings.rs`：没有 `/metadata` 分区的机器（小米 8）改用 `/cache/skyward` 保存设置和已连网络。
- `crates/skyward-pack`：`[stock] image = "https://…/recovery.img"` 支持直接下载并 SHA-256 校验 LineageOS 等非厂商
  payload 的基础 recovery；保留原 `package = "…zip"` 的 Xiaomi 整包提取路径。

### 6.2 两台机型

| 机型 | codename | super | 触屏/内核 | userdata | 基础镜像 |
|------|----------|-------|-----------|----------|----------|
| Xiaomi MI 8 | `dipper` | retrofit：metadata 在 `system` 开头，空间在 `system`/`vendor`/`cust` | ST FTS V521、面板、F2FS 内核内置，`sources=[]` | ext4 FBE v1（`fileencryption=ice`） | Halcyon 17.0 Calla Beta 20261219 `recovery.img`，Android 17（SDK 37），64 MiB |
| REDMI K30 Pro | `lmi` | 单一物理 `super` | FTS_MI / xiaomi_touchfeature、EROFS 内核内置，`sources=[]` | F2FS FBE + metadata encryption，密钥在 `/metadata` | Evolution X 17.0 20260728（12.0 Unofficial）`recovery.img`，Android 17（SDK 37），128 MiB |

两台机器都开启 `[partitions] writable` 白名单保护：只允许 recovery 自己及 ROM/内核 zip 需要写的分区可写，其余
`/dev/block/by-name` 分区与整块 UFS 设备（`sda`…`sdf`）在启动时标记只读。`[selinux] permissive` 为
`recovery`、`adbd`、`su`、`kernel` 四个域（Lineage recovery 策略比 MIUI 更严）。

### 6.3 构建与验证

- 已用 `skyward-pack recovery` 实际打出 64 MiB 的 `dipper` 镜像和 128 MiB 的 `lmi` 镜像，镜像内
  `skyward/device.toml`、`skyward/system-init`、`skyward/MiSansVF.ttf`、替换后的 `system/bin/recovery` 与 AVB footer
  均已核对。
- `cargo test --locked --workspace` 全量通过（本地缺 lz4 的 `skyward-bootimg` 测试与 overlayfs 导致 inode 复用的
  `skyward-files` 测试除外；相关改动包 config/crypto/vab/skyward/ui/install/lp/pack 全绿）。
- `cargo clippy --locked --workspace --all-targets -- -D warnings` 零警告；Android 目标 clippy 零警告。
- GitHub Actions run `51967188878`（`663657e`）全部通过：`dipper`、`lmi` 与 `Lint and test` 均 success，
  自动矩阵共 24 个带 `[stock]` 的机型通过；`r8q` 的配置还没有 `[stock]`，暂按上游说明手工打包，不进入自动矩阵。
- CI 产物（解压后为单个镜像，镜像与本地打包的 `skyward-test-{dipper,lmi}.img` 字节一致）：
  - `skyward-663657e-dipper-lineage-22.2-20261219.zip`：67,108,864 字节，镜像 SHA-256 `edd0580ebbe8a3ddf5b95baacddd9db1bbce2f2c43de90d6ea17ad42df52c1bc`。
  - `skyward-663657e-lmi-lineage-23.2-20261223.zip`：134,217,728 字节，镜像 SHA-256 `b2a9ebc843831ec670d477bcb80c3c232d1ad65cdc4e2086b0553172a394c4e7`。
- 尚未在真机运行：显示亮度/触屏、数据解密、刷机与备份需上机复测。

## 7. 第六轮：性能优化与扩容补全（解密 / system 扩展 / 文件系统扩容）

### 7.1 性能优化

- **编译优化范围扩大**：此前只有 `skyward-ui` 使用 `opt-level = 3`；现在把真正做刷写、校验、解密、备份、动态分区与块设备操作的核心库也设为 `opt-level = 3`：
  `skyward-install`、`skyward-crypto`、`skyward-block`、`skyward-vab`、`skyward-backup`、`skyward-files`、`skyward-lp`、`skyward-net`、`skyward-sys`、`skyward-bootimg`、`skyward-modules`、`skyward-omapi`、`skyward-systems`。主程序 `skyward` 与打包器仍用 `opt-level = "z"`，兼顾 64 MiB recovery 分区体积。
- ARM64 release 主程序：11,645,488 → 12,282,912 字节（+637 KB）；dipper 压缩 ramdisk：33,888,533 → 34,192,049 字节（+303,516），lmi：34,341,817 → 34,645,609 字节（+303,792）；64 MiB dipper 镜像仍留约 7.1 MiB 余量。
- `verify_sha256_sidecar` 读取缓冲从栈上 256 KiB 改为堆上 4 MiB，减少大安装包 SHA-256 校验的 read 次数；解压、备份、镜像写入原本已是 1–4 MiB 级缓冲，ADB 预读泵维持 32 块。
- 以上为编译级与 IO 缓冲优化，没有真机跑分数据；不会虚构百分比加速。

### 7.2 解密、system 扩展、分区扩展与分区更改

| 能力 | 现状 |
|------|------|
| 数据解密 | **已有**：`skyward-crypto` 支持文件级 FBE（fscrypt 策略/keyring）与 metadata 加密（dm-default-key，密钥目录如 `/metadata/vold/metadata_encryption`），`keys.rs` 支持 A/B 与无槽位密钥发现。小米 8 的 ext4 + `fileencryption=ice` 走 FBE 文件密钥路径；K30 Pro 的 `keydirectory=...` metadata 密钥已按 fstab 默认 `aes-256-xts` 识别。**未上真机验证**；DFE 仍不做。 |
| system 扩展 / 分区扩展 | **已补全**：`skyward-block::resize` 新增 `resize2fs` / `resize.f2fs` 调用，`skyward-vab::{grow_partition,finish_growing}` 在动态分区扩容后卸载分区、重载为可写 dm 映射、扩展文件系统、恢复只读映射与挂载。只读 erofs 只扩分区边界并返回原因（`SuperGrown::Partial`）。 |
| 分区更改 | **已有**：文件系统页支持 ext4/f2fs 重建/转换（会清空分区）和修复（e2fsck / fsck.f2fs）；**本轮不提供**缩小分区、删除/新建分区或改动 GPT 分区表，避免无真机验证下的数据丢失风险。 |

### 7.3 本轮改动地图

```
crates/skyward-block/src/resize.rs       新建：ext2/ext3/ext4 → resize2fs，f2fs → resize.f2fs，erofs 等拒绝
crates/skyward-block/src/lib.rs          pub mod resize
crates/skyward-vab/src/partitions.rs     + grow_partition / finish_growing / Growing；失败时恢复挂载
crates/skyward-vab/src/lib.rs            导出 grow_partition / finish_growing / Growing
crates/skyward-ui/src/app/state.rs       + SuperGrown::{Done,Partial}
crates/skyward-ui/src/app/superpart.rs   super_grown 处理部分成功并更新列表
crates/skyward-ui/locales/*.toml (15)    更新 [superpart] note/what/after/done 并新增 partial
crates/skyward/src/ui.rs                 grow_super：扩容边界后探测文件系统并 resize，恢复只读映射
crates/skyward-install/src/archive.rs    SHA-256 边车校验改为 4 MiB 堆缓冲
Cargo.toml                               13 个核心库启用 opt-level = 3，主程序保持 z
```

### 7.4 验证

- `skyward-block` 54、`skyward-vab` 16、`skyward-crypto` 58、`skyward-install` 204、`skyward-lp` 16、`skyward-pack` 12、`skyward-ui` 546 测试通过（新增 resize 命令映射与 `SuperGrown::Partial` 测试）。
- 主机与 Android 目标严格 clippy 零警告。
- 本地重新打出 dipper / lmi 镜像并逐字节确认：dipper SHA-256 `e8c2734dffb10ca16a84a41f2b840444aa5b752449b0cb7534cc01c2ace089e5`，lmi SHA-256 `5fa7a1d62e2eadfb8ee022ba7c88d074a12b2fc1d76ee23672191e212292430d`。
- 本次推送 `6b295d5` 后 GitHub Actions 没有触发新运行；查询仓库运行列表仍停在 `26eb61c`，手动 dispatch 返回 422 `Actions has been disabled for this repository`。因此本轮未跑全机型 CI，其他 22 个机型没有重新构建镜像；本轮到只做了本地单测、主机/Android 严格 clippy 与 dipper/lmi 本地打包验证。

## 8. 第七轮：super 分区表备份与恢复

第七轮给分区操作加了回滚手段：在「高级 → 超级分区扩容」页可以把 super 开头的 geometry（主/备）和所有槽位的 metadata（主/备）逐字节备份到 recovery 自己的存储，之后滑动恢复。每次逻辑分区扩容前，运行时也会先自动写一份当前分区表备份，备份失败就不开始扩容。

- `skyward-lp::backup_region(super_dev)`：读取并验证 geometry 与每个槽位至少一份 metadata，可解析才返回原始字节；`restore_region(super_dev, data)` 先核对长度与 geometry，再逐槽检查 metadata，通过后只写 super 开头的 metadata 区域并 `sync_data`，不碰任何分区数据。
- `skyward/src/settings.rs`：备份文件与设置、网络配置同放在恢复模式的存储分区（优先 `/metadata/skyward/super-metadata.img`，没有 `/metadata` 的机型落 `/cache/skyward/super-metadata.img`），先写 `.new`、`sync_all`、再 atomic rename。
- 防误操作：A/B 机型存在未合并更新快照时拒绝恢复（避免分区表与已映射设备不一致）；恢复前调用 `skyward_block::guard::check`；安装器运行期间拒绝备份/恢复；恢复成功后界面重新读取 super 分区列表并提示重启生效。备份只含分区表，不含任何分区数据，界面与文档都写明。
- UI：`SuperPartitions` 页新增「备份 super 分区表」行与「滑动以恢复分区表」确认条，15 个语言都有对应文案；`Confirm::SuperRestore`、`Action::SuperBackup`、`Effect::{BackupSuper,RestoreSuper}` 贯穿 UI 与运行时。

### 8.1 验证（第七轮）

| 检查 | 结果 |
|------|------|
| `cargo test --locked --offline -p skyward-lp --test ishtar` | 18 通过（新增备份原始字节往返、损坏备份拒绝两测） |
| `cargo test --locked --offline -p skyward-ui` | 547 通过（新增 super 页备份/恢复交互测试，15 语言字体覆盖测试通过） |
| 严格 clippy | 主机与 Android 目标均零警告 |
| ARM64 release 主程序 | 12,282,912 → 12,298,624 字节（+15,712）；dipper 压缩 ramdisk 34,192,049 → 34,198,958，lmi 34,645,609 → 34,651,369；64 MiB dipper 分区余量仍约 7.1 MiB |
| 镜像重建 | 仅云主机本地构建 dipper/lmi，GitHub Actions 仍为 disabled（见第 7 节） |

## 9. 第八轮：逻辑分区指定大小扩容与文件 SHA-256

第八轮补上两类实用操作：super 内逻辑分区不再只能一键扩到最大，可以按 MiB 输入想要的大小；文件管理器可以直接对普通文件计算 SHA-256 摘要。

- `skyward-lp::grow_to(super_dev, slot, name, bytes)`：校验目标 `bytes` 按 logical block 向上取整后大于当前大小且不超过 `room`，只修改并写回当前槽位 metadata，不触碰任何分区数据。`skyward-vab::grow_partition_to` 复用原有卸载、guard 检查、dm 重载与 `finish_growing` 流程。
- 自定义扩容入口在「高级 → 超级分区扩容 → 选分区 → 自定义大小」，页面显示当前大小与最大容量，只接受数字输入；无效输入分别提示为空、小于等于当前、超过上限。确认后与一键扩容一样先自动备份 super 分区表，再修改 metadata 并扩展支持原地扩容的 ext2/3/4、f2fs 文件系统。
- `filework::Task::Hash` 用 `sha2::Sha256` 以 1 MiB 缓冲读取文件，每块之间检查停止标志，并通过进度事件报告已读/总字节；`JobEnd::Hashed` 把摘要送回 `FileJob` 页面以独立信息卡显示。新增 `FileTask::Hash`、`Action::HashEntry`、`Effect::HashFile`，15 种语言加入 14 个新文案键并通过字体字形覆盖测试。

### 9.1 验证（第八轮）

| 检查 | 结果 |
|------|------|
| `cargo test --locked --offline -p skyward-ui` | 549 通过（新增自定义扩容输入校验/返回页测试、文件信息页哈希入口与摘要停留测试） |
| `cargo test --locked --offline -p skyward-lp --test ishtar` | 19 通过（新增 `grow_to` 指定大小、过小/过大拒绝测试） |
| `cargo test --locked --offline -p skyward-vab -p skyward-install -p skyward-block -p skyward-crypto` | 16 / 204 / 54 / 58 全部通过 |
| 严格 clippy | `cargo clippy --workspace --all-targets -- -D warnings` 与 Android `cargo ndk ... clippy --workspace --all-targets -- -D warnings` 均零警告 |
| ARM64 release 主程序 | 12,298,624 → 12,322,648 字节（+24,024，SHA-256 `a4f9962d7c75d7a42eb5733ff5a0b4b36c679f58b0ba18d10d8f6da3c60ce22c`）；dipper 压缩 ramdisk 34,198,958 → 34,211,660，lmi 34,651,369 → 34,662,139 |
| 镜像重建 | 提交 `43461c9`：dipper `.img` 67,108,864 字节 / SHA-256 `d40baaddf619e2335fd076ae6a07435fcef21e36d679e109a729f8aef8672f78`，zip 50,727,535 字节 / SHA-256 `d6d8de659825b39929284d1c16fed4be117cafc8797b33dbe84a796bdfd13efa`；lmi `.img` 134,217,728 字节 / SHA-256 `c5dc5fc849e1edc1e5763cc60f164823e716aebc33120be589eb821c3859af7e`，zip 58,426,510 字节 / SHA-256 `33f294c5f88a83b4c7fa41ad44dc15d7f16e173a00da7000630db12be7e629ce` |

## 10. 第九轮：ZIP 完整性校验与内容清单

第九轮把刷机包检查做得更完整：既能先看压缩包里装了什么，也能在刷入前确认压缩包没有损坏。两项功能都只读 ZIP，不解压到存储、不改动文件系统或分区。

- `skyward-install::verify_zip(archive, cancelled, progress)`：打开归档后按条目逐个读取解压流到 EOF，触发 zip 库的 CRC32 校验；统计条目数、文件数与解压总字节，按 1 MiB 分块检查取消标志并回报进度。损坏条目返回带条目名的上下文错误（如 `read hello.txt in ...`）。
- `skyward-install::list_zip(archive)`：读取中央目录，返回最多 `ZIP_LIST_LIMIT`（500）个 `ZipEntry { name, size, compressed, dir }` 及完整条目总数 `total`；不读取条目内容。
- 文件页的 `FileTask::VerifyZip` 复用文件任务页与后台 worker，新增 `JobEnd::ZipChecked(ZipReport)` 结果区，完成/失败/停止分别显示；`Screen::ZipList` 在长页中列出名称和大小，空包与超过 500 项分别提示。
- 刷前开关：`Install.verify_zip`（设置 JSON 持久化、默认 false）在安装页选项中出现；`before_package` 只对 `.zip` 安装包先调用 `verify_zip`，失败时调用 `report_zip_failed` 并通过既有 `abort_package` 停止当前刷机、暂停队列；`.img` 镜像安装包不受影响。15 种语言补齐 16 个新文案键并通过字体字形覆盖测试。

### 10.1 验证（第九轮）

| 检查 | 结果 |
|------|------|
| `cargo test --locked --offline -p skyward-install` | 205 通过（新增 ZIP 列表、整包 CRC 校验、取消及篡改载荷失败测试） |
| `cargo test --locked --offline -p skyward-ui` | 551 通过（新增 ZIP 列表/校验任务流程、刷前开关与失败提示、压缩包内容页滚动与空包相关测试；15 语言字体覆盖通过） |
| `cargo test --locked --offline -p skyward-lp -p skyward-vab -p skyward-block -p skyward-crypto` | 19 / 16 / 54 / 58 全部通过 |
| 严格 clippy | `cargo clippy --workspace --all-targets -- -D warnings` 与 Android `cargo ndk ... clippy --workspace --all-targets -- -D warnings` 均零警告 |
| ARM64 release 主程序 | 12,322,648 → 12,345,112 字节（+22,464，SHA-256 `22e28c6dffa6031e61d7a6195816e9785c35c9a7cb48ff3c6fd3ab4a27ea5b4c`）；dipper 压缩 ramdisk 34,211,660 → 34,219,359，lmi 34,662,139 → 34,671,930 |
| 镜像重建 | 提交 `3d3ef0b`：dipper `.img` 67,108,864 字节 / SHA-256 `ef3f56782f54bdef97c650995abdc027d840b5e7e127db135eea748b68ed26`，zip 50,738,473 字节 / SHA-256 `43f7a0a2cb1ba66c23134dd5c6bbe1cec48d0e9c61c85c2cd340c3525a1009ad`；lmi `.img` 134,217,728 字节 / SHA-256 `614eeab550bad30e45fe00cd59c825acc31c1faa39bbd901034f755e32f6d436`，zip 58,431,938 字节 / SHA-256 `be7b183ebafcf29a50063ece3a2cd38ef035991967cb76d7639805c081feeb2a` |


## 11. 第十轮：启动、绘制与列表排序优化

第十轮不加新界面功能，只删掉启动与日常操作里的实在开销：

- **字体改为只读内存映射**：`skyward-ui/src/font.rs::leak` 在 Android 与其他 Unix 目标上用 `libc::mmap(PROT_READ, MAP_PRIVATE)` 映射字体文件，不再用 `fs::read` 一次性读进堆再 `Box::leak`。`MiSansVF.ttf` 为 20,093,424 字节、`KirkMono-Regular.ttf` 为 270,456 字节，启动时省去 20,363,880 字节（约 19.4 MiB）的整份堆分配与拷贝，只按实际用到的字形触发缺页读入。Windows 等非 Unix 目标保留原读取回退；新增单测验证映射加载后的字体族、轴与字形 ID 和内置字节版本一致。
- **帧耗时日志默认关闭**：`skyward/src/ui.rs::show` 每画一帧原本都会取时钟、格式化并写一行 `eprintln!("frame ...")`。现在默认不取时钟、不格式化、不写 stderr；设置环境变量 `SKYWARD_TRACE_FRAMES=1` 时才恢复逐帧耗时输出，排查卡顿仍可用。
- **目录与模块排序缓存键**：`skyward/src/ui.rs::read_folder` 与 `scan_root` 把 `sort_by_key` 改成 `sort_by_cached_key`，每个条目的小写排序键只生成一次，文件夹优先与名称排序结果不变；大目录不再在每次比较时重复分配小写字符串。

### 11.1 验证（第十轮）

| 检查 | 结果 |
|------|------|
| `cargo test --locked --offline -p skyward-ui --lib` | 552 通过（新增字体映射加载一致性测试） |
| `cargo test --locked --offline -p skyward --bin skyward` | 23 通过 |
| 严格 clippy | 主机 `cargo clippy --workspace --all-targets -- -D warnings` 与 Android `cargo ndk ... clippy --workspace --all-targets -- -D warnings` 均零警告 |
| 主机微基准（不是真机数据） | 读取仓库内 20,093,424 字节 `MiSansVF.ttf` 20 次取平均：`fs::read` 整份读取约 16.05 ms/次，`mmap` 加触碰前 4 KiB 约 2.41 ms/次；仅用于说明启动拷贝被省掉，不代表手机实测启动耗时 |
| ARM64 release 主程序 | 12,345,112 → 12,346,144 字节（+1,032，SHA-256 `35f0eb0e78525a1c8da7e047e280cdbf7ae456641df976bcc804b7cabf327093`）；dipper 压缩 ramdisk 34,219,359 → 34,219,868，lmi 34,671,930 → 34,672,274 |
| 镜像重建（提交 `6232c0e`） | dipper `.img` 67,108,864 字节 / SHA-256 `c48e8e4c63840f0836d118ebba17a760a0c8a65542d99a1c2da2ea661d1445dc`；lmi `.img` 134,217,728 字节 / SHA-256 `3d2dd94b7f280bb0efc6a5f5138bce00efdabce38e9335e2a73c698dde81c66e`；两个镜像内嵌 `system/bin/recovery` 的 SHA-256 均回读为 `35f0eb0e78525a1c8da7e047e280cdbf7ae456641df976bcc804b7cabf327093` |
| 未验证 | 未上真机测启动耗时、帧率或内存占用；以上是主机单测、静态开销消除与打包验证，不虚构真机百分比 |
| 交付压缩包 | dipper `skyward-6232c0e-dipper-lineage-22.2-20261219.zip` 50,835,751 字节 / SHA-256 `a397d2d18959fd3daed887a2de98994621bd2e95cfb6b28c94c1197e0ecf32e2`；lmi `skyward-6232c0e-lmi-lineage-23.2-20261223.zip` 58,518,223 字节 / SHA-256 `273595c4c06df56595613597d7257b5eca3a5cbe3f3aa73b0a5bf2b22682b02f`，`unzip -tq` 均无错误 |


## 12. 第十一轮：自定义界面字体

第十一轮为恢复模式加入可持久化的自定义界面字体：

- **选字体**：文件管理器中打开 `.ttf`、`.otf` 或 `.ttc` 字体文件（扩展名不区分大小写），文件详情页新增「设为界面字体」；点击后由运行时校验、复制并生效。非字体文件与文件夹不显示该操作。
- **校验与保护**：`Fonts::check_bytes` 先要求字体族、版本名表可读，`ab_glyph` 可解析，且覆盖 `A-Z`、`a-z`、`0-9` 与常用 ASCII 标点；空文件、超过 64 MiB、缺基本拉丁字符或解析失败的字体都会被拒绝，当前字体保持不变，页面提示失败原因。
- **持久化与启动**：字体字节原子写到恢复存储的 `skyward/custom-font.ttf`（有 `/metadata` 用 `/metadata/skyward/custom-font.ttf`，小米 8 无 metadata 时用 `/cache/skyward/custom-font.ttf`），设置 JSON 增加 `custom_font`。下次启动在挂载存储分区时把字体字节读入内存并关闭文件后再卸载分区，`Fonts::load_owned` 接管字节，避免 mmap 占用挂载点导致卸载失败；文件缺失或损坏自动回退内置 MiSans 并提示。
- **切回默认**：设置 → 界面字体页显示当前字体族、版本与来源（内置/自定义）；自定义字体生效时提供「恢复默认字体」，删除持久化字体文件、换回内置 MiSans，并把 `custom_font` 写回 `false`。
- **语言与终端**：换用自定义字体后重新调用 `speak_only`，只提供该字体能画出语言名的语言；界面许可页对非 OFL 自定义字体改用自定义授权说明，不再误显示 MiSans 协议；终端等宽字体仍固定使用 KirkMono。
- **文案**：15 个语言文件均新增 `[custom_font]` 文案段，并通过字体覆盖与多语言结构测试。

### 12.1 验证（第十一轮）

| 检查 | 结果 |
|------|------|
| 主机 `skyward-ui` 单测 | **558 通过 / 0 失败**（新增设置持久化、字体校验、文件页动作、字体页、提示文案、owned 字体加载等测试） |
| 主机 `skyward` 主程序单测 | 23 通过 / 0 失败 |
| 严格 clippy | 主机 `cargo clippy --locked --offline --workspace --all-targets -- -D warnings` 与 Android `cargo ndk -t arm64-v8a --platform 30 clippy --locked --offline --workspace --all-targets -- -D warnings` 均零警告 |
| ARM64 release 主程序 | 12,379,136 字节（较第十轮 +33,000 左右，具体 12,346,144 → 12,379,136），SHA-256 `07be891e1a09ed01eaaeb4b11b7efbb388df6bc38dfa724ddf6b14d0d7b5688f`；dipper 压缩 ramdisk 34,236,610，lmi 34,689,076 |
| 镜像（代码提交 `ed7ad43`） | dipper `.img` 67,108,864 字节 / SHA-256 `21ac1168b100138086d1c543582f2953347e472183635ede6cad5062457275d1`；lmi `.img` 134,217,728 字节 / SHA-256 `3937bc3bb2ade676e0667501a6b302bb83aa951d6215d6297d8bb138587bf635`；两镜像内嵌 `system/bin/recovery` 回读 SHA-256 均为 `07be891e1a09ed01eaaeb4b11b7efbb388df6bc38dfa724ddf6b14d0d7b5688f` |
| 交付压缩包 | dipper `skyward-ed7ad43-dipper-lineage-22.2-20261219.zip` 50,851,173 字节 / SHA-256 `786a89284250ff5455a3b751bc72d052bb63740e101d911c2bc1162e5428c1d5`；lmi `skyward-ed7ad43-lmi-lineage-23.2-20261223.zip` 58,535,581 字节 / SHA-256 `8d32f89c247a7fa4da4b1d00c8e240431b2556d4bba48ccf2ca43dbb9784744a`；`unzip -tq` 均无错误 |
| 未验证 | 本功能通过主机单测、Android clippy 与本地镜像打包验证；尚未在真机上实际读取存储字体、切换自定义字体与重启回退，真机验收前不宣称已实机通过 |

## 13. 第十二轮：三款最新版核查与合入（Skyward 上游 / OrangeFox / TWRP）

本轮按「Skyward 主体 + TWRP / OrangeFox 独有功能」的既有方向，核查三款的最新更新并把能安全落地的部分合入 `fusion`：

### 13.1 三款核查结论

| 项目 | 核查结果（2026-12-31） | 处理 |
|------|------------------------|------|
| Skyward 上游 `kirklin/skyward` | `origin/main` 从 `99785c2` 前进到 `0fce28d`（2026-12-26），共 **10 个新提交**：多用户锁定保护修复、备份属性换行修复、pudding/annibale/popsicle（小米 17 系列）设备修复、CLI 启动 `recovery` 子命令修复、字体字形覆盖溢出修复、init 脚本 `//` 与 `/* */` 注释解析、模块依赖多来源查找、安装时统计已打开的库所在分区占用 | 全部 `git merge --no-ff` 合入；`main.rs` 与 `ui.rs` 两处冲突手工合并，保留 fusion 的安装 CLI、离页计时与上游 haptic/touch-resume 逻辑 |
| OrangeFox Recovery | 官网 peridot 最新仍为 **R12.0_10**（2026-12-15）；更新日志包含 Android 17 QPR2 合成密码 v4 解密、USB OTG 配置通道（CC）切换、zstd 源码构建等。源码主线 `fox_12.1` / `fox_16.0` 最新提交到 2026-12-26（锁定用户 FBE 备份保护、MTP 日期字符串、存储/侧载/ORS 修复等） | 移植 **合成密码 v4 解密** 与 **OTG CC 切换**；FBE 锁定用户备份与 MTP 日期两项核对后 Skyward 已有等价实现（`skyward-backup::archive` 的 `Keyed::Closed` 跳过与 `skyward-mtp` 的字符串日期），不重复引入 |
| TWRP 官方 `TeamWin/android_bootable_recovery` | 官方分支仍停在 `android-14.1`，最新提交 `426b7477`（2025-09-08）；没有 `android-15/16/17` 官方分支或 3.7.1_12 之后的新官方版本标签；第三方 Android 16/17 构建仍以 3.7.1 为底、多为机型补丁 | 官方无新通用源码可合入；此前已移植的第三方 TWRP 功能（队列、AVB、super 扩容、备份校验等 22 项）保持不动 |

### 13.2 新增功能 #23–#24

| # | 功能 | 来源 | 实现位置 | 说明 |
|---|------|------|----------|------|
| 23 | **Android 17 QPR2 合成密码 v4 解密** | OrangeFox R12.0_10 peridot 更新日志 / `OrangeFox/system/vold@ed212cd`，并对照 AOSP `b1df8c1a6074` 的 v4 提交 | `skyward-crypto/src/user.rs::{blob_layout,derived,file_secret,secret_gatekeeper_password}`；`skyward-crypto/src/data.rs::open_user_files` | `spblob` 现在读取 layout 3（Android 14–16，HMAC-SHA256）与 layout 4（Android 17 QPR2，HMAC-SHA512 取前 32 字节）：v4 的 synthetic password 按原始 64 字节使用而不是 128 字符十六进制，`fbe-key` 与 `sp-gk-authentication` 两个子密钥都改用 HMAC-SHA512 SP800-108。使用 AOSP `SyntheticPasswordTests` 的 v3/v4 已知向量做单测（v4 fbe-key `0d1dd533…c6d8`、gk `88f8e32c…ff84`）。旧版 layout 1/2 与未知 layout 仍拒绝。未实现 escrow 重建与 keystore-password，因为 Skyward 的解锁路径不需要它们。 |
| 24 | **USB OTG 配置通道（CC）切换自动启用** | OrangeFox R12.0_10 peridot `014c054`「Enable USB configuration channel toggling」 | `skyward/src/main.rs::{OTG_CC_TOGGLE_PATHS,enable_otg_cc_toggle,enable_otg_cc_toggle_at}`，`bring_up` 加载模块后调用 | 启动时若 `/sys/class/qcom-battery/cc_toggle` 或 `/sys/class/power_supply/battery/cc_toggle` 存在，就写入 `1` 打开 CC toggling；没有该节点的旧机型（如 dipper/lmi）自动跳过，写入失败只记 kmsg，不阻断启动。带单测验证只写已存在节点、不创建缺失节点。 |

### 13.3 验证（第十二轮）

| 检查 | 结果 |
|------|------|
| 主机 `skyward-ui` 单测 | **561 通过 / 0 失败**（合入上游后字体/页面/计时测试全绿） |
| 主机 `skyward` 主程序单测 | **26 通过 / 0 失败**（含新增 OTG CC 节点写入测试与上游 `starts_as_recovery` 测试） |
| 主机 `skyward-crypto` 单测 | **60 通过 / 0 失败**（新增 Android 17 QPR2 v4 已知向量与 layout 校验） |
| 严格 clippy | 主机 `cargo clippy --locked --offline --workspace --all-targets -- -D warnings` 与 Android `cargo ndk ... clippy --workspace --all-targets -- -D warnings` 均零警告 |
| ARM64 release 主程序 | **12,432,120 字节**，SHA-256 `e98ecd473b0ced97809be04ae7985aeb8c1600bc106df14227028f1142db3bb1`（较第十一轮 12,379,136 增加 52,984 字节，主要来自上游 10 个提交） |
| 镜像（代码提交 `6eaaf2a`） | dipper `skyward-dipper-r12.img` 67,108,864 字节 / SHA-256 `d51c83a97c3f29ca10ef8fae9d3c572fded8fb78ba04da9d0e1f0de99c1451aa`，压缩 ramdisk 34,263,606；lmi `skyward-lmi-r12.img` 134,217,728 字节 / SHA-256 `f777f57903d97d91128ef8bb182e2f7185eb5c1c945b41f5b392d4005fff7ad5`，压缩 ramdisk 34,716,120；两镜像内嵌 `system/bin/recovery` 回读均是 `e98ecd47…bb1` |
| 交付压缩包（`skyward-fusion-build/round12-delivery/`） | dipper `skyward-6eaaf2a-dipper-lineage-22.2-20261219.zip` 50,780,908 字节 / SHA-256 `457091d1247dce3bd2041cbf885daa2bc1aed633d92d7fcbc84e2c5ad096a14d`；lmi `skyward-6eaaf2a-lmi-lineage-23.2-20261223.zip` 58,477,077 字节 / SHA-256 `3dac64b2348a8e73ecc6ffb276067735c0bc44b621784fbca27b65d86ee41d72`；`unzip -tq` 均无错误 |
| 未验证 | 合成密码 v4 仅有 AOSP 已知向量单测与编译/打包验证，没有 Android 17 QPR2 真机加密数据可测；OTG CC 切换没有 peridot 或 OTG 配件可实测；三款更新均未做真机验收，不宣称实机通过 |

## 14. 第十三轮：dipper / lmi 底层切换到 Android 17

用户要求两台交付镜像的底层都改为 Android 17。官方 LineageOS 目前没有这两款的 Android 17 版本（dipper 停在 22.2 / Android 15，lmi 停在 23.2 / Android 16），因此改用仍保持 stock recovery 布局的 Android 17 底包，并用 `skyward-pack recovery` 重新打包：

| 机型 | Android 17 底包 | 核验结果 |
|------|-----------------|----------|
| `dipper` | Halcyon 17.0 Calla Beta 20261219-1028 官方构建的 `recovery.img`（64 MiB，SHA-256 `d586b34a19af346f2da410c0601d7be81393a1abf947d7a2329b042d212e854f`）；下载地址已写入 `devices/dipper.toml` 的 `[stock] image` | `skyward-pack list` 头为 `OsVersionPatch(17.0.0, 2026-12)`；`prop.default` 中 `ro.build.version.sdk=37`、`ro.system.build.version.release=17`、`ro.system.build.fingerprint=Xiaomi/halcyon_dipper/dipper:17/...` |
| `lmi` | Evolution X 17.0 20260728（12.0 Unofficial）ROM 包 `EvolutionX-17.0-20260728-lmi-12.0-Unofficial.zip` 内的 `recovery.img`（128 MiB，SHA-256 `a06bd0eb17ad9a53ea6cb45f2fee80026033107d73f2e60efdc26f7dad491f9d`）；原包在 SourceForge `evox-lmi` 项目，按 ZIP 中央目录只取 `recovery.img` 解压并校验，同时在 fork 的 `android17-stock` release 附上该镜像，`devices/lmi.toml` 的 `[stock] image` 指向该 HTTPS `.img` 地址 | `skyward-pack list` 头为 `OsVersionPatch(17.0.0, 2026-08)`；`prop.default` 中 `ro.build.version.sdk=37`、`ro.system.build.version.release=17`、`ro.system.build.fingerprint=POCO/lmi/lmi:17/...` |

- `devices/dipper.toml`、`devices/lmi.toml` 的 `[stock]` 版本、下载地址与恢复分区 SHA-256 已同步更新，并随镜像嵌入 `skyward/device.toml`；`cargo test --locked --offline -p skyward-config` 38 通过。
- 本轮未改 Rust 源码，ARM64 release 主程序仍是 `e98ecd473b0ced97809be04ae7985aeb8c1600bc106df14227028f1142db3bb1`，两台新镜像内嵌 `system/bin/recovery` 回读均为该 SHA-256。

### 14.1 验证（第十三轮）

| 检查 | 结果 |
|------|------|
| 配置校验 | `skyward-config` 38 通过 / 0 失败 |
| 镜像（配置提交 `c7fee04`） | dipper `skyward-dipper-a17.img` 67,108,864 字节 / SHA-256 `7f5c7849955fe2454c60f2754f525c018f5c4976b0333e606640fa462da9826f`，压缩 ramdisk 35,811,436；lmi `skyward-lmi-a17.img` 134,217,728 字节 / SHA-256 `8880976f81a8e9b4d959c4d445af5f8fcee2f5e487383fa4fdc1a52634f59e5e`，压缩 ramdisk 35,008,233；两镜像回读 `OsVersionPatch(17.0.0, ...)`、SDK 37，且内嵌 `system/bin/recovery` 均为 `e98ecd47…bb1` |
| 交付压缩包（`skyward-fusion-build/round13-delivery/`） | dipper `skyward-c7fee04-dipper-halcyon-17.0-20261219.zip` 59,136,502 字节 / SHA-256 `a46f37c04d273e0503c6551e51c92549a88c457b39fe02b3d531707c267a49ae`；lmi `skyward-c7fee04-lmi-evolutionx-17.0-20260728.zip` 56,246,931 字节 / SHA-256 `0a10450d7ec51bb9f3715755ca308268b31ef2d47e47559fff8735759db795c0`；`unzip -tq` 均无错误 |
| 未验证 | 两台新底包都只做了镜像头、`prop.default`、配置与打包回读验证；没有在真机上验证开机、触屏或解密，不宣称实机通过。原有 24 项融合功能保持不变。 |

## 15. 第十四轮：修复 dipper 启动失败（AVB 改为 RSA4096 签名）

小米 8（dipper）真机刷入第十三轮镜像后仍回 fastboot，而同机刷 Halcyon 原版 recovery 可以启动。对比镜像结构发现：Halcyon 原版、OrangeFox dipper R11.3 的 recovery 结尾都是 **已签名 vbmeta**（`SHA256_RSA4096`，algorithm 2，签名 512 字节），而 `skyward-pack` 之前写入的是 `algorithm NONE` 的未签名 vbmeta；小米 8 的 bootloader 不接受这种未签名 recovery。

- `crates/skyward-pack/src/avb.rs` 新增 `signed()`：调用随仓库携带的 `resources/avb/avbtool.py`（avbtool 1.3.0）执行 `add_hash_footer --algorithm SHA256_RSA4096`，保留底包的 rollback index（1），输出整分区镜像。
- `skyward-pack recovery` 新增 `--avb-key <PEM>`；不传时保留原未签名 footer 行为，CI（`.github/workflows/build.yml`）固定传 `resources/avb/skyward-avb-4096.pem`（测试签名密钥）。
- 其余内容与第十三轮 dipper 镜像逐字节一致（前 64,094,208 字节完全相同），只替换了 AVB footer。

### 15.1 验证（第十四轮）

| 检查 | 结果 |
|------|------|
| `skyward-pack` 单测 / clippy | 12 通过 / 0 失败；`cargo clippy --locked --offline -p skyward-pack --all-targets -- -D warnings` 零警告 |
| AVB 校验 | `avbtool verify_image`：`vbmeta: Successfully verified footer and SHA256_RSA4096 vbmeta struct`；`recovery: Successfully verified sha256 hash of recovery.img for image of 64094208 bytes` |
| 新镜像（dipper） | `skyward-r14-dipper-a17-signed.img` 67,108,864 字节 / SHA-256 `7326f09f16a2da0433b304e4aaa6b6eb3b05fa49b7ffc8a577872e762490ae01`；kernel 28,273,080、压缩 ramdisk 35,811,436；vbmeta offset 64,094,208、size 2,112、algorithm 2、rollback index 1 |
| 未验证 | 尚未真机刷入验证启动；`lmi` 未用新签名流程重打。 |


## 16. 第十五轮：dipper 综合排查与一次修复

第十四轮 `r14` 完整签名版和 `lite` 签名版刷入后仍回 fastboot；不再逐项试错，改为一次排除全部静态可查原因：

- **AVB 公钥不一致（主因）**：所有真机已确认可启动的 dipper recovery（Halcyon 原版、LineageOS 22.2、OrangeFox dipper R11.3）vbmeta 公钥 SHA-1 都是 `2597c218aae470a130f61162feaae70afd97f011`（AOSP RSA4096 testkey）；r13 是未签名（algorithm NONE）、r14 用自建测试密钥，均与 bootloader 已知可接受的结构不同。r15 改用 AOSP testkey 签名，vbmeta 公钥/SHA-256_RSA4096/rollback index 1/location 0 与 Halcyon 原版完全一致。
- **SELinux 策略保持原样**：进一步核对 Halcyon 原版 sepolicy，`recovery`(type 1192) 与 `su`(type 1583) 本来就在 permissive bitmap 中，无需改写；`devices/dipper.toml` 的 `permissive` 改为空，r15 内嵌 sepolicy 与底包逐字节相同，避免内核/init 加载改动策略的任何风险。
- **`/dev/block/by-name` 兼容**：Halcyon 的 `init.qcom.recovery.rc` 只在 `on fs` 建立 `/dev/block/bootdevice` 链接，而 Skyward 全局硬编码 `/dev/block/by-name`。在 `recovery()` 最开始新增 `ensure_by_name()`：若 `/dev/block/by-name` 不存在而 `/dev/block/bootdevice/by-name` 存在，立即建立符号链接，保证 BCB、super 挂载、guard、settings 等功能正常。
- **启动链静态验证**：用 qemu-user 加载 Halcyon 原版 Android 17 的 `/system/bin/linker64` 与全部依赖运行 r15 的 `system/bin/recovery`，程序正常启动；在 chroot 模拟根文件系统中完整跑到字体加载、配置解析、`dipper 0.6.1 recovery up ... asking for Menu`，仅因模拟环境没有 `/dev/dri/card0` 结束。Halcyon 内核为 4.19.325、已内置 `msm_drm`/SDE 与 ST FTS 触屏，真机具备该节点。
- 仅保留轻量字体 OpenSans 版（与 r14 lite 相同，功能不变），确保镜像大小低于 r14 完整版。

### 16.1 验证（第十五轮）

| 检查 | 结果 |
|------|------|
| ARM64 release 主程序 | 12,432,632 字节，SHA-256 `7bca35797e039ed9d24c0911546498a5255a442d3045fc3971d98fdd6dba6263` |
| r15 dipper 镜像 | `skyward-dipper-a17-r15-fixed.img` 67,108,864 字节 / SHA-256 `8aa529490f9ad90cb24ced2d3598c34a8ffad80b6545bfb9d5ab0deae16e64d1`；kernel 28,273,080、ramdisk 21,849,981、raw end 50,130,944 |
| AVB | 公钥 SHA-1 `2597c218aae470a130f61162feaae70afd97f011`（与 Halcyon 原版一致）、SHA256_RSA4096、rollback index 1 |
| 策略/ramdisk | sepolicy 与底包逐字节一致；648 个底包条目 0 丢失，新增 15 个 Skyward 条目 |
| `skyward-pack` / `skyward-config` 单测 | 12 通过 / 38 通过 |
| 未验证 | 尚未真机刷入；若仍回 fastboot，下一步必须取 pstore/上次启动日志，不再盲改。 |
