use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Edition {
    #[default]
    E2026,
    E2027,
}

impl Edition {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim() {
            "2026" => Ok(Self::E2026),
            "2027" => Ok(Self::E2027),
            other => Err(format!(
                "unsupported Nami edition `{other}` (supported: \"2026\", \"2027\")"
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::E2026 => "2026",
            Self::E2027 => "2027",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageMeta {
    pub name: String,
    pub version: String,
    pub entry: String,
    pub edition: Edition,
}

impl Default for PackageMeta {
    fn default() -> Self {
        Self {
            name: "nami-app".to_string(),
            version: "0.1.0".to_string(),
            entry: "main.nm".to_string(),
            edition: Edition::E2026,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepSpec {
    pub git: String,
    pub tag: Option<String>,
    pub branch: Option<String>,
    pub rev: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CLibSpec {
    pub include: Option<String>,
    pub lib_dir: Option<String>,
    pub link: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Manifest {
    pub package: PackageMeta,
    pub dependencies: BTreeMap<String, DepSpec>,
    pub c_libs: BTreeMap<String, CLibSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockedPkg {
    pub git: String,
    pub rev: String,
    pub tag: Option<String>,
    pub branch: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Lockfile {
    pub packages: BTreeMap<String, LockedPkg>,
}

pub fn default_manifest_toml(name: &str) -> String {
    let m = Manifest {
        package: PackageMeta {
            name: name.to_string(),
            version: "0.1.0".to_string(),
            entry: "main.nm".to_string(),
            edition: Edition::E2027,
        },
        dependencies: BTreeMap::new(),
        c_libs: BTreeMap::new(),
    };
    format_manifest(&m)
}

fn unquote_toml_str(raw: &str) -> Result<String, String> {
    let s = raw.trim();
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        let inner = &s[1..s.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => out.push('\\'),
                }
            } else {
                out.push(c);
            }
        }
        Ok(out)
    } else if s.len() >= 2 && s.starts_with('\'') && s.ends_with('\'') {
        Ok(s[1..s.len() - 1].to_string())
    } else {
        Err(format!("expected quoted string, found `{s}`"))
    }
}

fn quote_toml_str(s: &str) -> String {
    let escaped = s.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
}

fn strip_comment(line: &str) -> &str {
    let mut in_dq = false;
    let mut in_sq = false;
    let mut prev_bs = false;
    for (i, ch) in line.char_indices() {
        if in_dq {
            if ch == '"' && !prev_bs {
                in_dq = false;
            }
            prev_bs = ch == '\\' && !prev_bs;
            continue;
        }
        if in_sq {
            if ch == '\'' {
                in_sq = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_dq = true;
                prev_bs = false;
            }
            '\'' => in_sq = true,
            '#' => return &line[..i],
            _ => {}
        }
    }
    line
}

fn parse_inline_table(raw: &str) -> Result<BTreeMap<String, String>, String> {
    let s = raw.trim();
    if !s.starts_with('{') || !s.ends_with('}') {
        return Err(format!("expected inline table `{{ ... }}`, found `{s}`"));
    }
    let inner = s[1..s.len() - 1].trim();
    let mut map = BTreeMap::new();
    if inner.is_empty() {
        return Ok(map);
    }
    // Split on commas outside quotes
    let mut parts = Vec::new();
    let mut start = 0;
    let mut in_dq = false;
    let mut in_sq = false;
    let mut prev_bs = false;
    for (i, ch) in inner.char_indices() {
        if in_dq {
            if ch == '"' && !prev_bs {
                in_dq = false;
            }
            prev_bs = ch == '\\' && !prev_bs;
            continue;
        }
        if in_sq {
            if ch == '\'' {
                in_sq = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_dq = true;
                prev_bs = false;
            }
            '\'' => in_sq = true,
            ',' => {
                parts.push(&inner[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&inner[start..]);

    for part in parts {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        let (k, v) = p
            .split_once('=')
            .ok_or_else(|| format!("expected `key = value` in inline table, found `{p}`"))?;
        map.insert(k.trim().to_string(), unquote_toml_str(v)?);
    }
    Ok(map)
}

pub fn parse_manifest(src: &str) -> Result<Manifest, String> {
    let mut m = Manifest::default();
    let mut section = String::new();
    for (lineno, raw_line) in src.lines().enumerate() {
        let line = strip_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_string();
            continue;
        }
        let (k, v) = line
            .split_once('=')
            .ok_or_else(|| format!("nami.toml:{}: expected `key = value`", lineno + 1))?;
        let key = k.trim();
        let val = v.trim();
        match section.as_str() {
            "package" => {
                let s =
                    unquote_toml_str(val).map_err(|e| format!("nami.toml:{}: {e}", lineno + 1))?;
                match key {
                    "name" => m.package.name = s,
                    "version" => m.package.version = s,
                    "entry" => m.package.entry = s,
                    "edition" => {
                        m.package.edition = Edition::parse(&s)
                            .map_err(|e| format!("nami.toml:{}: {e}", lineno + 1))?;
                    }
                    _ => {}
                }
            }
            "dependencies" => {
                if val.starts_with('{') {
                    let tbl = parse_inline_table(val)
                        .map_err(|e| format!("nami.toml:{}: {e}", lineno + 1))?;
                    let git = tbl.get("git").cloned().ok_or_else(|| {
                        format!("nami.toml:{}: dependency `{key}` missing `git`", lineno + 1)
                    })?;
                    m.dependencies.insert(
                        key.to_string(),
                        DepSpec {
                            git,
                            tag: tbl.get("tag").cloned(),
                            branch: tbl.get("branch").cloned(),
                            rev: tbl.get("rev").cloned(),
                        },
                    );
                } else {
                    let git = unquote_toml_str(val)
                        .map_err(|e| format!("nami.toml:{}: {e}", lineno + 1))?;
                    m.dependencies.insert(
                        key.to_string(),
                        DepSpec {
                            git,
                            tag: None,
                            branch: None,
                            rev: None,
                        },
                    );
                }
            }
            "c-libs" => {
                let tbl = parse_inline_table(val)
                    .map_err(|e| format!("nami.toml:{}: {e}", lineno + 1))?;
                m.c_libs.insert(
                    key.to_string(),
                    CLibSpec {
                        include: tbl.get("include").cloned(),
                        lib_dir: tbl.get("lib_dir").cloned(),
                        link: tbl.get("link").cloned(),
                    },
                );
            }
            _ => {}
        }
    }
    Ok(m)
}

pub fn format_manifest(m: &Manifest) -> String {
    let mut out = String::new();
    out.push_str("[package]\n");
    out.push_str(&format!("name = {}\n", quote_toml_str(&m.package.name)));
    out.push_str(&format!(
        "version = {}\n",
        quote_toml_str(&m.package.version)
    ));
    out.push_str(&format!("entry = {}\n", quote_toml_str(&m.package.entry)));
    out.push_str(&format!(
        "edition = {}\n",
        quote_toml_str(m.package.edition.as_str())
    ));

    out.push_str("\n[dependencies]\n");
    for (name, dep) in &m.dependencies {
        if dep.tag.is_none() && dep.branch.is_none() && dep.rev.is_none() {
            out.push_str(&format!("{name} = {}\n", quote_toml_str(&dep.git)));
        } else {
            let mut fields = vec![format!("git = {}", quote_toml_str(&dep.git))];
            if let Some(t) = &dep.tag {
                fields.push(format!("tag = {}", quote_toml_str(t)));
            }
            if let Some(b) = &dep.branch {
                fields.push(format!("branch = {}", quote_toml_str(b)));
            }
            if let Some(r) = &dep.rev {
                fields.push(format!("rev = {}", quote_toml_str(r)));
            }
            out.push_str(&format!("{name} = {{ {} }}\n", fields.join(", ")));
        }
    }

    if !m.c_libs.is_empty() {
        out.push_str("\n[c-libs]\n");
        for (name, lib) in &m.c_libs {
            let mut fields = Vec::new();
            if let Some(inc) = &lib.include {
                fields.push(format!("include = {}", quote_toml_str(inc)));
            }
            if let Some(ld) = &lib.lib_dir {
                fields.push(format!("lib_dir = {}", quote_toml_str(ld)));
            }
            if let Some(lk) = &lib.link {
                fields.push(format!("link = {}", quote_toml_str(lk)));
            }
            out.push_str(&format!("{name} = {{ {} }}\n", fields.join(", ")));
        }
    }
    out
}

pub fn parse_lockfile(src: &str) -> Result<Lockfile, String> {
    let mut lock = Lockfile::default();
    let mut cur_name: Option<String> = None;
    let mut cur_git: Option<String> = None;
    let mut cur_rev: Option<String> = None;
    let mut cur_tag: Option<String> = None;
    let mut cur_branch: Option<String> = None;

    let flush = |lock: &mut Lockfile,
                 name: &mut Option<String>,
                 git: &mut Option<String>,
                 rev: &mut Option<String>,
                 tag: &mut Option<String>,
                 branch: &mut Option<String>| {
        if let (Some(n), Some(g), Some(r)) = (name.take(), git.take(), rev.take()) {
            lock.packages.insert(
                n,
                LockedPkg {
                    git: g,
                    rev: r,
                    tag: tag.take(),
                    branch: branch.take(),
                },
            );
        } else {
            *name = None;
            *git = None;
            *rev = None;
            *tag = None;
            *branch = None;
        }
    };

    for (lineno, raw_line) in src.lines().enumerate() {
        let line = strip_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line == "[[package]]" {
            flush(
                &mut lock,
                &mut cur_name,
                &mut cur_git,
                &mut cur_rev,
                &mut cur_tag,
                &mut cur_branch,
            );
            continue;
        }
        let (k, v) = line
            .split_once('=')
            .ok_or_else(|| format!("nami.lock:{}: expected `key = value`", lineno + 1))?;
        let s = unquote_toml_str(v).map_err(|e| format!("nami.lock:{}: {e}", lineno + 1))?;
        match k.trim() {
            "name" => cur_name = Some(s),
            "git" => cur_git = Some(s),
            "rev" => cur_rev = Some(s),
            "tag" => cur_tag = Some(s),
            "branch" => cur_branch = Some(s),
            _ => {}
        }
    }
    flush(
        &mut lock,
        &mut cur_name,
        &mut cur_git,
        &mut cur_rev,
        &mut cur_tag,
        &mut cur_branch,
    );
    Ok(lock)
}

pub fn format_lockfile(lock: &Lockfile) -> String {
    let mut out = String::from("# Generated by `nami`. Do not edit manually.\n");
    for (name, pkg) in &lock.packages {
        out.push_str("\n[[package]]\n");
        out.push_str(&format!("name = {}\n", quote_toml_str(name)));
        out.push_str(&format!("git = {}\n", quote_toml_str(&pkg.git)));
        out.push_str(&format!("rev = {}\n", quote_toml_str(&pkg.rev)));
        if let Some(t) = &pkg.tag {
            out.push_str(&format!("tag = {}\n", quote_toml_str(t)));
        }
        if let Some(b) = &pkg.branch {
            out.push_str(&format!("branch = {}\n", quote_toml_str(b)));
        }
    }
    out
}

pub fn derive_package_name(git_url: &str) -> String {
    let trimmed = git_url.trim_end_matches('/');
    let last = trimmed
        .rsplit(['/', ':'])
        .next()
        .unwrap_or("pkg")
        .strip_suffix(".git")
        .unwrap_or_else(|| trimmed.rsplit(['/', ':']).next().unwrap_or("pkg"));
    let clean: String = last
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.is_empty() {
        "pkg".to_string()
    } else {
        clean
    }
}

pub fn find_project_root(start: &Path) -> Option<PathBuf> {
    let mut cur = if start.is_file() {
        start.parent()?
    } else {
        start
    };
    loop {
        if cur.join("nami.toml").is_file() {
            return Some(cur.to_path_buf());
        }
        cur = cur.parent()?;
    }
}

pub fn resolve_installed_package(from_file: &Path, spec: &str) -> Option<PathBuf> {
    if spec.starts_with("./") || spec.starts_with("../") || spec.ends_with(".nm") {
        return None;
    }
    let root = find_project_root(from_file)?;
    let pkg_dir = root.join(".nami").join("packages").join(spec);
    for entry in ["main.nm", "lib.nm"] {
        let cand = pkg_dir.join(entry);
        if cand.is_file() {
            return fs::canonicalize(cand).ok();
        }
    }
    None
}

pub fn collect_manifest_cc_flags(entry_path: &Path) -> (Vec<String>, Vec<String>) {
    let Some(root) = find_project_root(entry_path) else {
        return (Vec::new(), Vec::new());
    };
    let Ok(src) = fs::read_to_string(root.join("nami.toml")) else {
        return (Vec::new(), Vec::new());
    };
    let Ok(manifest) = parse_manifest(&src) else {
        return (Vec::new(), Vec::new());
    };
    let mut flags = Vec::new();
    let mut libs = Vec::new();
    for lib in manifest.c_libs.values() {
        if let Some(inc) = &lib.include {
            let p = Path::new(inc);
            let full = if p.is_absolute() {
                p.to_path_buf()
            } else {
                root.join(p)
            };
            flags.push(format!("-I{}", full.display()));
        }
        if let Some(ld) = &lib.lib_dir {
            let p = Path::new(ld);
            let full = if p.is_absolute() {
                p.to_path_buf()
            } else {
                root.join(p)
            };
            flags.push(format!("-L{}", full.display()));
        }
        if let Some(lk) = &lib.link {
            libs.push(lk.clone());
        }
    }
    (flags, libs)
}

fn git_head_sha(repo_dir: &Path) -> Result<String, String> {
    let out = Command::new("git")
        .args(["-C"])
        .arg(repo_dir)
        .args(["rev-parse", "HEAD"])
        .output()
        .map_err(|e| format!("failed to run `git rev-parse`: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "`git rev-parse HEAD` failed in {}: {}",
            repo_dir.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn fetch_and_checkout(
    name: &str,
    dep: &DepSpec,
    pinned_rev: Option<&str>,
    packages_dir: &Path,
) -> Result<String, String> {
    fs::create_dir_all(packages_dir)
        .map_err(|e| format!("failed to create {}: {e}", packages_dir.display()))?;
    let target = packages_dir.join(name);
    if !target.join(".git").is_dir() {
        if target.exists() {
            fs::remove_dir_all(&target)
                .map_err(|e| format!("failed to clean {}: {e}", target.display()))?;
        }
        let mut clone = Command::new("git");
        clone.arg("clone");
        if pinned_rev.is_none() && dep.rev.is_none() {
            clone.args(["--depth", "1"]);
            if let Some(t) = &dep.tag {
                clone.args(["--branch", t]);
            } else if let Some(b) = &dep.branch {
                clone.args(["--branch", b]);
            }
        }
        clone.arg(&dep.git).arg(&target);
        let status = clone
            .status()
            .map_err(|e| format!("failed to invoke `git clone`: {e}"))?;
        if !status.success() {
            return Err(format!("`git clone {}` failed", dep.git));
        }
    }

    if let Some(rev) = pinned_rev.or(dep.rev.as_deref()) {
        let status = Command::new("git")
            .arg("-C")
            .arg(&target)
            .args(["checkout", "--detach", rev])
            .status()
            .map_err(|e| format!("failed to invoke `git checkout`: {e}"))?;
        if !status.success() {
            let _ = Command::new("git")
                .arg("-C")
                .arg(&target)
                .args(["fetch", "--all", "--tags"])
                .status();
            let retry = Command::new("git")
                .arg("-C")
                .arg(&target)
                .args(["checkout", "--detach", rev])
                .status()
                .map_err(|e| format!("failed to invoke `git checkout`: {e}"))?;
            if !retry.success() {
                return Err(format!("`git checkout {rev}` failed for `{name}`"));
            }
        }
    }

    git_head_sha(&target)
}

pub fn cmd_add(project_dir: &Path, args: &[String]) -> Result<(), String> {
    if args.is_empty() {
        return Err(
            "Usage: nami add <git-url> [--name <alias>] [--tag <tag> | --branch <branch> | --rev <sha>]"
                .to_string(),
        );
    }
    let git_url = args[0].clone();
    let mut name_override: Option<String> = None;
    let mut tag: Option<String> = None;
    let mut branch: Option<String> = None;
    let mut rev: Option<String> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--name" if i + 1 < args.len() => {
                name_override = Some(args[i + 1].clone());
                i += 2;
            }
            "--tag" if i + 1 < args.len() => {
                tag = Some(args[i + 1].clone());
                i += 2;
            }
            "--branch" if i + 1 < args.len() => {
                branch = Some(args[i + 1].clone());
                i += 2;
            }
            "--rev" if i + 1 < args.len() => {
                rev = Some(args[i + 1].clone());
                i += 2;
            }
            other => return Err(format!("Unknown flag `{other}` for `nami add`")),
        }
    }

    let pkg_name = name_override.unwrap_or_else(|| derive_package_name(&git_url));
    let manifest_path = project_dir.join("nami.toml");
    let mut manifest = if manifest_path.is_file() {
        let src = fs::read_to_string(&manifest_path)
            .map_err(|e| format!("failed to read {}: {e}", manifest_path.display()))?;
        parse_manifest(&src)?
    } else {
        let proj = project_dir
            .canonicalize()
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "nami-app".to_string());
        Manifest {
            package: PackageMeta {
                name: proj,
                version: "0.1.0".to_string(),
                entry: "main.nm".to_string(),
                edition: Edition::E2027,
            },
            dependencies: BTreeMap::new(),
            c_libs: BTreeMap::new(),
        }
    };

    let dep = DepSpec {
        git: git_url.clone(),
        tag: tag.clone(),
        branch: branch.clone(),
        rev: rev.clone(),
    };
    let packages_dir = project_dir.join(".nami").join("packages");
    let sha = fetch_and_checkout(&pkg_name, &dep, rev.as_deref(), &packages_dir)?;

    manifest.dependencies.insert(pkg_name.clone(), dep);
    fs::write(&manifest_path, format_manifest(&manifest))
        .map_err(|e| format!("failed to write {}: {e}", manifest_path.display()))?;

    let lock_path = project_dir.join("nami.lock");
    let mut lock = if lock_path.is_file() {
        let src = fs::read_to_string(&lock_path)
            .map_err(|e| format!("failed to read {}: {e}", lock_path.display()))?;
        parse_lockfile(&src)?
    } else {
        Lockfile::default()
    };
    lock.packages.insert(
        pkg_name.clone(),
        LockedPkg {
            git: git_url,
            rev: sha.clone(),
            tag,
            branch,
        },
    );
    fs::write(&lock_path, format_lockfile(&lock))
        .map_err(|e| format!("failed to write {}: {e}", lock_path.display()))?;

    println!("Added `{pkg_name}` @ {sha}");
    Ok(())
}

pub fn cmd_install(project_dir: &Path) -> Result<(), String> {
    let manifest_path = project_dir.join("nami.toml");
    if !manifest_path.is_file() {
        return Err(format!(
            "No `nami.toml` found in {}. Run `nami init` first.",
            project_dir.display()
        ));
    }
    let src = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("failed to read {}: {e}", manifest_path.display()))?;
    let manifest = parse_manifest(&src)?;

    let lock_path = project_dir.join("nami.lock");
    let mut lock = if lock_path.is_file() {
        let lsrc = fs::read_to_string(&lock_path)
            .map_err(|e| format!("failed to read {}: {e}", lock_path.display()))?;
        parse_lockfile(&lsrc)?
    } else {
        Lockfile::default()
    };

    let packages_dir = project_dir.join(".nami").join("packages");
    for (name, dep) in &manifest.dependencies {
        let pinned = lock
            .packages
            .get(name)
            .filter(|lp| lp.git == dep.git)
            .map(|lp| lp.rev.as_str());
        let sha = fetch_and_checkout(name, dep, pinned, &packages_dir)?;
        lock.packages.insert(
            name.clone(),
            LockedPkg {
                git: dep.git.clone(),
                rev: sha.clone(),
                tag: dep.tag.clone(),
                branch: dep.branch.clone(),
            },
        );
        println!("Installed `{name}` @ {sha}");
    }

    if !manifest.dependencies.is_empty() {
        fs::write(&lock_path, format_lockfile(&lock))
            .map_err(|e| format!("failed to write {}: {e}", lock_path.display()))?;
    }
    println!("Installed {} package(s).", manifest.dependencies.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_round_trips_deps_and_c_libs() {
        let input = r#"
[package]
name = "api-app"
version = "0.2.0"
entry = "src/main.nm"

[dependencies]
simple = "https://github.com/example/simple.git"
pinned = { git = "https://github.com/example/pinned.git", tag = "v1.0.0" }

[c-libs]
sqlite = { include = "/usr/include", lib_dir = "/usr/lib", link = "sqlite3" }
"#;
        let m = parse_manifest(input).unwrap();
        assert_eq!(m.package.name, "api-app");
        assert_eq!(m.dependencies.len(), 2);
        assert_eq!(m.dependencies["pinned"].tag.as_deref(), Some("v1.0.0"));
        assert_eq!(m.c_libs["sqlite"].link.as_deref(), Some("sqlite3"));

        let printed = format_manifest(&m);
        let reparsed = parse_manifest(&printed).unwrap();
        assert_eq!(m, reparsed);
    }

    #[test]
    fn lockfile_round_trips() {
        let mut lock = Lockfile::default();
        lock.packages.insert(
            "foo".to_string(),
            LockedPkg {
                git: "https://example.com/foo.git".to_string(),
                rev: "deadbeef".to_string(),
                tag: Some("v0.1.0".to_string()),
                branch: None,
            },
        );
        let text = format_lockfile(&lock);
        let parsed = parse_lockfile(&text).unwrap();
        assert_eq!(lock, parsed);
    }

    #[test]
    fn derives_clean_package_names() {
        assert_eq!(
            derive_package_name("https://github.com/nukumalik/nami-utils.git"),
            "nami-utils"
        );
        assert_eq!(derive_package_name("/tmp/my_pkg/"), "my_pkg");
    }

    #[test]
    fn add_and_install_work_with_local_git_repo() {
        let base = std::env::temp_dir().join(format!("nami_pkg_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let dep_repo = base.join("dep_math");
        let app_dir = base.join("my_app");
        fs::create_dir_all(&dep_repo).unwrap();
        fs::create_dir_all(&app_dir).unwrap();

        fs::write(
            dep_repo.join("main.nm"),
            "export function addOne(x: int): int {\n  return x + 1\n}\n",
        )
        .unwrap();

        let run_git = |dir: &Path, args: &[&str]| {
            let st = Command::new("git")
                .arg("-C")
                .arg(dir)
                .args(args)
                .status()
                .unwrap();
            assert!(st.success(), "git {args:?} failed");
        };
        run_git(&dep_repo, &["init", "-b", "main"]);
        run_git(&dep_repo, &["config", "user.email", "test@nami.local"]);
        run_git(&dep_repo, &["config", "user.name", "Nami Test"]);
        run_git(&dep_repo, &["add", "."]);
        run_git(&dep_repo, &["commit", "-m", "init"]);

        cmd_add(
            &app_dir,
            &[
                dep_repo.to_string_lossy().into_owned(),
                "--name".into(),
                "dep_math".into(),
            ],
        )
        .unwrap();

        assert!(app_dir.join("nami.toml").is_file());
        assert!(app_dir.join("nami.lock").is_file());
        assert!(app_dir.join(".nami/packages/dep_math/main.nm").is_file());

        // Wipe installed cache and verify `nami install` restores pinned SHA
        fs::remove_dir_all(app_dir.join(".nami")).unwrap();
        cmd_install(&app_dir).unwrap();
        assert!(app_dir.join(".nami/packages/dep_math/main.nm").is_file());

        let resolved = resolve_installed_package(&app_dir.join("main.nm"), "dep_math");
        assert!(resolved.is_some());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn manifest_supports_editions_2026_and_2027() {
        let v1_toml = "[package]\nname = \"legacy\"\nversion = \"1.0.0\"\nentry = \"main.nm\"\n";
        let m1 = parse_manifest(v1_toml).unwrap();
        assert_eq!(m1.package.edition, Edition::E2026);

        let v2_toml = "[package]\nname = \"modern\"\nversion = \"2.0.0\"\nentry = \"main.nm\"\nedition = \"2027\"\n";
        let m2 = parse_manifest(v2_toml).unwrap();
        assert_eq!(m2.package.edition, Edition::E2027);
        assert!(format_manifest(&m2).contains("edition = \"2027\""));

        let bad = "[package]\nname = \"bad\"\nedition = \"2099\"\n";
        assert!(parse_manifest(bad).is_err());
    }
}
