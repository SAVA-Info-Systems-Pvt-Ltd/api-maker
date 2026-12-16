//! The files the sandboxes of the Node.js backend are made from (`Dockerfile`, `Dockerfile.base`,
//! `Dockerfile.extended-base`, `pnpm-workspace.yaml` of the folder of api_maker_be) : what the admin panel shows as
//! the defaults an account can change, and what the hashes kept with an account are worked out from
//! (`PackageJsonUtils.getSandboxStartObject`).

/// A file the sandboxes are made from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum File {
    /// `Dockerfile`
    Dockerfile,
    /// `Dockerfile.base`
    DockerfileBase,
    /// `Dockerfile.extended-base`
    DockerfileExtendedBase,
    /// `pnpm-workspace.yaml`
    PnpmWorkspaceYaml,
}

impl File {
    /// Its name in the folder of the backend.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Dockerfile => "Dockerfile",
            Self::DockerfileBase => "Dockerfile.base",
            Self::DockerfileExtendedBase => "Dockerfile.extended-base",
            Self::PnpmWorkspaceYaml => "pnpm-workspace.yaml",
        }
    }

    /// The copy this program was built with.
    #[must_use]
    pub fn built_in(self) -> &'static str {
        match self {
            Self::Dockerfile => dockerfile(),
            Self::DockerfileBase => dockerfile_base(),
            Self::DockerfileExtendedBase => dockerfile_extended_base(),
            Self::PnpmWorkspaceYaml => pnpm_workspace_yaml(),
        }
    }
}

/// A file as it is in the folder of the backend now (the Node.js backend reads it every time it is asked for), or
/// the copy this program was built with when the folder has none.
pub async fn read(app_root: &std::path::Path, file: File) -> String {
    match tokio::fs::read_to_string(app_root.join(file.name())).await {
        Ok(content) => content,
        Err(_) => file.built_in().to_owned(),
    }
}

/// `Dockerfile`
#[must_use]
pub fn dockerfile() -> &'static str {
    include_str!("../assets/sandbox-node/Dockerfile")
}

/// `Dockerfile.base`
#[must_use]
pub fn dockerfile_base() -> &'static str {
    include_str!("../assets/sandbox-node/Dockerfile.base")
}

/// `Dockerfile.extended-base`
#[must_use]
pub fn dockerfile_extended_base() -> &'static str {
    include_str!("../assets/sandbox-node/Dockerfile.extended-base")
}

/// `pnpm-workspace.yaml`
#[must_use]
pub fn pnpm_workspace_yaml() -> &'static str {
    include_str!("../assets/sandbox-node/pnpm-workspace.yaml")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every file of the sandboxes is built into the program.
    #[test]
    fn the_files_of_the_sandboxes_are_built_in() {
        for file in [File::Dockerfile, File::DockerfileBase, File::DockerfileExtendedBase, File::PnpmWorkspaceYaml] {
            assert!(!file.built_in().is_empty(), "{}", file.name());
        }
    }
}
