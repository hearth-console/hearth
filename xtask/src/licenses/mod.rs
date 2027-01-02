//! `cargo xtask licenses`: the notices of the crates linked into the image's
//! programs, the home service and the boot loaders
//! ([ADR 0039](../../../docs/adr/0039-licence-notices-from-the-build.md)).

mod crates;
pub mod files;
mod html;
mod kbuild;
mod list;
pub mod notice;
pub mod rule;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use clap::Subcommand;

use crate::cores::compiled;
use crate::repo_root;
use crates::Graph;
use files::{copy, files_under};

/// BathynomOS's own programs in the image.
const PROGRAMS: [&str; 15] = [
    "bathynomos-album",
    "bathynomos-app-network",
    "bathynomos-compositor",
    "bathynomos-disc",
    "bathynomos-emu",
    "bathynomos-engine-init",
    "bathynomos-machine",
    "bathynomos-native",
    "bathynomos-pc",
    "bathynomos-recovery",
    "bathynomos-report",
    "bathynomos-retroachievements",
    "bathynomos-self-test",
    "bathynomos-shell",
    "bathynomos-sync",
];

/// The packages that build them.
const PACKAGES: [&str; 15] = [
    "bathynomos-album-service",
    "bathynomos-app-network",
    "bathynomos-compositor",
    "bathynomos-emu",
    "bathynomos-engine-init",
    "bathynomos-library",
    "bathynomos-machine",
    "bathynomos-native",
    "bathynomos-pc",
    "bathynomos-recovery",
    "bathynomos-report",
    "bathynomos-retroachievements",
    "bathynomos-self-test",
    "bathynomos-shell",
    "bathynomos-sync",
];

/// The home service, which is published apart from the image.
const HOME: &str = "bathynomos-home";

/// Where the image installs licence texts and notices.
const LICENSES_DIR: &str = "usr/share/licenses";

#[derive(clap::Args)]
pub struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// The crates of BathynomOS's programs, the code from other projects in its own
    /// sources, and Rust's standard library. Checks those of the home service too.
    Bathynomos {
        /// The image's tree, with the programs already in `usr/bin` [default: only check].
        #[arg(long, value_name = "DIR")]
        destdir: Option<PathBuf>,
    },
    /// The same for the static builds of the home service, with the C library.
    Home {
        /// The tree of the container.
        #[arg(long, value_name = "DIR")]
        destdir: PathBuf,
    },
    /// The crates of InputPlumber.
    Inputplumber {
        /// InputPlumber's source, with BathynomOS's patches applied.
        #[arg(long, value_name = "DIR")]
        source: PathBuf,
        /// The image's tree [default: only check].
        #[arg(long, value_name = "DIR")]
        destdir: Option<PathBuf>,
    },
    /// The list of every component of an image, once all are installed.
    List {
        /// The image's tree.
        #[arg(long, value_name = "DIR")]
        root: PathBuf,
    },
    /// U-Boot, with the device trees that come with it.
    UBoot {
        /// U-Boot's source, where it was built.
        #[arg(long, value_name = "DIR")]
        source: PathBuf,
        /// What the names of those device trees start with.
        #[arg(long, value_name = "PREFIX")]
        trees: String,
        /// The machines it is built for: the notices of each build have their own file.
        #[arg(long, value_name = "NAME")]
        machines: String,
        /// The image's tree.
        #[arg(long, value_name = "DIR")]
        destdir: PathBuf,
    },
    /// Trusted Firmware-A, which starts U-Boot.
    TrustedFirmware {
        /// Its source, where it was built.
        #[arg(long, value_name = "DIR")]
        source: PathBuf,
        /// The platform it was built for.
        #[arg(long, value_name = "NAME")]
        platform: String,
        /// The image's tree.
        #[arg(long, value_name = "DIR")]
        destdir: PathBuf,
    },
}

