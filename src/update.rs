//! Self-update from this repository's GitHub releases over HTTPS.
//! SHA256SUMS.txt detects corrupted or mismatched downloads, but is not signed.
//! Trust depends on GitHub, HTTPS and the security of the publishing account.

use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The GitHub repository releases come from.
pub const REPO: &str = "b95rodrigo/CleanCore";

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

const SUMS: &str = "SHA256SUMS.txt";

#[derive(Debug, Clone)]
pub struct Release {
    pub version: String,
    pub tag: String,
    pub notes: String,
    pub url: String,
    assets: Vec<(String, String)>,
}

impl Release {
    fn asset(&self, name: &str) -> Option<&str> {
        self.assets.iter().find(|(n, _)| n == name).map(|(_, u)| u.as_str())
    }
}

/// How this copy was installed, which decides what to download and how to put it in place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Install {
    /// The .deb package (binaries in /usr/bin, owned by dpkg).
    Deb,
    /// An unpacked .tar.gz (Linux) or .zip (Windows): the binaries are replaced in place.
    Archive,
    /// Installed with the Windows setup wizard: the newer setup runs over it, silently.
    Setup,
}

pub fn install_kind() -> Install {
    let exe = std::env::current_exe().unwrap_or_default();
    if cfg!(target_os = "linux") && exe.starts_with("/usr/bin") && Path::new("/var/lib/dpkg/info/cleancore.list").exists() {
        Install::Deb
    } else if cfg!(windows) && exe.parent().is_some_and(|d| d.join("unins000.exe").exists()) {
        Install::Setup
    } else {
        Install::Archive
    }
}

/// The file of `release` meant for this system and install kind.
pub fn asset_name(version: &str, kind: Install) -> String {
    match (cfg!(windows), kind) {
        (true, Install::Setup) => format!("cleancore-{version}-windows-x64-setup.exe"),
        (true, _) => format!("cleancore-{version}-windows-x64.zip"),
        (false, Install::Deb) => format!("cleancore_{version}_amd64.deb"),
        (false, _) => format!("cleancore-{version}-linux-x86_64.tar.gz"),
    }
}

