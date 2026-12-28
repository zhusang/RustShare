# RustShare · Linux x64

适用于 Linux x86_64 上的 Docker Engine 和 Docker Compose v2。浏览器供访客取件、交件，管理员在服务器本机或 SSH 终端中操作。网页、PDF 阅读器和管理命令均已内置。

## 首次运行

将下载的 ZIP 和同名 .sha256 文件放在一起，执行 `sha256sum -c 文件名.zip.sha256` 校验。解压后在含有 compose.yaml 的目录运行以下命令。示例使用普通用户创建目录。

```bash
docker image load -i rustshare-0.4.0-linux-amd64.tar
mkdir -p data/课程资料 data/收件箱 config
chmod 700 config
cp .env.example .env
id -u
id -g
```

编辑 .env，按实际情况填写以下设置。

| 设置 | 用途 |
|---|---|
| RUSTSHARE_HOST_IP | 默认 127.0.0.1 供本机测试。手机访问时改为服务器在可信局域网的私有 IPv4，例如 192.168.1.20 |
| RUSTSHARE_PORT | 宿主机的空闲端口，默认 8787 |
| RUSTSHARE_UID、RUSTSHARE_GID | 填入有目录权限的非 root 用户和组的数字 ID，默认均为 1000 |
| RUSTSHARE_DATA | 共享数据目录，容器内为 /data。默认 ./data，也可填写 NAS 上现有目录的绝对路径 |
| RUSTSHARE_CONFIG | 私有配置目录，容器内为 /config。默认 ./config，需要读写权限 |

两个目录必须已存在，且应彼此独立。只挂载准备分享的文件，写入和收件目录必须允许上述用户写入。修改 .env 后重新运行 `docker compose up -d`。更换外部地址或端口后需重新发送链接。

```bash
docker compose up -d
docker compose exec rustshare rustshare status
docker compose exec rustshare rustshare share add /data/课程资料 --mode read
docker compose exec rustshare rustshare share list
```

第一个 rustshare 是 Compose 服务名，第二个是容器内的命令。复制输出中的 HTTP 地址给访客。可用 `docker compose exec rustshare rustshare --help` 查看帮助。

## 管理分享

下面定义一个当前终端会话可用的简写。将示例中的 ID 换成 `share list` 第一列的完整标识。每个示例使用相应的目录或文件。

```bash
rustshare() { docker compose exec rustshare rustshare "$@"; }

rustshare share add /data/报告.pdf --alias report --expires 3600
rustshare share add /data/甲.pdf /data/乙.pdf --password
rustshare share add /data/收件箱 --mode inbox --max-mb 256 --expires 86400
rustshare share add /data/小组 --mode private --user 小林 --writable
rustshare share edit ID --mode exchange --password --listed false
rustshare share edit ID --clear-password --expires 0
rustshare user set ID 小李
rustshare user set ID 小林 --writable
rustshare user remove ID 小李
rustshare share pause ID
rustshare share resume ID
rustshare share remove ID
rustshare stop
rustshare start
rustshare logs
```

- 模式 read 只读，exchange 读写，private 仅账号，inbox 只能收件。目录默认长期只读，选定文件默认 1 小时，收集任务默认 24 小时。收集任务使用独立目录，不能和其他分享互相包含。
- --expires 是从保存起算的秒数，0 为长期。已过期分享先用 share edit 更新时限。--max-mb 设置每个文件的上传上限，默认 2048 MB。
- 目录名链接可用 --name 修改，--listed true 或 false 控制首页展示。文件链接用 --alias，留空字符串恢复随机地址。share remove 保留原文件。
- --password 交互输入访客密码。user set 每次都输入新的账号密码，默认只读，--writable 允许写入。private 必须至少保留一个账号。自动化可使用 `docker compose exec -T` 从标准输入逐行提供密码，访客密码在前，账号密码在后。
- stop 关闭访客 HTTP 服务，管理命令保持可用。start 恢复已启用且未过期的分享。没有有效分享时应用不监听 HTTP。新增分享会启动服务，先前全局停止的其他分享会保持暂停。
- 仅限可信局域网使用。HTTP 传输不加密。用独立临时密码，不要把端口映射到公网。容器的本地套接字仅供管理，不要对外映射或挂载。

## 升级和排查

等传输结束后执行 `docker compose down`，备份 config，再导入新镜像并更新 compose.yaml。保留 .env、数据和配置目录，执行 `docker compose up -d`。服务启动时沿用 shares.json，传输记录只保存在当前进程中。

运行 `docker compose logs rustshare` 查看启动错误。若原文件被移走，请恢复文件，或先用 stop 暂停服务，移除无效分享后再 start。若本机可访问但手机无法连接，请检查 .env 中的主机地址、防火墙及访客 Wi-Fi 隔离。
