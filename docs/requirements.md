# iKuaiGroupSwitch 需求文档

> 新网络迁移、配置模板、DNS 防泄露验收和故障回滚见[家庭网络部署与恢复手册](network/README.md)。

## 1. 开发背景

在当前家庭网络架构中：

- **主路由与 DHCP 服务器**：爱快（`iKuai IK-Q3000`，`192.168.61.1`，系统版本 `4.0.318`），统一给局域网设备下发默认网关 `192.168.61.1` 与 DNS `192.168.61.10`。
- **DNS 服务器**：`Nec8`（`192.168.61.10`），运行 AdGuardHome（`:53`）→ SmartDNS（`:6053`，国内清单走直连 DoH/DoT，海外与未知域名经 Honk 代理解析，禁止直连回退）。
- **旁路由与透明代理**：`Nec8 OpenWRT`（`192.168.61.2`，`ImmortalWrt 25.12.2`，内核 `6.12.103`），运行官方 `Honk`（`v0.1.0-beta.8`，TC eBPF 透明代理），并由 `keepalived` 维护高可用 VIP `192.168.61.3`。

### 现有痛点

1. 需要按设备灵活控制哪些设备走科学上网（经 Honk 转发）、哪些保持直连（如 IoT、电视、家人手机等），避免全网走旁路由带来的故障放大风险。
2. 逐设备修改 DHCP 网关生效慢（需等待 120 分钟租期或手动断连重连 Wi-Fi）。
3. 每次进爱快 Web 后台手动加静态绑定、改 IP 对象、配分流规则操作繁琐，手机端操作体验差。

## 2. 实现目标与范围

### 2.1 核心目标

构建一个基于 **Rust + CPUI (`0.4.3`)** 的 **macOS + Android 双端原生客户端** `iKuaiGroupSwitch`：

1. **看见网络中的所有设备**：整合爱快在线终端、DHCP 租约与 DHCP 静态绑定，展示设备名称、IP、MAC、连接方式（5G/2.4G/有线）、在线状态、实时速率/累计流量，以及「随机 MAC（私有无线局域网地址）」提示。
2. **极简分组管理（核心职责）**：每台设备只有一个核心开关——**加入代理组 / 移出代理组**。
3. **自动联动爱快分流**：
   - 将设备加入代理组时：自动确保该 MAC 存在 DHCP 静态绑定（**保持原有网关/DNS 不变**，仅固定当前 IP）→ 将 IP 写入爱快 IP 对象（默认 `proxy_devices`）→ 确保指向 Honk IP（本次实测 `192.168.61.2`，可选 VIP `192.168.61.3`）的 LAN 下一跳五元组分流规则（默认 `proxy_to_honk`）已创建并启用。
   - 将设备移出代理组时：从 `proxy_devices` 移除该 IP（同步更新规则中的源 IP 列表。若分组为空，先删除 `proxy_to_honk` 规则，再在 `ref_count == 0` 时删除空 IP 对象，避免爱快下发空源规则或拒绝空 `group_value`；已建静态绑定保留，避免 IP 抖动）。
   - 全程**秒级生效，无需设备重连 Wi-Fi**。
4. **一键总开关 / 应急全直连**：支持一键暂停/恢复 `proxy_to_honk` 转发规则，当旁路由维护或故障时可立即让代理组全部回到直连。
5. **跨平台双端一致体验**：同一套 Rust + CPUI 代码同时编译 macOS 原生应用与 Android APK，自适应桌面宽屏与手机窄屏触控操作。

### 2.2 非目标（明确不做）

- 不管理 Honk 的节点、订阅或域名/规则分流（由 Honk 自身 / Doona UI 负责）。
- 不做逐设备 AdGuardHome 去广告开关。
- 不修改设备的 DHCP 网关或 DNS。
- 不在客户端内嵌入后端服务或数据库（直接直连爱快本地 REST API v4.0）。

## 3. 爱快 REST API v4.0 契约（已实测验证）

所有接口均通过 `Authorization: Bearer <token>` 认证，返回 JSON 信封：

```json
{
  "code": 0,
  "message": "Success",
  "results": { ... }
}
```