/// `a` is a later version than `b` (dotted numbers; a "v" prefix and any "-suffix" ignored).
pub fn is_newer(a: &str, b: &str) -> bool {
    fn parts(v: &str) -> Vec<u64> {
        v.trim_start_matches('v').split(['-', '+']).next().unwrap_or("").split('.').map(|p| p.parse().unwrap_or(0)).collect()
    }
    let (a, b) = (parts(a), parts(b));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

fn curl(args: &[&str]) -> Result<Vec<u8>> {
    let out = crate::platform::hidden(if cfg!(windows) { "curl.exe" } else { "curl" })
        .args(["--fail", "--silent", "--show-error", "--location", "--proto", "=https", "--tlsv1.2", "--max-time", "300"])
        .args(args)
        .output()
        .context("running curl (needed to check for updates)")?;
    if !out.status.success() {
        bail!("download failed: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(out.stdout)
}

/// The latest published release: from GitHub's API or, when that fails (its rate limit, an
/// outage), from where the releases page's "latest" link leads.
pub fn latest() -> Result<Release> {
    latest_from_api().or_else(|api| latest_from_page().with_context(|| format!("{api:#}; the releases page did not answer either")))
}

fn valid_tag(tag: &str) -> bool {
    let Some(version) = tag.strip_prefix('v') else {
        return false;
    };
    let parts: Vec<_> = version.split('.').collect();
    parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

fn latest_from_api() -> Result<Release> {
    let body =
        curl(&["-H", "Accept: application/vnd.github+json", "-H", &format!("User-Agent: cleancore/{CURRENT}"), &format!("https://api.github.com/repos/{REPO}/releases/latest")])?;
    let v: serde_json::Value = serde_json::from_slice(&body).context("reading the release information")?;
    let tag = v["tag_name"].as_str().context("the release has no tag")?.to_string();
    if !valid_tag(&tag) {
        bail!("invalid release tag");
    }
    let assets = v["assets"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| Some((x["name"].as_str()?.to_string(), x["browser_download_url"].as_str()?.to_string()))).collect())
        .unwrap_or_default();
    Ok(Release {
        version: tag.trim_start_matches('v').to_string(),
        notes: v["body"].as_str().unwrap_or("").to_string(),
        url: v["html_url"].as_str().unwrap_or("").to_string(),
        tag,
        assets,
    })
}

/// The release the releases page's "latest" link redirects to. Its downloads have fixed names,
/// so they are known without the API (its notes are not).
fn latest_from_page() -> Result<Release> {
    let out = curl(&["--head", "--write-out", "\n%{url_effective}", &format!("https://github.com/{REPO}/releases/latest")])?;
    let url = String::from_utf8_lossy(&out).lines().last().unwrap_or("").trim().to_string();
    let tag = url.rsplit_once("/releases/tag/").map(|(_, t)| t.to_string()).filter(|t| !t.is_empty()).context("the releases page shows no release")?;
    if !valid_tag(&tag) {
        bail!("invalid release tag");
    }
    let version = tag.trim_start_matches('v').to_string();
    let assets = [SUMS.to_string(), asset_name(&version, install_kind())]
        .into_iter()
        .map(|name| {
            let url = format!("https://github.com/{REPO}/releases/download/{tag}/{name}");
            (name, url)
        })
        .collect();
    Ok(Release { version, notes: String::new(), url, tag, assets })
}

/// The latest release if it is newer than this build.
pub fn check() -> Result<Option<Release>> {
    let r = latest()?;
    Ok(is_newer(&r.version, CURRENT).then_some(r))
}

/// Find exactly one valid SHA-256 for the expected asset in the unsigned list.
pub fn expected_sum(sums: &[u8], name: &str) -> Result<String> {
    let text = std::str::from_utf8(sums).context("the checksum list is not text")?;
    let mut found = None;
    for (sum, file) in text.lines().filter_map(|line| line.split_once(char::is_whitespace)) {
        if file.trim().trim_start_matches('*') != name {
            continue;
        }
        if found.is_some() || sum.len() != 64 || !sum.bytes().all(|b| b.is_ascii_hexdigit()) {
            bail!("invalid or duplicate SHA-256 for {name}");
        }
        found = Some(sum.to_ascii_lowercase());
    }
    found.with_context(|| format!("{name} is not in the checksum list"))
}

fn trusted_asset(release: &Release, name: &str) -> Result<String> {
    if !valid_tag(&release.tag) || release.version != release.tag.trim_start_matches('v') {
        bail!("invalid release version");
    }
    let expected = format!("https://github.com/{REPO}/releases/download/{}/{name}", release.tag);
    if release.asset(name) != Some(expected.as_str()) {
        bail!("missing or unexpected asset URL for {name}");
    }
    Ok(expected)
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h)?;
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn work_dir() -> Result<PathBuf> {
    let d = crate::config::data_dir().join("update");
    let _ = std::fs::remove_dir_all(&d);
    crate::config::ensure_dir(&d)?;
    Ok(d)
}

/// Download this system's file of `release` and verify it. Returns the verified file.
pub fn download(release: &Release) -> Result<PathBuf> {
    let name = asset_name(&release.version, install_kind());
    let url = trusted_asset(release, &name)?;
    let sums_url = trusted_asset(release, SUMS)?;
    let sums = curl(&[&sums_url])?;
    let want = expected_sum(&sums, &name)?;
    let file = work_dir()?.join(&name);
    curl(&["--output", &file.to_string_lossy(), &url])?;
    let got = sha256_file(&file)?;
    if got != want {
        let _ = std::fs::remove_file(&file);
        bail!("{}", crate::tf!("{name} does not match its SHA-256 checksum, so it was not installed."));
    }
    Ok(file)
}

/// What comes after `install` worked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installed {
    /// The new version is in place: start it (`relaunch`) and close this one.
    InPlace,
    /// The setup wizard is updating the install: close CleanCore so it can replace the files.
    /// It starts CleanCore again when it is done.
    BySetup,
}

impl Installed {
    /// What to tell someone who updated from the command line.
    pub fn message(self) -> &'static str {
        match self {
            Installed::InPlace => crate::i18n::tr("Updated. Restart CleanCore to use the new version."),
            Installed::BySetup => crate::i18n::tr("Installing the update. CleanCore closes and starts again when it is done."),
        }
    }
}

/// Put a verified download in place.
pub fn install(file: &Path) -> Result<Installed> {
    if file.extension().is_some_and(|e| e == "deb") {
        // Root is needed for /usr/bin: ask through the desktop's password prompt.
        let st = Command::new("pkexec").args(["apt-get", "install", "-y", "--allow-downgrades"]).arg(file).status().context("running pkexec")?;
        if !st.success() {
            bail!("{}", crate::i18n::tr("The package manager did not install the update."));
        }
        return Ok(Installed::InPlace);
    }
    if file.extension().is_some_and(|e| e == "exe") {
        // The setup wizard, without its pages: it updates the install (and its entry in Apps &
        // features) once CleanCore has closed, then starts CleanCore again (its [Run] entry for
        // silent setups). Windows' Restart Manager isn't asked to restart it too: CleanCore
        // doesn't register with it, and the [Run] entry would start a second copy.
        Command::new(file).args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS", "/NORESTARTAPPLICATIONS"]).spawn().context("starting the setup")?;
        return Ok(Installed::BySetup);
    }
    let unpacked = file.with_extension("unpacked");
    let _ = std::fs::remove_dir_all(&unpacked);
    crate::config::ensure_dir(&unpacked)?;
    // bsdtar on Windows reads .zip; GNU tar on Linux reads .tar.gz.
    let st = crate::platform::hidden("tar").arg("-xf").arg(file).arg("-C").arg(&unpacked).status().context("running tar")?;
    if !st.success() {
        bail!("{}", crate::i18n::tr("Could not unpack the update."));
    }
    let dir = std::env::current_exe()?.parent().context("locating the program folder")?.to_path_buf();
    for n in PROGRAMS {
        let Some(new) = find_file(&unpacked, n) else { continue };
        let dest = dir.join(n);
        // A running program can't be overwritten on Windows, but it can be renamed.
        let old = dir.join(format!("{n}.old"));
        let _ = std::fs::remove_file(&old);
        if dest.exists() {
            std::fs::rename(&dest, &old).with_context(|| format!("replacing {}", dest.display()))?;
        }
        if let Err(e) = std::fs::copy(&new, &dest) {
            let _ = std::fs::rename(&old, &dest);
            return Err(e).with_context(|| format!("writing {}", dest.display()));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755));
            let _ = std::fs::remove_file(&old);
        }
    }
    let _ = std::fs::remove_dir_all(&unpacked);
    Ok(Installed::InPlace)
}

