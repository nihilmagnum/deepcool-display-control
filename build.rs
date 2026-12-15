fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=Cargo.toml");
    #[cfg(feature = "deb")]
    deb::generate_notices()?;
    Ok(())
}

#[cfg(feature = "deb")]
mod deb {
    use std::collections::{BTreeMap, BTreeSet};
    use std::env;
    use std::error::Error;
    use std::fmt::Write;
    use std::fs;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    use serde::Deserialize;

    pub(super) fn generate_notices() -> Result<(), Box<dyn Error>> {
        println!("cargo:rerun-if-changed=Cargo.lock");
        let output = Command::new(env::var("CARGO")?)
            .args(["metadata", "--locked", "--format-version=1", "--filter-platform", &env::var("TARGET")?])
            .stderr(Stdio::inherit())
            .output()?;
        if !output.status.success() {
            return Err("cargo metadata failed".into());
        }
        let metadata: Metadata = serde_json::from_slice(&output.stdout)?;
        let dependencies = metadata.resolve.dependencies();
        let mut notices = String::new();
        for package in metadata.packages {
            if dependencies.contains(package.id.as_str()) {
                package.append_notices(&mut notices)?;
            }
        }
        // cargo-deb читает ресурсы по фиксированным путям относительно Cargo.toml.
        fs::create_dir_all("target")?;
        fs::write("target/DEPENDENCY_LICENSES", notices)?;
        Ok(())
    }

    #[derive(Deserialize)]
    struct Metadata {
        packages: Vec<Package>,
        resolve: Resolve,
    }

    #[derive(Deserialize)]
    struct Resolve {
        root: String,
        nodes: Vec<Node>,
    }

    #[derive(Deserialize)]
    struct Node {
        id: String,
        deps: Vec<Dependency>,
    }

    #[derive(Deserialize)]
    struct Dependency {
        pkg: String,
        dep_kinds: Vec<DependencyKind>,
    }

    #[derive(Deserialize)]
    struct DependencyKind {
        kind: Option<String>,
    }

    impl Resolve {
        fn dependencies(&self) -> BTreeSet<&str> {
            let graph: BTreeMap<_, _> = self.nodes.iter().map(|node| (node.id.as_str(), &node.deps)).collect();
            let mut pending = vec![self.root.as_str()];
            let mut packages = BTreeSet::new();
            while let Some(id) = pending.pop() {
                for dep in graph[id] {
                    // В cargo metadata обычная зависимость имеет kind = null.
                    if dep.dep_kinds.iter().any(|k| k.kind.is_none()) && packages.insert(dep.pkg.as_str()) {
                        pending.push(&dep.pkg);
                    }
                }
            }
            packages
        }
    }

    #[derive(Deserialize)]
    struct Package {
        id: String,
        name: String,
        version: String,
        license: Option<String>,
        manifest_path: PathBuf,
    }

    impl Package {
        fn append_notices(&self, notices: &mut String) -> Result<(), Box<dyn Error>> {
            let name = &self.name;
            let version = &self.version;
            let license = self.license.as_deref().unwrap_or("see license below");
            writeln!(notices, "{name} {version} ({license})")?;
            writeln!(notices, "Source: https://crates.io/api/v1/crates/{name}/{version}/download")?;
            let mut files = BTreeMap::new();
            let mut has_license = false;
            for entry in fs::read_dir(self.manifest_path.parent().unwrap())? {
                let entry = entry?;
                let path = entry.path();
                let filename = entry.file_name().to_string_lossy().into_owned();
                let upper = filename.to_ascii_uppercase();
                let is_license = ["LICENSE", "UNLICENSE", "COPYING"].iter().any(|prefix| upper.starts_with(prefix));
                if !(is_license || upper.starts_with("COPYRIGHT") || upper.starts_with("NOTICE")) || !path.is_file() {
                    continue;
                }
                println!("cargo:rerun-if-changed={}", path.display());
                let text = fs::read_to_string(path)?;
                has_license |= is_license && upper != "LICENSE-THIRD-PARTY" && !text.trim().is_empty();
                files.insert(filename, text);
            }
            if !has_license {
                return Err(format!("missing license for {name} {version}").into());
            }
            for (file, text) in files {
                writeln!(notices, "\n{file}\n{}\n", text.trim_end())?;
            }
            Ok(())
        }
    }
}