| 用途 | 方法与路径 | 关键字段说明 |
| :--- | :--- | :--- |
| 在线设备列表 | `GET /api/v4.0/monitoring/clients-online?limit=200&page=1` | `results.data[]`: `ip_addr`, `mac`, `hostname`, `comment`, `client_vendor`, `client_model`, `client_type`, `ssid`, `frequencies`, `upload`, `download`, `total_up`, `total_down`, `connect_num`, `static_status`, `interface` |
| DHCP 租约列表 | `GET /api/v4.0/network/dhcp/clients?limit=200&page=1` | `results.data[]`: `ip_addr`, `mac`, `hostname`, `interface`, `static_status`, `status` |
| DHCP 静态绑定列表 | `GET /api/v4.0/network/dhcp/static?limit=200&page=1` | `results.static_data[]`: `id`, `ip_addr`, `mac`, `tagname`, `hostname`, `interface`, `enabled` |
| 新增 DHCP 静态绑定 | `POST /api/v4.0/network/dhcp/static` | `{ "enabled":"yes", "interface":"lan1", "ip_addr":"...", "mac":"...", "tagname":"..." }` |
| IP 对象列表 | `GET /api/v4.0/ip-objects?limit=200&page=1` | `results.ip_data[]`: `id`, `group_name`, `group_value: [{"ip":"...", "comment":""}]`, `ref_count` |
| 新增 IP 对象 | `POST /api/v4.0/ip-objects` | `{ "group_name":"proxy_devices", "group_value":[{"ip":"192.168.61.101"}] }` |
| 更新 IP 对象 | `PUT /api/v4.0/ip-objects/{id}` | `{ "group_name":"proxy_devices", "group_value":[{"ip":"..."}] }` |
| 删除空 IP 对象 | `DELETE /api/v4.0/ip-objects/{id}` | 移出最后一台设备且 `ref_count == 0` 时删除（爱快拒绝空 `group_value`） |
| 五元组分流规则列表 | `GET /api/v4.0/routing/five-tuple-rules?limit=200&page=1` | `results.data[]`: `id`, `tagname`, `type`, `interface`, `nexthop`, `src_addr`, `dst_addr`, `dst_addr_inv`, `enabled`, `prio`, `protocol` |
| 新增五元组分流规则 | `POST /api/v4.0/routing/five-tuple-rules` | 见下方默认模板 |
| 更新分流规则 | `PUT /api/v4.0/routing/five-tuple-rules/{id}` | 以远端读回字段为基础更新 `nexthop` / `src_addr` / `dst_addr` / `enabled` |
| 暂停分流 | `DELETE /api/v4.0/routing/five-tuple-rules/{id}` | 仅删除本程序管理的指定规则，保留分组，恢复时重新创建 |

### 默认五元组分流规则模板

```json
{
  "tagname": "proxy_to_honk",
  "comment": "iKuaiGroupSwitch",
  "type": 1,
  "interface": "lan1",
  "nexthop": "<配置的 Honk IP>",
  "protocol": "any",
  "mode": 0,
  "iface_band": 0,
  "prio": 10,
  "enabled": "yes",
  "src_addr": { "custom": ["<成员 IPv4 地址>"], "object": [] },
  "src_addr_inv": 0,
  "dst_addr": {
    "custom": [
      "10.0.0.0/8",
      "172.16.0.0/12",
      "192.168.0.0/16",
      "100.64.0.0/10",
      "224.0.0.0/4"
    ],
    "object": []
  },
  "dst_addr_inv": 1,
  "src_port": { "custom": [], "object": [] },
  "dst_port": { "custom": [], "object": [] },
  "time": {
    "custom": [{ "comment": "", "start_time": "00:00", "end_time": "23:59", "type": "weekly", "weekdays": "1234567" }],
    "object": []
  }
}
```

> IP 分组保存成员，规则仅使用逐个列出的 IPv4 地址。禁止下发空源地址、网段、地址范围、LAN 网关、DHCP 网关、DNS、Honk 下一跳和设置中的额外保护地址。写入后核对源地址和转发目标，核对失败时尝试删除本程序管理的规则。

## 4. 功能需求

### 4.1 连接与设置（Settings）
> **原则**：所有连接地址、凭据与网络参数均**不写死在代码中**，首次启动留空或使用通用占位提示，用户在设置页填写并持久化到本地 `config.json`（修改后立即生效）。

