# 移植游戏安装器 - 夸克网盘及353V专属版

基于 [gizlet/installer-port](http://github.com/gizlet/installer-port) 的专属版（v0.2.7，app id `io.gizlet.installer-port-353v`）。

## v0.2.7 变更

- **修复：有确认层的机型上安装一直「操作失败」**。根因是确认条的输入顺序：按 A 后屏幕上画出 **3 个方向键**，必须**先按顺序输入这 3 个方向，最后才按 A**。直接按 A（或方向输错、按 A 时还按着别的键）算答错，系统会把本应用**锁到重启为止**——之后每次安装都被直接拒绝，而 v0.2.6 只显示一句英文原话，看不出是「需要重启」。
  - 现在识别这种锁定，明确提示「请重启掌机后重试：先按确认条上画出的 3 个方向键，最后再按 A」；安装等待中的横幅也改成同样的指引
  - 提示停留时间随文字长度延长（最长 11 秒），长句不再一闪而过
- `system.open` 现在和其他权限一起在**启动时**检查：缺失时主界面顶部直接显示「缺少权限：system.open」，不用等到安装失败才知道
- 商店页面（4 种语言）补充确认条的操作说明

## v0.2.6 变更

- **修复：安装时报「there is no hardware overlay here to confirm it on」，壳一个都装不上**。Gizlet OS 的 host 代理在 `store.install` 前必须让玩家在**硬件 overlay** 上确认（屏幕上画 3 个随机方向键 + A 的序列），入口是 `/dev/gizlet-osd`。353V 当前固件内核没有暴露这个节点，overlay 开不出来，代理直接返回 `user_cancelled`，**不回退到 Launcher 的对话框，什么都不装**。
  - 现在识别这条错误后，自动用 `system.open` 转到 **Launcher 自己的商店详情页**（`store/detail/<repo>`），在那里按 A 安装——Launcher 商店页的确认不依赖 overlay。安装完回到本应用，再装下一款
  - 商店页一次只能开一个：**批量安装（X）在本机上要一款一款装**，toast 会提示剩余数量
  - 同一行再按 A 直接走商店页，不再重复请求代理
  - 新增权限 `system.open`（gizlet.toml），缺失时提示去应用详情开启
  - 「已取消安装」不再掩盖真实原因：真正按 B 取消才显示「已取消」，其他 `user_cancelled` 显示主机原话

## v0.2.5 变更

- **修复：主机服务返回「rules path not found」**。Gizlet OS 的 host 代理解析 `assets.scan` 的 `rules_path` 时只看**已安装包根目录**（`/media/tf1/apps/<id>/`），而 exFAT TF1 上 launcher 会把除白名单外的所有文件打进 `payload.sqfs`，`rules/` 目录对代理不可见。0.2.1–0.2.4 的严格扫描和 0.2.4 的手动匹配都受此影响。
  - 打包时把两份规则文件镜像到 `about/rules/`（`about/` 是 launcher 少数会原样复制到包根的目录）
  - 扫描时先试 `about/rules/…`，代理返回 `not_found` 再回退 `rules/…`，兼容非 exFAT 布局
- 这个缺陷是上游 [gizlet/installer-port](http://github.com/gizlet/installer-port) 继承的（其 host_broker 单测把规则直接写在包根，绕过了 storage_v2 的打包流程）。

## v0.2.4 变更

- **手动匹配（X 键）**：在「未找到」的行上按 X 进入宽松匹配——后台用内容特征规则（`rules/asset-rules-manual.json`，`dirs` 为空 + 单特征文件锚点，不限目录名）扫描全部已索引存储卷，列出候选目录，按 A 确认绑定。绑定持久化在 `quark.json` 的 `manual_bindings`，下次扫描直接命中；行变「手动匹配 · 可安装」后按 A 正常安装
- **诊断增强**：刷新索引后若没有任何已索引存储卷，toast 直接提示「游戏卡未插入？」；未找到行的 A 键提示改为引导按 X 手动匹配
- 按键：X 在普通行=批量安装，在未找到行=手动匹配

## v0.2.3 变更

- **Store 分类改为 `utility`**：官方 manifest 枚举（category="app"）只允许 media/reading/productivity/learning/utility/developer/launcher——v0.2.2 尝试的 `tools` 不在枚举内导致 Store 发布 422。`utility` 合法且不命中 installer 隐藏规则，主屏（My Pocket）正常显示
- **游戏文件放置说明**：port 游戏放**游戏卡（TF2）的 `roms/ports/<游戏目录>/`**（注意 TF1 是系统应用卡），目录名和特征文件须匹配收录规则（如 `Stardew Valley/Stardew Valley.exe`），放好按 Y 刷新索引

## v0.2.2 变更（未发布，subcategories 校验失败）

- **Store 分类调整**：`subcategories` 由 `installer` 改为 `tools`——不再命中「Store 安装器」隐藏规则，主屏（My Pocket）应正常显示
- **下载/配置目录修复（v0.2.1 起）**：设备端配置与下载均落 `GIZLET_SAVE_DIR`（launcher 注入的 app 私有数据目录），不再出现「创建下载目录失败」

## v0.2.1 变更

- **修复设备端「登录成功但保存失败」**：设备上 app 装在只读卷（`/media/tf1` exfat ro），旧版把 `quark.json` 写 exe 旁必然失败。新版先探测 exe 目录可写，只读时自动落到进程工作目录（Gizlet 启动器指向 app 的 profile 数据目录 `profiles/<id>/apps/<app-id>/`，可写）
- **索引环节关联夸克网盘**：主界面扫描后，本地未找到的收录游戏会在已登录的夸克网盘自动搜索一次；网盘有资源的行显示「网盘可下载」徽标（文件名+大小），按 A 直接下载。登录成功后会自动重新探测

## 新增能力

### 1. 夸克网盘（Start 键进入，或点击右上角「START 夸克网盘」pill）
- **扫码登录**：自动拉起夸克二维码，手机夸克 App 扫码即可登录（Cookie 自动保存到 `quark.json`，下次免扫码）；A 重新生成二维码，B 返回
- **目录浏览**：登录后自动定位网盘 `/tf2` 目录（可配），L2/R2 翻页，面包屑可点击跳级，B 逐级返回
- **搜索**：X 打开内置键盘（纯按键 d-pad 移动 + A 输入 / Y 退格），搜索整个网盘
- **下载**：A 对文件直接下载（64KB 分块流式 + 进度条 + 可取消），完成后回主界面按 Y 刷新索引即可安装
- 下载目录：默认 `pan-downloads/`（设备端在 app profile 数据目录下；内部存储仅约 398M 可用，大文件下载完建议经 USB 拷到游戏卡），可配

配置文件 `quark.json`（优先 exe 旁（需可写），只读时落进程工作目录；或 `INSTALLER_PAN_CONFIG` 环境变量指定路径）：
```json
{ "cookies": {}, "root_dir": "tf2", "download_dir": "pan-downloads" }
```

### 2. 大字体（353V 3.5 寸屏优化）
- 设备端走 rayui 原生 `zoom`（640×480 默认 1.35 整体放大），可用 `INSTALLER_ZOOM` 微调（0.5–3.0）
- 文本级另可用 `INSTALLER_FONT_SCALE`（0.8–2.5）独立缩放

### 3. 触屏 / 鼠标支持（无键盘也能全功能）
- 所有按钮、列表行、标签页、面包屑、键盘键位均可点按（按下沿检测 + 逻辑坐标换算）
- 同时保持完整的纯按键操作

## 按键表

| 键 | 主界面 | 网盘界面 | 键盘 |
|---|---|---|---|
| A | 安装 / 启动 / 网盘下载 | 打开目录 / 下载 | 输入 |
| X | 批量安装 · 未找到行=手动匹配 | 搜索（开键盘） | 提交搜索 |
| Y | 刷新 L1 索引 | 退格 | 退格 |
| B | 退出 | 返回上级 / 关二维码 | 关闭 |
| L1/R1 | 筛选页 | — | — |
| L2/R2 | — | 翻页 | — |
| Select | 切换语言 | 切换语言 | — |
| Start | **进入夸克网盘** | 回主界面 | — |

## 本地运行（Windows 桌面，已验证）

```bash
# demo 模式（假网盘 + 假索引，无需登录）
INSTALLER_DEMO=1 INSTALLER_WINDOW=640x480 target/debug/gizlet-installer.exe
```

截图自检（自动退出）：
```bash
INSTALLER_DEMO=1 INSTALLER_WINDOW=640x480 INSTALLER_CAPTURE=main.png                 # 主界面
INSTALLER_DEMO=1 INSTALLER_WINDOW=640x480 INSTALLER_SCREEN=pan   INSTALLER_CAPTURE=pan.png     # 网盘
INSTALLER_DEMO=1 INSTALLER_WINDOW=640x480 INSTALLER_SCREEN=pan_qr INSTALLER_CAPTURE=qr.png     # 扫码
INSTALLER_DEMO=1 INSTALLER_WINDOW=640x480 INSTALLER_SCREEN=pan_kb INSTALLER_CAPTURE=kb.png     # 键盘
```

真实网盘：不带 `INSTALLER_DEMO` 直接运行，首次进入网盘界面扫码登录。

## 构建环境（Windows 无 MSVC/gcc 全离线交叉方案）

依赖：zig 0.17（`E:/gitee/MyWorkBuddy/_zhiban_build/zig/zig-x86_64-windows-0.17.1`）+ pip 的 cmake/ninja/libclang + rustup windows-gnu 工具链。

```bash
export BINDGEN_EXTRA_CLANG_ARGS="-I<zig>/lib/include -I<zig>/lib/libc/include/any-windows-any -I<zig>/lib/libc/include/generic-mingw"
export PATH="$PWD/scripts:/c/Users/joln/AppData/Roaming/Python/Python313/Scripts:$PATH"
export CMAKE_GENERATOR=Ninja
export CC=scripts/zig-cc.exe CXX=scripts/zig-cc.exe AR=scripts/zig-ar.exe
export LIBCLANG_PATH="C:/Users/joln/AppData/Roaming/Python/Python313/site-packages/clang/native"
export CFLAGS="-fno-sanitize=undefined"        # 关键：zig cc 默认开 UBSan，ring 链接会炸
cargo build
```

关键适配（`scripts/` 下，垫片源码在 `scripts/shims/*.rs`，用 `rustc -O` 编译为同名 .exe）：
- `zig-cc`（`scripts/shims/zig-cc.rs`）：目标感知垫片——过滤 cc-rs 的 4 段式 triple，按内容映射为 zig 三段 target（x86_64-windows-gnu / aarch64-linux-gnu 等），可用 `ZIG_TARGET` 强制覆盖
- `zig-ar` / `llvm-ar` / `llvm-ranlib` / `ranlib`（`scripts/shims/`）：cmake 在 Clang 分支只认 llvm-ar 命名
- `stat_compat`：zig 的 mingw 头文件把 `stat()` 重定向到 `stat64i32` 符号（rust 自带 mingw CRT 没有）。**在 `src/stat_compat.rs` 用 Rust + std::fs::metadata 实现**（主 crate 目标文件排在链接最前，任何库之后都能解析到；严格按 zig 头文件的 48 字节 `struct stat` 布局填充）。早期用 .o 注入链接的方案因 rustc 把附加库排在 rlib 之前被否决

测试：`cargo test` → 14 passed。

## 打包 .gzl（Gizlet OS 设备端）

```bash
GIZLET_RAYLIB_LIB=/path/to/runtime1-libdir scripts/package.sh
```

**前置条件（本机当前缺失）**：
1. Gizlet OS runtime 1 的 `libraylib.so`（来自设备固件，环境变量 `GIZLET_RAYLIB_LIB` 指向其目录）
2. 在 Linux/WSL 环境跑 `scripts/package.sh`（aarch64-linux-gnu 交叉 + `scripts/pack.py` 产出确定性 .gzl）

说明：本机曾尝试不带 gizlet-os 的独立 aarch64 Linux 构建，因 raylib 桌面 Linux 版需要 X11 开发头文件（本地无）而中止；设备端正规路径就是链接 runtime 自带的 libraylib.so，见上。

## 已知限制

- 夸克网盘 API 链路（扫码登录 / file sort / search / download）按公开端点实现并经 demo provider 联测 UI 全流程；**真实登录与下载尚未实测**（需要真实账号扫码），首次真实使用如遇字段变更按 `src/pan.rs` 日志排查
- 网盘根目录默认 `tf2`；找不到该目录时停在根目录并提示
- 中文界面字体来自 SEED 预置字形集，网盘文件名含生僻字符时可能显示为方块（SEED 已覆盖常用汉字与符号；UI 图标全部用纯图形绘制规避 emoji 缺字）
- `INSTALLER_SCREEN` 截图注入仅用于自检，不触发 worker 请求
