use std::path::Path;

/// 把仓库根的 web/ 复制进 resources/，让安装包自带前端静态页面。
/// 这样 `tauri build` 不需要额外的手工准备步骤。
fn sync_web_assets() {
    let manifest = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".into());
    let manifest = Path::new(&manifest);
    let src = manifest.join("..").join("..").join("web");
    let dst = manifest.join("resources").join("web");
    println!("cargo:rerun-if-changed=../../web");
    if !src.is_dir() {
        println!(
            "cargo:warning=没有找到前端目录 {}，安装包里会缺少界面",
            src.display()
        );
        return;
    }
    if let Err(err) = copy_dir(&src, &dst) {
        println!("cargo:warning=复制前端静态文件失败：{err}");
    }
}

fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

fn main() {
    sync_web_assets();
    tauri_build::build()
}