- 爱快地址（必填，可配置，例如 `https://192.168.1.1` 或实际主路由地址）
- Bearer Token（必填，密码输入框，本地持久化，永不写日志）
- 忽略 HTTPS 自签名证书（可配置，默认开启以适配路由器自签名证书）
- 转发目标 Honk IP（必填，可配置，支持填写 VIP 或旁路由 IP）
- LAN 接口名（可配置，默认 `lan1`）
- IP 分组名（可配置，默认 `proxy_devices`）与分流规则名（可配置，默认 `proxy_to_honk`）
- 分流规则优先级（可配置，默认 `10`）
- 排除的私网/保留网段（可配置，逗号分隔 CIDR，默认通用 RFC 私网段 `10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,100.64.0.0/10,224.0.0.0/4`，也可自行精简或补充）
- 自动在加入代理组时创建 DHCP 静态绑定（可配置，默认开启）
- 自动刷新间隔（可配置，默认 `0` 关闭或自定义秒数，支持手动刷新按钮）
- 「保存并测试连接」与「一键初始化/同步分流规则」

### 4.2 设备列表与分组（Devices）
- 顶部概览卡片：连接状态、总设备数 / 在线数 / 代理组设备数、当前转发目标 IP、规则总开关（暂停/启用 `proxy_to_honk`）。
- 筛选标签：`全部` / `在线` / `代理组` / `直连`。
- 搜索框：按备注名、主机名、IP、MAC、厂商实时过滤。
- 每张设备卡片显示：
  - 名称（优先本地备注 → 爱快备注 → 主机名 → 厂商/型号 → `未知设备`）
  - 状态标签：`在线`/`离线`、`已静态绑定`、`随机 MAC`（检测 MAC 第二位为 `2/6/A/E`）
  - IP、MAC、连接信息（如 `5G:Moonlight` / `有线`）、上下行实时速率（在线时）
  - **代理组 Switch 开关**（切换时显示处理中状态，完成后弹出 Toast 反馈）
  - 展开/弹窗编辑本地备注名（方便识别无主机名的手机/平板）

### 4.3 代理组概览（Proxy Group）
- 单独标签页展示当前已在 `proxy_devices` 中的全部 IP（包含尚未匹配到在线/静态设备的孤儿 IP，支持一键移除）。
- 展示爱快当前 `proxy_to_honk` 分流规则状态（ID、目标 Honk IP、优先级、启停状态、排除网段）。

### 4.4 错误处理与可靠性
- 未配置 Token 或连接失败时，清晰提示并引导跳转到「设置」页。
- 所有写操作串行执行；操作失败时自动回滚界面开关状态并在顶部/Toast 显示真实错误信息。
- 避免并发操作导致覆盖其他设备的 IP。

## 5. 非功能需求

- **性能与体积**：CPU 渲染、空闲零重绘；macOS 与 Android 安装包轻量快速。
- **跨平台自适应**：宽度 ≥ 720px 采用宽屏双栏/多信息排版；窄屏（手机）采用垂直单列卡片 + 大触控区域 + 底部/顶部简洁标签切换。
- **隐私安全**：敏感 Token 仅保存在用户设备本地应用目录，不上传第三方，不写入 Git。

## 6. 验收标准

1. 项目目录 `/Users/ryan/Code/Rust/iKuaiGroupSwitch` 已初始化 Git，包含 `Agents.md` 与 `docs/requirements.md` 并完成首次提交。
2. `cargo test` 全部通过（覆盖：iKuai JSON 解析、设备合并与去重、随机 MAC 检测、分组增删与空组删除规则、五元组规则构建、本地配置序列化）。
3. `cargo clippy --all-targets` 无警告（或无关键警告）。
4. macOS 端：`cargo build --release` 成功生成可执行文件并能正常启动。
5. Android 端：`cd android && ./gradlew assembleDebug` 成功生成包含 `arm64-v8a` `libikuai_group_switch.so` 与 `INTERNET` 权限的 APK（`app-debug.apk`）。
6. 联调验证：使用真实爱快 `192.168.61.1` 只读接口验证解析兼容（未经确认不随意改动线上设备分组）。
