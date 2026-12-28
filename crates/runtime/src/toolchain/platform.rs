use super::RuntimeType;

pub fn node_dist_platform() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "win-x64"
    }
    #[cfg(target_os = "linux")]
    {
        "linux-x64"
    }
    #[cfg(target_os = "macos")]
    {
        "darwin-arm64"
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        "linux-x64"
    }
}

pub fn rust_triple() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "x86_64-pc-windows-msvc"
    }
    #[cfg(target_os = "linux")]
    {
        "x86_64-unknown-linux-gnu"
    }
    #[cfg(target_os = "macos")]
    {
        "aarch64-apple-darwin"
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        "x86_64-unknown-linux-gnu"
    }
}

pub fn go_platform_os() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "windows"
    }
    #[cfg(target_os = "linux")]
    {
        "linux"
    }
    #[cfg(target_os = "macos")]
    {
        "darwin"
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        "linux"
    }
}

pub fn go_platform_arch() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "amd64"
    }
    #[cfg(target_os = "linux")]
    {
        "amd64"
    }
    #[cfg(target_os = "macos")]
    {
        "arm64"
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        "amd64"
    }
}

pub fn java_platform_os() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "windows"
    }
    #[cfg(target_os = "linux")]
    {
        "linux"
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        "mac"
    }
}

pub fn bun_asset_name() -> &'static str {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "bun-windows-x64.zip"
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        "bun-linux-x64.zip"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "bun-darwin-arm64.zip"
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        "bun-darwin-x64.zip"
    }
    #[cfg(not(any(
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "x86_64"),
        all(
            target_os = "macos",
            any(target_arch = "aarch64", target_arch = "x86_64")
        ),
    )))]
    {
        "bun-windows-x64.zip"
    }
}

pub fn bun_asset_name_for_installer() -> &'static str {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "bun-windows-x64.zip"
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        "bun-linux-x64.zip"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "bun-darwin-arm64.zip"
    }
    #[cfg(not(any(
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "macos", target_arch = "aarch64"),
    )))]
    {
        "bun-windows-x64.zip"
    }
}

pub fn deno_asset_suffix() -> &'static str {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "x86_64-pc-windows-msvc.zip"
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        "x86_64-unknown-linux-gnu.tar.gz"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "aarch64-apple-darwin.tar.gz"
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        "x86_64-apple-darwin.tar.gz"
    }
    #[cfg(not(any(
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "x86_64"),
        all(
            target_os = "macos",
            any(target_arch = "aarch64", target_arch = "x86_64")
        ),
    )))]
    {
        "x86_64-pc-windows-msvc.zip"
    }
}

pub fn deno_asset_suffix_for_installer() -> &'static str {
    if cfg!(target_os = "windows") {
        "x86_64-pc-windows-msvc.zip"
    } else if cfg!(target_os = "linux") {
        "x86_64-unknown-linux-gnu.tar.gz"
    } else {
        "aarch64-apple-darwin.tar.gz"
    }
}

pub fn archive_ext(rt: &RuntimeType) -> &'static str {
    match rt {
        RuntimeType::Python => "tar.gz",
        RuntimeType::Bun => "zip",
        _ => {
            if cfg!(target_os = "windows") {
                "zip"
            } else {
                "tar.gz"
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_platform_matches_platform() {
        #[cfg(target_os = "windows")]
        assert_eq!(node_dist_platform(), "win-x64");
        #[cfg(target_os = "linux")]
        assert_eq!(node_dist_platform(), "linux-x64");
        #[cfg(target_os = "macos")]
        assert_eq!(node_dist_platform(), "darwin-arm64");
    }

    #[test]
    fn rust_triple_matches_platform() {
        #[cfg(target_os = "windows")]
        assert_eq!(rust_triple(), "x86_64-pc-windows-msvc");
        #[cfg(target_os = "linux")]
        assert_eq!(rust_triple(), "x86_64-unknown-linux-gnu");
        #[cfg(target_os = "macos")]
        assert_eq!(rust_triple(), "aarch64-apple-darwin");
    }

    #[test]
    fn go_platform_matches_platform() {
        #[cfg(target_os = "windows")]
        assert_eq!((go_platform_os(), go_platform_arch()), ("windows", "amd64"));
        #[cfg(target_os = "linux")]
        assert_eq!((go_platform_os(), go_platform_arch()), ("linux", "amd64"));
        #[cfg(target_os = "macos")]
        assert_eq!((go_platform_os(), go_platform_arch()), ("darwin", "arm64"));
    }

    #[test]
    fn java_platform_matches_platform() {
        #[cfg(target_os = "windows")]
        assert_eq!(java_platform_os(), "windows");
        #[cfg(target_os = "linux")]
        assert_eq!(java_platform_os(), "linux");
        #[cfg(target_os = "macos")]
        assert_eq!(java_platform_os(), "mac");
    }

    #[test]
    fn bun_asset_names_match_platform() {
        #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
        assert_eq!(bun_asset_name(), "bun-windows-x64.zip");
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        assert_eq!(bun_asset_name(), "bun-linux-x64.zip");
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        assert_eq!(bun_asset_name(), "bun-darwin-arm64.zip");
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        {
            assert_eq!(bun_asset_name(), "bun-darwin-x64.zip");
            assert_eq!(bun_asset_name_for_installer(), "bun-windows-x64.zip");
        }
    }

    #[test]
    fn deno_asset_suffix_matches_platform() {
        #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
        assert_eq!(deno_asset_suffix(), "x86_64-pc-windows-msvc.zip");
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        assert_eq!(deno_asset_suffix(), "x86_64-unknown-linux-gnu.tar.gz");
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        assert_eq!(deno_asset_suffix(), "aarch64-apple-darwin.tar.gz");
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        {
            assert_eq!(deno_asset_suffix(), "x86_64-apple-darwin.tar.gz");
            assert_eq!(
                deno_asset_suffix_for_installer(),
                "aarch64-apple-darwin.tar.gz"
            );
        }
    }

    #[test]
    fn archive_ext_matches_runtime() {
        #[cfg(target_os = "windows")]
        assert_eq!(archive_ext(&RuntimeType::Node), "zip");
        #[cfg(not(target_os = "windows"))]
        assert_eq!(archive_ext(&RuntimeType::Node), "tar.gz");
        assert_eq!(archive_ext(&RuntimeType::Python), "tar.gz");
    }
}
