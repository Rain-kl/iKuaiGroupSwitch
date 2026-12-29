# 爱快 + Honk 家庭网络部署与恢复

2026-12-29 实网基线，适用于单 LAN、IPv4、旁路由与 DNS 同网段的部署。先恢复直连和 DNS，再用一台设备试分流。本文中的 IP 都是旧网示例。

**全网共用 DNS，只有代理组改变网站流量出口。** 普通设备也能获得海外域名的正确地址，访问该地址时仍走本地宽带。代理故障时，所有设备的海外及未知域名在缓存失效后会解析失败。暂停设备分流不会关闭这项 DNS 保护。

## 1. 两条路径

```mermaid
flowchart TD
    C["手机、电脑、IoT"] -->|DNS 端口 53| A["Nec8 · AdGuard Home<br/>192.168.61.10"]
    A --> S["SmartDNS · 127.0.0.1:6053"]
    S -->|国内清单| D["国内 DoH / DoT · 直连"]
    S -->|海外和未知| H["Honk DNS · 192.168.61.2:6053 TCP"]
    H -->|Proxy| F["Cloudflare DoH"]
    C -->|网站连接| R["爱快 · 192.168.61.1"]
    R -->|非代理组| W["WAN1 · 本地宽带"]
    R -->|代理组且目的未被排除| P["OpenWrt · Honk TC eBPF"]
    P -->|国内直连| W
    P -->|其他流量| X["Proxy · 代理节点"]
```

同子网终端直接访问 DNS，不经过爱快的 LAN 下一跳。爱快看到的是设备 IP，Honk 独立 DNS 入口看到的是 Nec8。现场抓包还发现，爱快把分流到旁路由的业务连接源地址改写成网关 IP。因此在爱快选择设备，在 SmartDNS 和 Honk 选择解析上游。客户端只操作爱快，无需把爱快令牌复制给其他主机。

## 2. 换网前填写映射表

| 角色 | 现场值 | 新环境应核对 |
|---|---|---|
| 爱快 IK-Q3000，4.0.318 | `192.168.61.1/24`，`lan1`，`wan1` | 实际网关、接口、网段和全部出口 |
| Nec8，Debian 12 / fnOS | `192.168.61.10` | 固定地址，默认网关指向爱快，放行 LAN 的 UDP/TCP 53 |
| Nec8 OpenWrt 虚拟机 | `192.168.61.2`，`br-lan` | 桥接 LAN，默认路由经爱快，启用 IPv4 转发，关闭旁路由 DHCP 服务 |
| Keepalived VIP | `192.168.61.3` | 可选。实测下一跳和 DNS 均为 **.2**，没有验证 VIP 接管 |
| 地址池 | `.100–.199` | 基础设施地址留在池外，按新网设备重新创建绑定 |
| 组件 | ImmortalWrt 25.12.2，Linux 6.12.103，Honk v0.1.0-beta.8，SmartDNS Release48.5，AdGuard Home v1.0.3 | 新版本先校验语法、网卡、TC 支持和 API 回读格式 |

替换下方模板中的旧网地址、接口和防火墙范围。没有 VIP 就删掉相关规则。如果启用 VIP，还须协调 Honk 监听地址、SmartDNS 上游、两端防火墙和备用机配置，单改爱快下一跳无法实现 DNS 高可用。

迁移前私下备份爱快配置、Honk 配置和数据目录、订阅及节点选择、OpenWrt DHCP 与防火墙、AdGuard Home 配置及过滤器、SmartDNS 配置和域名清单。保留本地管理入口。**不要把令牌、密码、订阅链接、私钥、设备名单或运行数据库提交到仓库。** 模板省略了凭据、管理面板和用户过滤规则。

## 3. 按依赖顺序恢复

### 第一步 · 打通基础网络和旁路由