pub fn run(args: &Args) -> Result<()> {
    match &args.command {
        Command::Bathynomos { destdir } => bathynomos(destdir.as_deref()),
        Command::Home { destdir } => home(&destdir.join(LICENSES_DIR)),
        Command::Inputplumber { source, destdir } => {
            let texts = repo_root().join("image/inputplumber/licenses");
            let graph = Graph::load(source, &["inputplumber"], &texts)?;
            check_used(&graph.unused)?;
            println!("{} crates checked", graph.crates.len());
            if let Some(destdir) = destdir {
                graph.install(&destdir.join(LICENSES_DIR), "inputplumber")?;
            }
            Ok(())
        }
        Command::List { root } => {
            let components = list::components(root, &list::others(&repo_root())?)?;
            println!("{} components", components.len());
            let list = root.join(bathynomos_components::LIST.trim_start_matches('/'));
            bathynomos_components::write(components, &list)
                .with_context(|| format!("failed to write {}", list.display()))
        }
        Command::UBoot {
            source,
            trees,
            machines,
            destdir,
        } => {
            let licenses = destdir.join(LICENSES_DIR).join("u-boot");
            install_texts(&source.join("Licenses"), &licenses)?;
            let notices = licenses.join(format!("NOTICES-{machines}"));
            write_notices(source, &kbuild::sources(source, trees)?, &notices)
        }
        Command::TrustedFirmware {
            source,
            platform,
            destdir,
        } => {
            let licenses = destdir.join(LICENSES_DIR).join("trusted-firmware-a");
            trusted_firmware(source, platform, &licenses)
        }
    }
}

/// Installs in `licenses` the notices of what Trusted Firmware-A is made from for `platform`,
/// and the texts of the licences they name.
fn trusted_firmware(source: &Path, platform: &str, licenses: &Path) -> Result<()> {
    install_texts(&source.join("licenses"), licenses)?;
    // The text of its own licence with the list of the files that have another, and the
    // licence of the part of LLVM in it.
    for text in ["docs/license.rst", "lib/compiler-rt/LICENSE.TXT"] {
        copy(&source.join(text), &licenses.join(text), 0o644)?;
    }
    let build = source.join("build").join(platform).join("release");
    // The firmware of the RK3399's second processor is compiled from its own directory.
    let second = source
        .join("plat/rockchip")
        .join(platform)
        .join("drivers/m0");
    let sources = compiled::sources_of(source, &build, &second)?;
    let notices = licenses.join(format!("NOTICES-{platform}"));
    write_notices(source, &sources, &notices)
}

/// Installs in `output` the licence texts that a project keeps in the directory `texts`.
fn install_texts(texts: &Path, output: &Path) -> Result<()> {
    for file in files_under(texts)? {
        copy(&texts.join(&file), &output.join(&file), 0o644)?;
    }
    Ok(())
}

/// Writes in `path` the notices of `sources`, files of the directory `source`.
fn write_notices(source: &Path, sources: &[PathBuf], path: &Path) -> Result<()> {
    let notices = notice::collect(source, sources)?;
    fs::write(path, notices).with_context(|| format!("failed to write {}", path.display()))
}

fn bathynomos(destdir: Option<&Path>) -> Result<()> {
    let image = Notices::collect(&PACKAGES)?;
    let home = Notices::collect(&[HOME])?;
    check_used(&(&image.graph.unused & &home.graph.unused))?;
    let others = list::others(&repo_root())?;
    println!("{} other components checked", others.len());
    for (name, _) in &image.projects {
        ensure!(
            others.iter().any(|other| other.directory == *name),
            "{} is missing from image/licenses/components.toml",
            name.display()
        );
    }
    let Some(destdir) = destdir else {
        return Ok(());
    };
    check_programs(&destdir.join("usr/bin"))?;
    image.install(&destdir.join(LICENSES_DIR))
}

fn home(licenses: &Path) -> Result<()> {
    Notices::collect(&[HOME])?.install(licenses)?;
    copy(
        &repo_root().join("home/bathynomos-home/dist/licenses/musl.txt"),
        &licenses.join("musl/COPYRIGHT"),
        0o644,
    )
}

/// Fails if a text is kept for a crate that nothing is built from.
fn check_used(unused: &BTreeSet<String>) -> Result<()> {
    ensure!(
        unused.is_empty(),
        "crates.toml names crates that are not used: {unused:?}"
    );
    Ok(())
}

/// What comes with programs of BathynomOS.
struct Notices {
    graph: Graph,
    /// The notices of the code from other projects in BathynomOS's own sources.
    sources: String,
    /// The projects that its crates hold whole, as [`whole_projects`] gives them.
    projects: Vec<(PathBuf, PathBuf)>,
}

impl Notices {
    /// Checks and collects those of the programs that `packages` build.
    fn collect(packages: &[&str]) -> Result<Self> {
        let root = repo_root();
        let graph = Graph::load(&root, packages, &root.join("image/licenses"))?;
        println!("{} crates checked", graph.crates.len());
        let tagged = tagged_sources(&root, &graph.own)?;
        let sources = notice::collect(&root, &tagged)?;
        for source in &tagged {
            ensure!(
                sources.lines().any(|line| Path::new(line) == source),
                "no notice was found in {}",
                source.display()
            );
        }
        let projects = whole_projects(&graph.own)?;
        Ok(Self {
            graph,
            sources,
            projects,
        })
    }

