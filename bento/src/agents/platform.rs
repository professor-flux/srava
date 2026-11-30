//! The platforms bento installs for (design §5). Pure.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    LinuxX86_64,
    MacosAarch64,
}

impl Platform {
    pub const ALL: [Platform; 2] = [Platform::LinuxX86_64, Platform::MacosAarch64];

    /// The platform this bento was built for; `None` on any other.
    pub fn host() -> Option<Platform> {
        if cfg!(all(
            target_os = "linux",
            target_arch = "x86_64",
            target_env = "gnu"
        )) {
            Some(Platform::LinuxX86_64)
        } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            Some(Platform::MacosAarch64)
        } else {
            None
        }
    }

    /// npm's `os` value for this platform (Node's `process.platform`).
    pub fn npm_os(self) -> &'static str {
        match self {
            Platform::LinuxX86_64 => "linux",
            Platform::MacosAarch64 => "darwin",
        }
    }

    /// npm's `cpu` value for this platform (Node's `process.arch`).
    pub fn npm_cpu(self) -> &'static str {
        match self {
            Platform::LinuxX86_64 => "x64",
            Platform::MacosAarch64 => "arm64",
        }
    }

    /// npm's `libc` value: npm reports one on Linux only
    /// (`reference/npm.md`).
    pub fn npm_libc(self) -> Option<&'static str> {
        match self {
            Platform::LinuxX86_64 => Some("glibc"),
            Platform::MacosAarch64 => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CI runs on exactly the two supported hosts.
    #[test]
    fn the_build_host_is_a_supported_platform() {
        assert!(Platform::host().is_some());
    }
}
