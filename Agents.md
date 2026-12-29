# iKuaiGroupSwitch — 开发与协作规范 (Agents.md)

## 1. 项目定位

`iKuaiGroupSwitch` 是一个基于 [DEEIX-AI/cpui](https://github.com/DEEIX-AI/cpui) (`0.4.3`) 构建的 **Rust 原生跨平台客户端（macOS + Android）**，用于管理家庭网络中爱快（iKuai 4.0）主路由的 **「代理设备分组」**：

- 查看局域网下已加入的所有设备（在线设备、DHCP 租约、历史/静态绑定设备）。
- 一键决定哪些设备**加入代理组**，哪些**不加入（保持直连）**。
- 加入代理组的设备，其非局域网流量由爱快通过 **LAN 下一跳策略分流** 转发到 **Honk 旁路由 IP**（默认 VIP `192.168.61.3`，也可在设置中改为 `192.168.61.2` 或任意地址）。

> **范围边界（克制原则）**：本程序**只做好设备分组与转发规则维护**。不集成节点订阅管理、不管理 Honk 内部规则、不做逐设备去广告开关、不改设备的 DHCP 网关字段（避免切换需要重连 Wi-Fi 或等租期）。

## 2. 真实家庭网络背景

```text
家庭终端 (iPad / 手机 / PC / IoT)
   │  DHCP 统一分配: GW = 192.168.61.1, DNS = 192.168.61.10
   ▼
iKuai 主路由 (192.168.61.1, IK-Q3000, v4.0.318)
   ├── 未加入代理组 ──► 直连宽带 WAN1 (不经过旁路由)
   └── 加入代理组 (IP 对象 `proxy_devices` + 五元组 LAN 下一跳规则)
           │  排除私网目的段: 192.168.61.0/24, 10.0.0.0/8, 172.16.0.0/12,
           │                  100.64.0.0/10, 224.0.0.0/4
           ▼
   Keepalived VIP (192.168.61.3) ──► Nec8 OpenWRT (192.168.61.2, ImmortalWrt 25.12.2 / Linux 6.12.103)
                                      └── Honk v0.1.0-beta.8 (TC eBPF 透明代理)
DNS 服务: Nec8 (192.168.61.10, Debian 12) ──► AdGuardHome (:53) ──► SmartDNS (:6053, 纯 IP DoH/DoT)
```

- 控制面**完全走 iKuai 本地 REST API v4.0**（`https://<router>/api/v4.0/...`，`Authorization: Bearer <token>`），不依赖本机安装 `ikuai-cli`。
- 切换设备代理状态时：自动为该 MAC 创建（或复用）DHCP 静态绑定（**保持 `gateway=192.168.61.1` / `dns=192.168.61.10` 不变**，仅固定 IP），随后增删 `proxy_devices` IP 分组并确保 `proxy_to_honk` 下一跳分流规则存在且已启用，实现**秒级生效、不重连 Wi-Fi**。

## 3. 技术选型与目录结构

- **UI 框架**：`cpui = "0.4.3"`（CPU 渲染、即时模式、零 WebView/浏览器运行时、支持 macOS 与 Android API 26+）。
- **HTTP/TLS**：`ureq` + `rustls`（纯 Rust，避免 OpenSSL 交叉编译；支持配置「信任自签名证书」以适配爱快默认 HTTPS 证书）。
- **序列化与持久化**：`serde` + `serde_json`；本地配置文件保存连接地址、Token、Honk 下一跳 IP、分组名、规则名、设备备注名与本地排除网段。
- **并发模型**：`cpui` 主线程只负责 UI 渲染与状态读取；所有网络 I/O 在后台工作线程通过 `std::sync::mpsc` 通信，并用 `cpui::Waker` 触发按需重绘（空闲零 CPU 占用）。

```text
iKuaiGroupSwitch/
├── Agents.md                     # 本文件：开发规范、上下文与工作流约定
├── Cargo.toml                    # 单 crate：同时产出 macOS bin 与 Android cdylib
├── docs/
│   └── requirements.md           # 详细需求文档（背景、目标、API 契约、验收标准）
├── src/
│   ├── lib.rs                    # 共享入口与 Android `android_main`
│   ├── main.rs                   # macOS 桌面端入口
│   ├── model.rs                  # 领域模型（设备、分组、配置、状态、随机 MAC 检测）
│   ├── config.rs                 # 本地配置读写（macOS Application Support / Android filesDir）
│   ├── ikuai.rs                  # iKuai REST API v4.0 客户端（设备拉取/静态绑定/IP 对象/五元组分流）
│   ├── service.rs                # 后台工作线程与命令编排（串行写操作 + 失败回滚/提示）
│   └── app.rs                    # CPUI 跨平台响应式界面（桌面宽松 / 移动端触控友好）
├── android/                      # Gradle 工程（引用 cpui 内置 Java Activity）
│   ├── build.gradle.kts
│   ├── settings.gradle.kts
│   ├── gradle.properties
│   └── app/
│       ├── build.gradle.kts
│       └── src/main/AndroidManifest.xml
└── tests/                        # 单元测试与 mock/协议解析测试
```

## 4. 安全与敏感信息红线

1. **严禁**将爱快 Bearer Token、路由器密码、签名私钥（`*.jks` / `keystore.properties`）、真实设备清单或本地配置文件（`config.json` / `config.local.json`）提交到 Git。
2. 所有网络请求默认带超时（建议连接 5s、读写 10s），不得在 UI 线程同步阻塞发起网络请求。
3. 写操作（添加/移除代理组、创建/停用分流规则、创建静态绑定）必须通过后台单线程**串行执行**，避免并发覆写 `proxy_devices` IP 列表。
4. **禁止写死环境参数**：路由器地址、Bearer Token、Honk 下一跳 IP、LAN 接口名、IP 分组名（建议 `proxy_devices`）、分流规则名（建议 `proxy_to_honk`）、排除私网网段与刷新间隔**全部必须通过 `AppConfig` 可配置并在设置页编辑**，程序中不得硬编码任何具体家庭 IP 或网段作为不可修改的常量。
5. 爱快写操作默认只管理用户在设置中指定的分组名与规则名，严禁误删或改动用户原有的其他 IP 对象或其他分流规则。
6. 删除/修改分流规则或 IP 分组前先拉取最新远端状态（read-modify-write），避免覆盖用户在爱快后台的手动调整。

## 5. Android & macOS 构建要点

- **macOS**：
  - `cargo build --release`
  - `cargo test`
  - `cargo clippy --all-targets`
- **Android**（需要 `aarch64-linux-android` target、`cargo-ndk`、JDK 17/21、Android SDK 36、NDK `28.2.13676358`）：
  - `AndroidManifest.xml` **必须**包含 `android.permission.INTERNET` 与 `android.permission.ACCESS_NETWORK_STATE`。
  - `android.app.lib_name` 对应 `Cargo.toml` 中的 `[lib] name`（不含 `lib` 前缀和 `.so` 后缀）。
  - `cd android && ./gradlew assembleDebug` 产出 APK（`app/build/outputs/apk/debug/app-debug.apk`）。
  - Android 端通过 `cpui::AndroidApp::internal_data_path()`（若可用）或环境变量/应用数据路径持久化配置。

## 6. 代码与 Git 规范
- 每次功能里程碑完成后执行 `cargo fmt --check`、`cargo clippy --all-targets`、`cargo test` 再提交。
- 每完成一个功能点或修复须提交 commit, Commit message 使用清晰的约定式前缀（`docs:` / `feat:` / `fix:` / `chore:` / `build:`）。
- 优先写小而清晰的函数，避免过度抽象；只实现需求文档内的功能，保持代码精简可读。
