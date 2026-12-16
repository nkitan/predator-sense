use std::path::{Path, PathBuf};
use std::process::Command;

pub const DEFAULT_REPO_URL: &str = "https://github.com/nkitan/predator-sense.git";

pub fn is_predator_repo(dir: &Path) -> bool {
    dir.join(".git").exists() && dir.join("Cargo.toml").exists()
}

pub fn find_existing_repo(
    explicit: Option<&Path>,
    manifest_dir: Option<&Path>,
    cwd: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(p) = explicit
        && is_predator_repo(p)
    {
        return Some(p.to_path_buf());
    }
    if let Ok(env_repo) = std::env::var("PREDATOR_SENSE_REPO") {
        let p = PathBuf::from(env_repo.trim());
        if is_predator_repo(&p) {
            return Some(p);
        }
    }
    if let Some(p) = cwd
        && is_predator_repo(p)
    {
        return Some(p.to_path_buf());
    }
    if let Some(p) = manifest_dir
        && is_predator_repo(p)
    {
        return Some(p.to_path_buf());
    }
    if let Some(data_dir) = dirs::data_local_dir() {
        let fallback = data_dir.join("predator-sense").join("repo");
        if is_predator_repo(&fallback) {
            return Some(fallback);
        }
    }
    None
}

pub fn needs_kernel_module_rebuild(changed_files: &[&str]) -> bool {
    changed_files
        .iter()
        .any(|f| f.starts_with("kernel/") || *f == "scripts/install-module.sh")
}