/// The programs a .zip or .tar.gz holds. `cleancore-gui` was the window's own program until
/// 0.2.8: the packages keep a stand-in under that name, which opens `cleancore`, because
/// 0.2.8 and older restart `cleancore-gui` after updating themselves.
const PROGRAMS: &[&str] = if cfg!(windows) { &["cleancore.exe", "cleancore.com", "cleancore-gui.exe"] } else { &["cleancore", "cleancore-gui"] };

/// Start the CleanCore window again, from where this copy runs: after an update in place,
/// that is the new version.
pub fn relaunch() -> Result<()> {
    let gui = gui_beside(&std::env::current_exe().context("locating CleanCore")?);
    Command::new(&gui).spawn().with_context(|| format!("starting {}", gui.display()))?;
    Ok(())
}

/// The CleanCore program where `exe`, the running one, was: by name, since on Windows the
/// running file was renamed out of the way.
fn gui_beside(exe: &Path) -> PathBuf {
    // Linux names a running program whose file was replaced "<path> (deleted)".
    let exe = PathBuf::from(exe.to_string_lossy().trim_end_matches(" (deleted)").to_string());
    exe.with_file_name(if cfg!(windows) { "cleancore.exe" } else { "cleancore" })
}

fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(f) = find_file(&p, name) {
                return Some(f);
            }
        } else if p.file_name().is_some_and(|n| n == name) {
            return Some(p);
        }
    }
    None
}

/// Remove the copies a Windows update left behind (`*.old` next to the program).
pub fn cleanup_after_update() {
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        // Also the names 0.2.8 and older left (`<stem>.old`).
        for n in PROGRAMS.iter().map(|n| format!("{n}.old")).chain(["cleancore.old".into(), "cleancore-gui.old".into()]) {
            let _ = std::fs::remove_file(dir.join(n));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(unix)]
    fn restarts_the_window_from_a_replaced_program() {
        assert_eq!(gui_beside(Path::new("/usr/bin/cleancore (deleted)")), PathBuf::from("/usr/bin/cleancore"));
        assert_eq!(gui_beside(Path::new("/opt/cleancore/cleancore-gui")), PathBuf::from("/opt/cleancore/cleancore"));
    }

    #[test]
    fn versions() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0-beta", "0.1.0"));
        assert!(!is_newer("0.0.9", "0.1.0"));
    }

    #[test]
    fn checksum_list_validation() {
        let hash = "ab".repeat(32);
        let sums = format!("{hash}  package.zip\n");
        assert_eq!(expected_sum(sums.as_bytes(), "package.zip").unwrap(), hash);
        assert!(expected_sum(sums.as_bytes(), "missing.zip").is_err());
        assert!(expected_sum(b"abc  package.zip\n", "package.zip").is_err());
        assert!(expected_sum(format!("{sums}{sums}").as_bytes(), "package.zip").is_err());
        assert!(expected_sum(format!("{}  package.zip", "z".repeat(64)).as_bytes(), "package.zip").is_err());
    }

    #[test]
    fn rejects_unexpected_download_urls() {
        let mut release = Release {
            version: "0.2.15".into(),
            tag: "v0.2.15".into(),
            notes: String::new(),
            url: String::new(),
            assets: vec![(SUMS.into(), "https://example.org/SHA256SUMS.txt".into())],
        };
        assert!(trusted_asset(&release, SUMS).is_err());
        release.assets[0].1 = format!("https://github.com/{REPO}/releases/download/v0.2.15/{SUMS}");
        assert!(trusted_asset(&release, SUMS).is_ok());
        assert!(!valid_tag("v../bad"));
    }
}
