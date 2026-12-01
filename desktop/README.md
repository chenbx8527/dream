# Dream 桌面端（Tauri）

把网页版 Dream 打包成 **一个 Windows 安装包**：双击 `Dream_1.1.0_x64-setup.exe`
装完，从开始菜单点开就是完整界面，不用装 Python、不用开命令行窗口。

## 它是怎么工作的

```
Dream.exe（Tauri 外壳，Rust）
   ├─ 启动时挑一个空闲端口
   ├─ 拉起内置的 dream-server.exe（PyInstaller 冻结的 FastAPI 服务）
   ├─ 轮询 /api/healthz，确认服务真的能响应
   └─ 把窗口导航到 http://127.0.0.1:<端口>
```

几个关键设计：

- **配置与会话放在用户目录** `%APPDATA%\Dream\config`，不写安装目录：
  NSIS 默认装到 `Program Files` 之外的用户目录，但用户目录才是永远可写的。
- **端口是动态的**，不会和「用 `启动助手.bat` 跑着的那份」抢 8000。
- **退出时按进程树收尾**（`taskkill /T`），不留后台服务。
- **日志**：`%APPDATA%\Dream\logs\server.log`（服务）与 `sidecar.log`（外壳转存）。

## 目录

| 路径 | 作用 |
| --- | --- |
| `dist/index.html` | 启动页：等服务起来之前显示的那一屏 |
| `src-tauri/src/main.rs` | 外壳：拉服务、探活、导航、退出清理 |
| `src-tauri/tauri.conf.json` | 打包配置（NSIS 安装包、随包资源、sidecar） |
| `src-tauri/icons/` | 应用与安装包图标（由 `icon.ico` 提供安装包图标） |
| `sidecar/server_entry.py` | 被打包的服务入口（读 `DREAM_*` 环境变量） |
| `sidecar/build.py` | 用 PyInstaller 生成 sidecar 到 `src-tauri/binaries/` |

## 自己构建安装包

需要：**Python 3.11+**、**Node.js 18+**、**Rust 1.77+**（含 MSVC 工具链）。

```powershell
# 1) 打本地服务（生成 src-tauri/binaries/dream-server-<triple>.exe）
python desktop/sidecar/build.py

# 2) 装打包工具
cd desktop
npm install

# 3) 出安装包
npm run tauri build
# 产物：desktop/src-tauri/target/release/bundle/nsis/Dream_1.1.0_x64-setup.exe
```

只想跑一下看看效果（不打包）：

```powershell
python desktop/sidecar/build.py
cd desktop
npm install
npm run tauri dev
```

> 前端静态文件由 `src-tauri/build.rs` 在构建时从仓库根的 `web/` 自动复制到
> `src-tauri/resources/web`，不需要手工同步。

## 和网页版的区别

| | 网页版 | 桌面版 |
| --- | --- | --- |
| 运行前提 | 装 Python 3.11+ | 无（安装包自带） |
| 启动方式 | 双击 `启动助手.bat` | 开始菜单 `Dream` |
| 界面 | 浏览器打开 127.0.0.1:8000 | 应用窗口内嵌 |
| 配置位置 | 仓库内 `config/` | `%APPDATA%\Dream\config` |

功能完全一样：桌面端只是把同一套 Python 服务和同一份前端页面装进了壳里。