fn run_git(repo: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .map_err(|e| format!("Failed executing git: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("git {} failed: {}", args.join(" "), err.trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn ensure_repo() -> Result<PathBuf, String> {
    let cwd = std::env::current_dir().ok();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    if let Some(repo) = find_existing_repo(None, Some(manifest), cwd.as_deref()) {
        return Ok(repo);
    }

    let data_dir = dirs::data_local_dir()
        .ok_or_else(|| "Could not determine local data directory for cloning repo".to_string())?;
    let target = data_dir.join("predator-sense").join("repo");
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating {}: {e}", parent.display()))?;
    }
    println!("[*] Cloning {DEFAULT_REPO_URL} into {}...", target.display());
    let status = Command::new("git")
        .args(["clone", DEFAULT_REPO_URL])
        .arg(&target)
        .status()
        .map_err(|e| format!("Failed running git clone: {e}"))?;
    if !status.success() {
        return Err("git clone failed".to_string());
    }
    Ok(target)
}

fn find_cargo_bin() -> Result<PathBuf, String> {
    if let Ok(out) = Command::new("which").arg("cargo").output()
        && out.status.success()
    {
        let p = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
        if p.exists() {
            return Ok(p);
        }
    }
    if let Some(home) = dirs::home_dir() {
        for rel in [".local/share/cargo/bin/cargo", ".cargo/bin/cargo"] {
            let candidate = home.join(rel);
            if candidate.exists() {
                return Ok(candidate);
            }
        }
    }
    Err("Rust toolchain (cargo) not found in PATH or ~/.local/share/cargo/bin".to_string())
}

fn is_root() -> bool {
    std::fs::metadata("/proc/self")
        .map(|m| std::os::unix::fs::MetadataExt::uid(&m) == 0)
        .unwrap_or(false)
}

fn run_privileged(program: &str, args: &[&str]) -> Result<(), String> {
    let status = if is_root() {
        Command::new(program).args(args).status()
    } else {
        Command::new("sudo").arg(program).args(args).status()
    }
    .map_err(|e| format!("Failed running {program}: {e}"))?;
    if !status.success() {
        return Err(format!("{program} {} exited with {status}", args.join(" ")));
    }
    Ok(())
}

/// Check if a newer commit is available on origin.
pub fn check_for_updates() -> Result<(), String> {
    let repo = ensure_repo()?;
    println!("[*] Checking {} for updates...", repo.display());
    run_git(&repo, &["fetch", "--quiet", "origin"])?;
    let local = run_git(&repo, &["rev-parse", "HEAD"])?;
    let remote = run_git(&repo, &["rev-parse", "@{u}"])
        .or_else(|_| run_git(&repo, &["rev-parse", "origin/master"]))?;

    if local == remote {
        println!("[+] Up to date ({}).", &local[..7.min(local.len())]);
    } else {
        let log = run_git(
            &repo,
            &["log", "--oneline", &format!("{local}..{remote}")],
        )
        .unwrap_or_default();
        println!(
            "[!] Update available: {} -> {}",
            &local[..7.min(local.len())],
            &remote[..7.min(remote.len())]
        );
        for line in log.lines().take(10) {
            println!("    {line}");
        }
        println!("\nRun `predator-sense --upgrade` to install.");
    }
    Ok(())
}

/// Pull latest changes, rebuild release binary, and install updated binaries/services.
pub fn self_upgrade() -> Result<(), String> {
    let repo = ensure_repo()?;
    println!("[*] Upgrading from {}...", repo.display());

    let dirty = run_git(&repo, &["status", "--porcelain"])?;
    if !dirty.is_empty() {
        return Err(format!(
            "Repository {} has uncommitted changes. Commit or stash them before running --upgrade.",
            repo.display()
        ));
    }

    let old_head = run_git(&repo, &["rev-parse", "HEAD"])?;
    run_git(&repo, &["fetch", "origin"])?;
    let remote = run_git(&repo, &["rev-parse", "@{u}"])
        .or_else(|_| run_git(&repo, &["rev-parse", "origin/master"]))?;

    if old_head == remote {
        println!(
            "[+] Already on latest commit ({}).",
            &old_head[..7.min(old_head.len())]
        );
        return Ok(());
    }

    println!(
        "[*] Pulling updates ({} -> {})...",
        &old_head[..7.min(old_head.len())],
        &remote[..7.min(remote.len())]
    );
    run_git(&repo, &["pull", "--ff-only"])?;
    let new_head = run_git(&repo, &["rev-parse", "HEAD"])?;

    let diff_out = run_git(
        &repo,
        &["diff", "--name-only", &old_head, &new_head],
    )
    .unwrap_or_default();
    let changed: Vec<&str> = diff_out.lines().collect();

    if needs_kernel_module_rebuild(&changed) {
        println!("[*] Kernel module or udev rules changed; running scripts/install-module.sh...");
        let script = repo.join("scripts").join("install-module.sh");
        run_privileged("bash", &[&script.to_string_lossy()])?;
    }

    let cargo = find_cargo_bin()?;
    let manifest = repo.join("Cargo.toml");
    println!("[*] Building release binary...");
    let build_status = Command::new(&cargo)
        .args(["build", "--release", "--manifest-path"])
        .arg(&manifest)
        .status()
        .map_err(|e| format!("Failed invoking cargo build: {e}"))?;
    if !build_status.success() {
        return Err("cargo build --release failed".to_string());
    }

    let was_remap_active = Command::new("systemctl")
        .args(["is-active", "--quiet", "predator-remap.service"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if was_remap_active {
        println!("[*] Stopping predator-remap.service before binary replacement...");
        let _ = run_privileged("systemctl", &["stop", "predator-remap.service"]);
    }
    let _ = run_privileged("pkill", &["-f", "predator-(sense|remap).*--daemon"]);

    let built_bin = repo.join("target").join("release").join("predator-sense");
    println!("[*] Installing binary to /usr/local/bin/predator-sense...");
    run_privileged(
        "install",
        &["-m", "0755", &built_bin.to_string_lossy(), "/usr/local/bin/predator-sense"],
    )?;
    run_privileged(
        "ln",
        &["-sf", "/usr/local/bin/predator-sense", "/usr/local/bin/predator-lights"],
    )?;

    if Path::new("/etc/systemd/system").is_dir() {
        for svc in ["predator-sense.service", "predator-remap.service"] {
            let src = repo.join("scripts").join(svc);
            let dst = format!("/etc/systemd/system/{svc}");
            if src.exists() {
                run_privileged("cp", &[&src.to_string_lossy(), &dst])?;
            }
        }
        let _ = run_privileged("systemctl", &["daemon-reload"]);
        if was_remap_active {
            println!("[*] Restarting predator-remap.service...");
            let _ = run_privileged("systemctl", &["start", "predator-remap.service"]);
        }
    }

    println!(
        "[+] Upgraded successfully to {}!",
        &new_head[..7.min(new_head.len())]
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_kernel_module_changes() {
        assert!(needs_kernel_module_rebuild(&["kernel/predator_lighting.c"]));
        assert!(needs_kernel_module_rebuild(&["scripts/install-module.sh"]));
        assert!(!needs_kernel_module_rebuild(&["src/main.rs", "README.md"]));
    }

    #[test]
    fn finds_existing_repo_from_manifest_or_cwd() {
        let dir = std::env::temp_dir().join("predator_upgrade_test_repo");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname=\"predator-sense\"\n").unwrap();

        assert_eq!(
            find_existing_repo(None, Some(&dir), None).as_deref(),
            Some(dir.as_path())
        );
        assert_eq!(
            find_existing_repo(Some(&dir), None, None).as_deref(),
            Some(dir.as_path())
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
