//! 构建脚本：把应用图标嵌入 Windows 的 `winc.exe`，文件管理器、文件关联和任务栏都从这里取图标。

#[path = "build_icon.rs"]
mod build_icon;

use std::env::var;
use std::path::Path;
use std::process::Command;

/// 图标组的资源编号，运行时按此编号加载窗口图标（见 `App::resumed`）。
const ICON_GROUP: u16 = 1;
/// 应用图标的路径，相对于本 crate 的目录。
const ICO: &str = "../winc-app/assets/winc.ico";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=build_icon.rs");
    println!("cargo:rerun-if-changed={ICO}");

    let windows = var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows");
    if !windows {
        return;
    }
    let ico = std::fs::read(ICO).expect("读取应用图标");
    let data = build_icon::icon_resources(&ico, ICON_GROUP).expect("解析应用图标");
    let out_dir = var("OUT_DIR").expect("Cargo 总是设置 OUT_DIR");
    let res = Path::new(&out_dir).join("winc.res");
    std::fs::write(&res, data).expect("写入资源文件");

    if var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // MSVC 链接器直接接受 `.res` 资源文件。
        println!("cargo:rustc-link-arg-bin=winc={}", res.display());
    } else {
        // GNU 链接器不识别 `.res`，先用 windres 转成 COFF 对象文件再链接。
        let obj = Path::new(&out_dir).join("winc.res.o");
        windres_to_coff(&res, &obj);
        println!("cargo:rustc-link-arg-bin=winc={}", obj.display());
    }
}

/// 用 `windres` 把资源文件 `res` 转成 COFF 对象文件 `obj`，供 GNU 链接器使用。
fn windres_to_coff(res: &Path, obj: &Path) {
    let windres = var("WRC").unwrap_or_else(|_| "windres".to_string());
    let target = match var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("x86_64") => "pe-x86-64",
        Ok("x86") => "pe-i386",
        _ => "",
    };
    let mut cmd = Command::new(&windres);
    cmd.args(["--input-format=res", "--output-format=coff"]);
    if !target.is_empty() {
        cmd.arg(format!("--target={target}"));
    }
    cmd.arg("-i").arg(res).arg("-o").arg(obj);
    let status = cmd
        .status()
        .unwrap_or_else(|e| panic!("运行 {windres} 失败：{e}"));
    if !status.success() {
        panic!("{windres} 转换资源文件失败");
    }
}