1. 只开爱快 DHCP，暂不启用下一跳、强制 DNS 和 WAN 阻断。确认两台服务器能访问网关和公网。初装时先用可用的引导 DNS 下载依赖，不要让未就绪的 Honk 和 SmartDNS 互相等待。
2. 安装 Honk，恢复私有节点配置及名为 `Proxy` 的代理组，确认节点能用。现场 `Proxy` 的后备组为 `Final`，按 `score` 选节点。两组均应排除直连、无效节点和订阅提示项，故障时不能选 DIRECT。准备 `/usr/share/v2ray/{geoip,geosite}.dat`，核对 `/usr/share/honk/` 的链接。
3. 把 [OpenWrt 防火墙片段](35-honk-dns.nft) 放到 `/etc/nftables.d/35-honk-dns.nft`，先执行 `fw4 check` 再执行 `/etc/init.d/firewall reload`。现场 LAN 默认允许入站，此片段仅允许 Nec8 访问 TCP 6053。默认拒绝 LAN 的环境还需显式允许该来源。不要将 53、6053 或管理端口暴露到 WAN。
4. 将 [Honk 配置片段](honk.dae.example) 合并进 `/etc/honk/config.dae`，保留自己的订阅和代理组。首次新增或改变 `dns.bind` 必须重启，执行 `/etc/init.d/honk restart`。只改路由时可执行 `honk-core reload --data-dir /etc/honk/data`，用 `logread` 确认提交成功。

Honk 的独立 TCP 入口只接收 SmartDNS 转来的查询，全部经 Proxy 到 Cloudflare DoH。透明捕获的 DNS 另按 `geosite:cn` 走国内 DoH，其余走代理 Google DoH。节点主机名使用独立的 `node_host` 直连加密解析，避免先有代理才能解析代理节点的循环。不要恢复“海外应答含国内 IP 就交回本地重查”的旧逻辑。

现场网关做了源地址转换，模板中 `sip(192.168.61.1)` 的规则依赖此行为。新路由须抓包确认。国内 IP 和私网的直连规则要保留 `!dport(53)`，指定加密 DNS 的代理规则放在宽泛直连之前。现场阻断 UDP 443，让支持回退的客户端改用 TCP。

### 第二步 · 在 Nec8 恢复 DNS

先从 Nec8 测试 `dig +tcp @192.168.61.2 -p 6053 www.google.com A`。有正常答案再继续。普通终端直接访问该端口应失败。

**生成国内清单。** 从 OpenWrt 取同一版本的 `geosite.dat`，在本目录运行下列命令。仅导出 `cn` 中的域名后缀，排除与 `geolocation-!cn` 完全同名的后缀。精确域名和正则不会被扩大为后缀。父后缀仍会匹配子域，例如 `.cn`。更新 geosite 后需要重新导出并验证。

```sh
python3 export-domestic.py /path/to/geosite.dat > domestic.list.new &&
  test -s domestic.list.new &&
  wc -l domestic.list.new
grep -Fx -e baidu.com -e bilibili.com -e cn domestic.list.new
```

旧网基线为 6,517 条，清单 SHA-256 为 `3489a2f5242c0ab7971f6d2e92651dd22e554753c80d877fa46c85af2b0e6d10`。新版本条数可能变化。检查后将清单安装到 Nec8 的 `/etc/smartdns/domestic.list`。

1. 合并 [SmartDNS 模板](smartdns.conf.example) 到 `/etc/smartdns/smartdns.conf`。国内加密上游必须全部带 `-exclude-default-group`，默认组仅保留旁路由 TCP 6053。清除旧的海外名单、明文备用上游和其他配置文件中的默认服务器。关闭过期应答和默认测速，保留国内测速。现场禁用 AAAA 返回。
2. 先在独立端口验证，再停止 SmartDNS，备份移走旧 `/var/cache/smartdns/smartdns.cache`，启动并检查 `systemctl is-active smartdns`。用 `dig @127.0.0.1 -p 6053` 分别查询百度、Google 和 `example.net`。
3. 将 [AdGuard Home 片段](AdGuardHome.yaml.example) 合并到现有 `dns` 节，保留账号和过滤规则。现场文件为 `/vol1/@appdata/AdGuardHome/AdGuardHome.yaml`。先对候选文件执行 `AdGuardHome --config <候选文件> --work-dir <数据目录> --check-config`。停止服务后再替换并启动，避免运行中的服务回写旧值。fnOS 对应命令为 `appcenter-cli stop AdGuardHome` 和 `appcenter-cli start AdGuardHome`。检查上游与引导 DNS 均仅指向本机 6053，`fallback_dns` 为空，客户端专用上游没有绕过规则。
4. 从普通终端验证 `dig @192.168.61.10 www.baidu.com` 和 `dig +tcp @192.168.61.10 www.google.com`。通过后在 OpenWrt 的 dnsmasq 开启 `noresolv`，唯一公网转发服务器设为 `192.168.61.10`，保留本地域，重启 dnsmasq。检查生成配置中有 `no-resolv` 和 `server=192.168.61.10`。

