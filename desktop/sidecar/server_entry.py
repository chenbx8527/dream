"""Dream 本地服务的打包入口，供 Tauri 桌面端以 sidecar 方式启动。

等价于 `python -m uvicorn app.main:app`，区别是把监听地址、端口、前端静态目录
和配置目录交给环境变量控制，桌面端启动时再动态指定：

- `DREAM_HOST` / `DREAM_PORT`：监听地址与端口（桌面端会挑一个空闲端口）
- `DREAM_WEB_DIR`：前端静态文件目录（安装包里随应用一起分发）
- `DREAM_CONFIG_DIR`：配置与会话文件目录（放用户目录，避免写入 Program Files）
"""
from __future__ import annotations

import os
import sys
from pathlib import Path


def _bootstrap_paths() -> None:
    """补齐源码运行时的 sys.path 和默认目录。"""
    here = Path(__file__).resolve().parent
    repo_root = here.parent.parent
    server_dir = repo_root / "server"
    if server_dir.is_dir() and str(server_dir) not in sys.path:
        sys.path.insert(0, str(server_dir))

    exe_dir = Path(sys.executable).resolve().parent
    if not os.environ.get("DREAM_WEB_DIR"):
        for cand in (exe_dir / "web", repo_root / "web"):
            if (cand / "index.html").exists():
                os.environ["DREAM_WEB_DIR"] = str(cand)
                break
    if not os.environ.get("DREAM_CONFIG_DIR"):
        os.environ["DREAM_CONFIG_DIR"] = str(exe_dir / "config")


def _redirect_stdio() -> None:
    """无控制台模式下 stdout/stderr 是 None，把它接到日志文件上。"""
    config_dir = Path(os.environ.get("DREAM_CONFIG_DIR") or ".").expanduser()
    candidates = []
    if os.environ.get("DREAM_LOG_DIR"):
        candidates.append(Path(os.environ["DREAM_LOG_DIR"]))
    candidates.append(config_dir.parent / "logs")
    candidates.append(Path(os.environ.get("TEMP") or ".") / "dream-logs")

    stream = None
    for log_dir in candidates:
        try:
            log_dir.mkdir(parents=True, exist_ok=True)
            stream = open(log_dir / "server.log", "a", encoding="utf-8", buffering=1)
            break
        except OSError:
            continue
    if stream is None:
        stream = open(os.devnull, "w", encoding="utf-8")
    if sys.stdout is None:
        sys.stdout = stream
    if sys.stderr is None:
        sys.stderr = stream


def main() -> None:
    _bootstrap_paths()
    _redirect_stdio()

    os.environ.setdefault("PYTHONUTF8", "1")
    os.environ.setdefault("PYTHONIOENCODING", "utf-8")

    import uvicorn

    from app.main import app

    host = os.environ.get("DREAM_HOST", "127.0.0.1")
    port = int(os.environ.get("DREAM_PORT", "8000"))
    uvicorn.run(
        app,
        host=host,
        port=port,
        log_level="warning",
        access_log=False,
        timeout_keep_alive=75,
    )


if __name__ == "__main__":
    main()
