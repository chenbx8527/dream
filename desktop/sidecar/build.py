"""构建 Tauri 桌面端所需的 sidecar：把 server/ 打成独立的 dream-server.exe。

产物：desktop/src-tauri/binaries/dream-server-<target-triple>.exe
Tauri 会按目标三元组去匹配 externalBin，所以文件名必须带三元组后缀。

用法：python desktop/sidecar/build.py
"""
from __future__ import annotations

import platform
import shutil
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
DESKTOP = HERE.parent
BIN_DIR = DESKTOP / "src-tauri" / "binaries"


def _force_utf8_stdio() -> None:
    """让中文输出在 cp1252 / gbk 控制台上也不会炸（CI runner 默认就是 cp1252）。"""
    for stream in (sys.stdout, sys.stderr):
        reconfigure = getattr(stream, "reconfigure", None)
        if reconfigure is None:
            continue
        try:
            reconfigure(encoding="utf-8", errors="replace")
        except (ValueError, OSError):
            pass


def target_triple() -> str:
    if sys.platform != "win32":
        raise SystemExit("这个打包脚本只支持 Windows：安装包只发行 Windows 版")
    machine = platform.machine().lower()
    if machine in ("amd64", "x86_64"):
        return "x86_64-pc-windows-msvc"
    if machine in ("arm64", "aarch64"):
        return "aarch64-pc-windows-msvc"
    raise SystemExit(f"不支持的 CPU 架构：{machine}")


def ensure_pyinstaller() -> None:
    try:
        import PyInstaller  # noqa: F401
    except ImportError:
        print("[1/3] 安装打包依赖 PyInstaller ...")
        subprocess.check_call(
            [
                sys.executable,
                "-m",
                "pip",
                "install",
                "--disable-pip-version-check",
                "-q",
                "-r",
                str(HERE / "requirements-build.txt"),
            ]
        )


def main() -> None:
    _force_utf8_stdio()
    ensure_pyinstaller()
    triple = target_triple()
    BIN_DIR.mkdir(parents=True, exist_ok=True)

    print(f"[2/3] 用 PyInstaller 打包本地服务（目标 {triple}）")
    subprocess.check_call(
        [
            sys.executable,
            "-m",
            "PyInstaller",
            "--noconfirm",
            "--clean",
            "--distpath",
            str(HERE / "dist"),
            "--workpath",
            str(HERE / "build"),
            str(HERE / "dream-server.spec"),
        ]
    )

    built = HERE / "dist" / "dream-server.exe"
    if not built.exists():
        raise SystemExit(f"打包失败：没有生成 {built}")

    target = BIN_DIR / f"dream-server-{triple}.exe"
    shutil.copy2(built, target)
    print(f"[3/3] 已生成 {target}（{target.stat().st_size / 1048576:.1f} MB）")


if __name__ == "__main__":
    main()