**防止 Nec8 和 Docker 绕过 DNS。** 已观察到应用直接请求公网 53。以下独立 nftables 表把本机和 Docker 网桥的公网 UDP/TCP 53 重定向到本机 53，保留私网、回环及 Tailscale 地址。按实际网桥名调整，确保 AdGuard Home 能接收来自容器的请求。仅在两层解析正常后安装，以 root 在 Nec8 执行。

```sh
nft -c -f nec8-dns-guard.nft
install -m 644 nec8-dns-guard.nft /etc/nec8-dns-guard.nft
install -m 644 nec8-dns-guard.service /etc/systemd/system/
systemctl daemon-reload
systemctl enable --now nec8-dns-guard
nft list chain inet nec8_dns_guard to_dns
```

文件见 [nftables 规则](nec8-dns-guard.nft) 和 [systemd 单元](nec8-dns-guard.service)。不要执行全局 `flush ruleset`。改已有规则后重新校验并重启本单元，重启主机或重载防火墙后复查计数器。

### 第三步 · 在爱快接管 DNS

| 设置位置 | 现场参数 |
|---|---|
| DHCP 服务端 | 网关 `.1`，DNS 只下发 `.10`，不要填外部备用 DNS |
| DNS 设置 | 开启加速，`cachemode=0`，首选和备选均为 `.10`，`proxy_force=1`，`forbid_dns_4a=1`，TTL 300 秒 |
| ACL | `NoWanTCP53`，IPv4、forward、源 `192.168.61.0/24`、出接口 `wan1`、TCP **目的端口 53**、drop、优先级 30、全天 |

先让测试设备续租并检查网关、DNS，再开启强制代理。现场强制 DNS 仅接管了 UDP 53，因此另设 WAN ACL 阻断普通设备直出 TCP 53。不要阻断访问内网 DNS 的 TCP 53。多 WAN 需逐出口覆盖。4.0.318 写 DNS 配置时应保留原记录 ID 和其他字段，写后回读。

### 第四步 · 最后启用设备分流

在客户端「设置」填写新网爱快地址和本地令牌，Honk 填旁路由实际 IP，LAN 选实际接口。分组 `proxy_devices`，规则 `proxy_to_honk`，优先级 10。开启自动静态绑定，将备用旁路由、VIP 等地址加入「额外保护的 IP」。排除目的网段为 `10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,100.64.0.0/10,224.0.0.0/4`，按新网补充。