    fn install(&self, licenses: &Path) -> Result<()> {
        let root = repo_root();
        self.graph.install(licenses, "bathynomos")?;
        for (name, source) in &self.projects {
            let output = licenses.join(name);
            copy(&source.join("LICENSE"), &output.join("LICENSE"), 0o644)?;
            write_notices(source, &files_under(source)?, &output.join("NOTICES"))?;
        }
        let bathynomos = licenses.join("bathynomos");
        for file in files_under(&root.join("LICENSES"))? {
            copy(
                &root.join("LICENSES").join(&file),
                &bathynomos.join(&file),
                0o644,
            )?;
        }
        let path = bathynomos.join("NOTICES");
        fs::write(&path, &self.sources)
            .with_context(|| format!("failed to write {}", path.display()))?;
        copy(
            &crates::sysroot()?.join("share/doc/rust/COPYRIGHT-library.html"),
            &licenses.join("rust/COPYRIGHT-library.html"),
            0o644,
        )
    }
}

/// Fails unless [`PROGRAMS`] are the programs of BathynomOS in `bin`.
fn check_programs(bin: &Path) -> Result<()> {
    let installed: BTreeSet<_> = files_under(bin)?
        .into_iter()
        .map(|file| file.display().to_string())
        .filter(|name| name.starts_with("bathynomos-"))
        .collect();
    ensure!(
        installed.iter().eq(PROGRAMS.iter()),
        "the image has the programs {installed:?} of BathynomOS, and the notices cover {PROGRAMS:?}"
    );
    Ok(())
}

/// The projects whose sources the crates in `directories` hold whole and compile, by the name
/// of their directory: each has its licence there.
fn whole_projects(directories: &[PathBuf]) -> Result<Vec<(PathBuf, PathBuf)>> {
    let mut projects = Vec::new();
    for directory in directories {
        let entries = fs::read_dir(directory)
            .with_context(|| format!("failed to read {}", directory.display()))?;
        for entry in entries {
            let entry = entry?;
            if entry.path().join("LICENSE").is_file() {
                projects.push((entry.file_name().into(), entry.path()));
            }
        }
    }
    projects.sort();
    Ok(projects)
}

/// The files of the crates in `directories` that carry a licence tag of their own:
/// those that come from another project (`REUSE.toml`).
fn tagged_sources(root: &Path, directories: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut tagged = Vec::new();
    for directory in directories {
        let directory = directory
            .strip_prefix(root)
            .context("a crate of BathynomOS is outside of the repository")?;
        for file in files_under(&root.join(directory))? {
            let file = directory.join(file);
            let bytes = fs::read(root.join(&file))
                .with_context(|| format!("failed to read {}", file.display()))?;
            if memchr::memmem::find(&bytes, b"SPDX-License-Identifier").is_some() {
                tagged.push(file);
            }
        }
    }
    tagged.sort();
    Ok(tagged)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notices_cover_exactly_the_programs_of_the_image() -> Result<()> {
        let bin = tempfile::tempdir()?;
        for name in PROGRAMS.iter().chain(&["inputplumber"]) {
            fs::write(bin.path().join(name), "")?;
        }
        check_programs(bin.path())?;
        fs::write(bin.path().join("bathynomos-new"), "")?;
        assert!(check_programs(bin.path()).is_err());
        Ok(())
    }

    #[test]
    fn a_project_held_whole_is_found_by_its_licence() -> Result<()> {
        let root = tempfile::tempdir()?;
        let own = root.path().join("bindings");
        fs::create_dir_all(own.join("src"))?;
        fs::create_dir_all(own.join("library/src"))?;
        assert_eq!(whole_projects(std::slice::from_ref(&own))?, []);
        fs::write(own.join("library/LICENSE"), "MIT")?;
        assert_eq!(
            whole_projects(std::slice::from_ref(&own))?,
            [(PathBuf::from("library"), own.join("library"))]
        );
        Ok(())
    }

    #[test]
    fn only_the_files_with_a_licence_tag_are_collected() -> Result<()> {
        let root = tempfile::tempdir()?;
        let shaders = root.path().join("game/shaders");
        fs::create_dir_all(&shaders)?;
        // Split, so that this file does not carry the tag itself.
        let tag = concat!("// SPDX-License-", "Identifier: MIT");
        fs::write(shaders.join("ported.frag"), tag)?;
        fs::write(shaders.join("own.frag"), "void main() {}")?;
        assert_eq!(
            tagged_sources(root.path(), &[root.path().join("game")])?,
            [PathBuf::from("game/shaders/ported.frag")]
        );
        Ok(())
    }
}