先加入一台测试设备。IP 分组记录成员，五元组规则使用 `type=1`、`protocol=any`、`src_addr.custom` 逐个列出成员 IP，`src_addr.object` 留空，源不取反、目的取反。对照[请求模板](../requirements.md#默认五元组分流规则模板)回读。切换时固定当前 IP，不改 DHCP 网关和 DNS。不要复用旧网成员或旧规则 ID。

**曾发生全网断网。** 旧规则使用分组名引用，组外 DNS 和旁路由流量也被转回旁路由，抓到 TTL 64 递减至 1。API 返回停用成功后新连接仍循环，删除规则后恢复。禁止下发空源、网段、地址范围或只填对象名的规则。暂停或移除最后一台设备时删除本程序管理的规则，保留已有静态绑定。手动改分组后需同步源列表。

## 4. 验收与故障演练

两台终端分别入组和保持直连，关闭测试端其他 VPN、私人中继和自定义加密 DNS，或明确绑定测试网卡。使用新连接，避免旧连接与缓存影响结果。

```sh
# 两台都执行。先核对系统实际 DNS，再对照显式指定的家庭 DNS。
dig @192.168.61.10 www.baidu.com A
dig +tcp @192.168.61.10 www.google.com A
dig @192.168.61.10 whoami.ds.akahelp.net TXT
curl -4 --noproxy '*' --max-time 8 -sS https://www.cloudflare.com/cdn-cgi/trace | grep '^loc='
curl -4 --noproxy '*' --max-time 8 -sS -o /dev/null -w '%{http_code}\n' https://www.google.com/generate_204
# 带唯一标签检查绕过，按同一查询名核对 SmartDNS 日志。
label=ik-$(date +%s)
dig @8.8.8.8 "$label.example.net" A +tries=1 +time=4
dig +tcp @223.5.5.5 "$label.example.org" A +tries=1 +time=4
```

| 检查 | 2026-12-29 现场结果 |
|---|---|
| 同一台 Mac 的有线入组、Wi-Fi 未入组，访问同一个 Cloudflare IP | 有线 JP，Wi-Fi CN。迁移后应与所选节点和本地宽带出口相符 |
| 百度、B 站 | 两侧均 200 |
| Google、YouTube 连通性探测 | 入组 204，直连超时。直连能否访问取决于当地网络 |
| 指定外部 UDP 53 | 两侧唯一查询名均出现在 SmartDNS 日志。普通设备公网 TCP 53 超时，内网 TCP 53 正常 |
| 代理组指定外部 TCP 53 | 实测有应答，WAN ACL 不覆盖转给旁路由的流量，应在 Honk 侧检查透明接管 |
| Nec8 本机与容器 | 修复后抓包 70 秒，重定向计数增加 28，观察范围内没有外发公网明文 DNS |
| 故障时新查询 | 阻断 Nec8 到 Honk TCP 6053 约 2.7 秒，海外及未知域名均 SERVFAIL，国内仍应答，解除后恢复 |

检查 `/var/log/smartdns/smartdns.log`。百度应为 `group: domestic`，Google 和清单外域名应为 `group: default`。在 Nec8 上联和 OpenWrt 虚拟网卡分别抓包，核对随机查询名是否出现在到旁路由的 TCP 6053，核查是否有公网 UDP/TCP 53 及意外直连 DNS 上游。可用 `tcpdump -ni any 'port 53 or tcp port 6053 or port 853'`，另查已配置 DoH 目标的 443 流量。随机子域名返回 NXDOMAIN 属于有效应答，不能仅凭查询成功判定无泄露。

安全演练可复制 SmartDNS 配置到临时目录，绑定 `127.0.0.1:16054`，关闭持久缓存和 UI，单独指定日志，将唯一默认上游改为未监听的 `127.0.0.1:16099`。用 `smartdns -f -p - -c <临时配置绝对路径>` 启动，向 16054 查询未缓存域名。国内应答、海外和未知失败才通过。完整链路故障演练会短时影响全网，安排维护窗口和自动恢复。

**验证边界**：客户端自带的 DoH、DoT、VPN、同网段其他 DNS 和 IPv6 可能绕过既有策略。此次未证明所有应用零泄露。开启 IPv6 时需另查 RA、DHCPv6、IPv6 ACL 与代理出口。LAN 内的 53 和 Nec8 到旁路由的 6053 仍为明文，仅在可信内网使用。

## 5. 回滚与现场备份

- **全网断网或环路**：经管理 IP 登录，先点「暂停分流」，检查五元组列表中指定规则已消失。必要时以 `ikuai-cli routing stream five-tuple list -f json` 重新定位，核对名称、注释和 ID 后仅删除故障规则。不要清空全部规则或分组。
- **国内正常、海外解析失败**：依次测 Nec8 本机 6053、旁路由 TCP 6053、Honk 代理节点和防火墙来源地址。优先修复代理，禁止自动添加公网备用 DNS。
- **全部解析失败**：查 AdGuard Home 53、SmartDNS 6053、国内清单与服务日志。需撤销本轮变更时先恢复各端已知可用配置，确认替代 DNS 可用，再按需撤销爱快新增 ACL、强制代理及 `systemctl disable --now nec8-dns-guard`。恢复旧 DNS 回退设置会失去防泄露保证。
- **旧网留存**：Nec8 的 `/root/dns-strict-zKDYZZXp/`、OpenWrt 的 `/root/dns-strict-20261229-2156/` 是本轮切换前备份。更早的 Honk 入口与 SmartDNS 配置分别在两机 `/root/honk-dns-backup-20261229-2143/` 和 `/root/smartdns-backup-20261229-2143/`。Mac 的 `~/Library/Application Support/iKuaiGroupSwitch/dns-20261229-2203/` 保存爱快 DNS 和 ACL 快照。备份分属不同阶段，不能整套覆盖新网络。

参考 [Honk v0.1.0-beta.8 DNS 配置](https://github.com/daeuniverse/honk/blob/v0.1.0-beta.8/doc/zh/reference/dns.md)、[SmartDNS 配置样例](https://github.com/smartdns/smartdns/blob/master/etc/smartdns/smartdns.conf)、[AdGuard Home 配置](https://github.com/AdguardTeam/AdGuardHome/wiki/Configuration)、[爱快 DNS 设置](https://m.ikuai8.com/support/ymgn/lyym/wlsz/dns.html)。
