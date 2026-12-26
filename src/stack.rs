use crate::project_setup::read_manifest;
use serde::Serialize;
use serde_json::Value;
use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
use yaml_rust2::YamlLoader;

#[derive(Default, Serialize)]
pub struct Stack {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    packages: Vec<NodePackage>,
    frontend: Vec<Technology>,
    backend: Vec<Technology>,
    databases: Vec<Technology>,
    runtime: Vec<Technology>,
    tooling: Vec<Technology>,
}

#[derive(Serialize)]
struct NodePackage {
    name: &'static str,
    installed: Option<String>,
    source: String,
}

// A dependency range is not evidence of an installed version. Look in
// the package folder first, then in parent workspaces up to the project root.
fn installed_version(root: &Path, dir: &Path, key: &str) -> Option<String> {
    for parent in dir.ancestors().take_while(|path| path.starts_with(root)) {
        let file = parent.join("node_modules").join(key).join("package.json");
        if let Some(raw) = read_manifest(&file) {
            let manifest: Value = serde_json::from_str(&raw).ok()?;
            if manifest["name"] != key {
                return None;
            }
            let version = manifest["version"].as_str()?;
            return semver::Version::parse(version).ok().map(|v| v.to_string());
        }
    }
    None
}

#[derive(Serialize)]
struct Technology {
    name: &'static str,
    version: Option<String>,
    source: String,
}

pub const COMPOSE_FILES: [&str; 4] = [
    "compose.yaml",
    "compose.yml",
    "docker-compose.yaml",
    "docker-compose.yml",
];

const FRONTEND: &[(&str, &str)] = &[
    ("react", "React"),
    ("next", "Next.js"),
    ("vue", "Vue"),
    ("nuxt", "Nuxt"),
    ("@angular/core", "Angular"),
    ("svelte", "Svelte"),
    ("@sveltejs/kit", "SvelteKit"),
    ("astro", "Astro"),
    ("solid-js", "SolidJS"),
    ("@remix-run/react", "Remix"),
    ("react-native", "React Native"),
    ("expo", "Expo"),
];
const BACKEND: &[(&str, &str)] = &[
    ("express", "Express"),
    ("fastify", "Fastify"),
    ("@nestjs/core", "NestJS"),
    ("koa", "Koa"),
    ("hono", "Hono"),
    ("@hapi/hapi", "Hapi"),
];
const DATABASES: &[(&str, &str)] = &[
    ("pg", "PostgreSQL"),
    ("postgres", "PostgreSQL"),
    ("mysql2", "MySQL"),
    ("better-sqlite3", "SQLite"),
    ("sqlite3", "SQLite"),
    ("@libsql/client", "libSQL"),
    ("mongodb", "MongoDB"),
    ("mongoose", "MongoDB"),
    ("ioredis", "Redis"),
    ("redis", "Redis"),
    ("@supabase/supabase-js", "Supabase"),
    ("firebase", "Firebase"),
    ("mssql", "SQL Server"),
    ("@upstash/redis", "Redis"),
];
const NODE_TOOLS: &[(&str, &str)] = &[
    ("vite", "Vite"),
    ("typescript", "TypeScript"),
    ("tailwindcss", "Tailwind CSS"),
    ("@tauri-apps/api", "Tauri"),
    ("electron", "Electron"),
    ("prisma", "Prisma"),
    ("drizzle-orm", "Drizzle ORM"),
    ("wrangler", "Wrangler"),
];
const PYTHON_BACKEND: &[(&str, &str)] = &[
    ("django", "Django"),
    ("flask", "Flask"),
    ("fastapi", "FastAPI"),
    ("starlette", "Starlette"),
    ("litestar", "Litestar"),
    ("aiohttp", "aiohttp"),
];
const PYTHON_DATABASES: &[(&str, &str)] = &[
    ("psycopg", "PostgreSQL"),
    ("psycopg2", "PostgreSQL"),
    ("psycopg2-binary", "PostgreSQL"),
    ("asyncpg", "PostgreSQL"),
    ("pymongo", "MongoDB"),
    ("redis", "Redis"),
    ("aiosqlite", "SQLite"),
    ("pymysql", "MySQL"),
    ("mysqlclient", "MySQL"),
];

pub fn detect(root: &Path) -> Stack {
    let mut stack = Stack::default();
    for dir in project_dirs(root) {
        scan(root, &dir, &mut stack);
    }
    stack
}

pub(crate) fn project_dirs(root: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![root.to_path_buf()];
    for name in [
        "frontend",
        "web",
        "client",
        "backend",
        "server",
        "api",
        "mobile",
        "src-tauri",
        "apps",
        "packages",
        "services",
    ] {
        let dir = root.join(name);
        if !local_dir(&dir) {
            continue;
        }
        if matches!(name, "apps" | "packages" | "services") {
            let mut children: Vec<_> = fs::read_dir(&dir)
                .into_iter()
                .flatten()
                .take(96)
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| local_dir(path))
                .collect();
            children.sort_unstable();
            dirs.extend(children.into_iter().take(16));
        }
        dirs.push(dir);
    }
    dirs
}

fn local_dir(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .is_ok_and(|meta| meta.is_dir() && meta.file_attributes() & 0x400 == 0)
}

fn scan(root: &Path, dir: &Path, stack: &mut Stack) {
    let source = |file: &str| {
        dir.join(file)
            .strip_prefix(root)
            .unwrap_or(dir)
            .to_string_lossy()
            .replace('\\', "/")
    };
    node_stack(root, dir, stack, &source);
    toolchain_versions(dir, stack, &source);
    if let Some(manifest) =
        read_manifest(&dir.join("Cargo.toml")).and_then(|s| toml::from_str::<toml::Value>(&s).ok())
    {
        let from = source("Cargo.toml");
        let spec = |key| {
            manifest
                .get("package")
                .and_then(|group| group.get(key))
                .and_then(toml::Value::as_str)
        };
        add(&mut stack.runtime, "Rust", spec("rust-version"), &from);
        let workspace = manifest
            .get("workspace")
            .and_then(|value| value.get("dependencies"));
        let root_manifest = (dir != root)
            .then(|| read_manifest(&root.join("Cargo.toml")))
            .flatten()
            .and_then(|text| toml::from_str::<toml::Value>(&text).ok());
        let root_dependencies = root_manifest
            .as_ref()
            .and_then(|value| value.get("workspace"))
            .and_then(|value| value.get("dependencies"));
        for table in [manifest.get("dependencies"), workspace]
            .into_iter()
            .flatten()
        {
            let dep = |key: &str| {
                table.as_table()?.iter().find_map(|(alias, value)| {
                    let inherited = value
                        .get("workspace")
                        .and_then(toml::Value::as_bool)
                        .unwrap_or(false);
                    let declared = if inherited {
                        workspace.or(root_dependencies)?.get(alias)?
                    } else {
                        value
                    };
                    let package = declared
                        .get("package")
                        .and_then(toml::Value::as_str)
                        .unwrap_or(alias);
                    (package == key).then_some((
                        declared,
                        if inherited && workspace.is_none() {
                            "Cargo.toml"
                        } else {
                            &from
                        },
                    ))
                })
            };
            for (key, name) in [
                ("axum", "Axum"),
                ("actix-web", "Actix Web"),
                ("rocket", "Rocket"),
                ("warp", "Warp"),
                ("tonic", "Tonic"),
            ] {
                if let Some((version, source)) = dep(key) {
                    add(&mut stack.backend, name, toml_version(version), source);
                }
            }
            for (key, name) in [
                ("tauri", "Tauri"),
                ("worker", "Cloudflare Workers SDK"),
                ("sqlx", "SQLx"),
                ("tokio", "Tokio"),
            ] {
                if let Some((version, source)) = dep(key) {
                    add(&mut stack.tooling, name, toml_version(version), source);
                }
            }
            for (key, name) in [
                ("rusqlite", "SQLite"),
                ("tokio-postgres", "PostgreSQL"),
                ("mongodb", "MongoDB"),
                ("redis", "Redis"),
            ] {
                if table.get(key).is_some() {
                    add(&mut stack.databases, name, None, &from);
                }
            }
            if let Some(features) = table
                .get("sqlx")
                .and_then(|dep| dep.get("features"))
                .and_then(toml::Value::as_array)
            {
                for (key, name) in [
                    ("sqlite", "SQLite"),
                    ("postgres", "PostgreSQL"),
                    ("mysql", "MySQL"),
                ] {
                    if features.iter().any(|feature| feature.as_str() == Some(key)) {
                        add(&mut stack.databases, name, None, &from);
                    }
                }
            }
        }
    }
    if let Some(text) = read_manifest(&dir.join("requirements.txt")) {
        let from = source("requirements.txt");
        add(&mut stack.runtime, "Python", None, &from);
        for line in text.lines() {
            python_requirement(stack, line, &from);
        }
    }
    if let Some(manifest) = read_manifest(&dir.join("pyproject.toml"))
        .and_then(|s| toml::from_str::<toml::Value>(&s).ok())
    {
        let from = source("pyproject.toml");
        let spec = manifest.get("project");
        add(
            &mut stack.runtime,
            "Python",
            spec.and_then(|p| p.get("requires-python"))
                .and_then(toml::Value::as_str),
            &from,
        );
        if let Some(deps) = spec
            .and_then(|p| p.get("dependencies"))
            .and_then(toml::Value::as_array)
        {
            for dep in deps.iter().filter_map(toml::Value::as_str) {
                python_requirement(stack, dep, &from);
            }
        }
        if let Some(deps) = manifest
            .get("tool")
            .and_then(|tool| tool.get("poetry"))
            .and_then(|poetry| poetry.get("dependencies"))
            .and_then(toml::Value::as_table)
        {
            for (name, version) in deps {
                python_dependency(
                    stack,
                    &name.to_ascii_lowercase(),
                    toml_version(version),
                    &from,
                );
            }
        }
    }
    if let Some(text) = read_manifest(&dir.join("go.mod")) {
        let from = source("go.mod");
        let version = text.lines().find_map(|line| line.strip_prefix("go "));
        add(&mut stack.runtime, "Go", version, &from);
        for (module, name) in [
            ("github.com/gin-gonic/gin", "Gin"),
            ("github.com/gofiber/fiber", "Fiber"),
            ("github.com/labstack/echo", "Echo"),
        ] {
            if text.lines().any(|line| {
                line.split_whitespace().any(|part| {
                    part == module
                        || part
                            .strip_prefix(module)
                            .is_some_and(|suffix| suffix.starts_with("/v"))
                })
            }) {
                add(&mut stack.backend, name, None, &from);
            }
        }
    }
    for file in COMPOSE_FILES {
        if let Some(text) = read_manifest(&dir.join(file)) {
            let from = source(file);
            add(&mut stack.tooling, "Docker Compose", None, &from);
            for (name, image) in compose_images(&text) {
                if let Some(image) = image.as_deref()
                    && let Some((database, tag)) = database_image(image)
                {
                    add(
                        &mut stack.databases,
                        database,
                        tag,
                        &format!("{from} · {name}"),
                    );
                }
            }
            break;
        }
    }
    for file in ["wrangler.jsonc", "wrangler.json", "wrangler.toml"] {
        let Some(text) = read_manifest(&dir.join(file)) else {
            continue;
        };
        let manifest: Option<Value> = if file.ends_with(".toml") {
            toml::from_str::<toml::Value>(&text)
                .ok()
                .and_then(|value| serde_json::to_value(value).ok())
        } else {
            jsonc_parser::parse_to_serde_value(&text, &Default::default()).ok()
        };
        let Some(manifest) = manifest.filter(Value::is_object) else {
            continue;
        };
        let from = source(file);
        add(&mut stack.backend, "Cloudflare Workers", None, &from);
        add(&mut stack.tooling, "Wrangler", None, &from);
        for (binding, name) in [
            ("d1_databases", "Cloudflare D1"),
            ("kv_namespaces", "Workers KV"),
            ("r2_buckets", "Cloudflare R2"),
            ("durable_objects", "Durable Objects"),
        ] {
            let declared = |config: &Value| {
                let value = if binding == "durable_objects" {
                    &config[binding]["bindings"]
                } else {
                    &config[binding]
                };
                value.as_array().is_some_and(|items| !items.is_empty())
            };
            if declared(&manifest)
                || manifest["env"]
                    .as_object()
                    .is_some_and(|env| env.values().any(declared))
            {
                add(&mut stack.databases, name, None, &from);
            }
        }
        break;
    }
    let prisma = "prisma/schema.prisma";
    if let Some(text) = read_manifest(&dir.join(prisma)) {
        let from = source(prisma);
        add(&mut stack.tooling, "Prisma", None, &from);
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            if key.trim() != "provider" {
                continue;
            }
            let Some(value) = value
                .trim()
                .strip_prefix('"')
                .and_then(|s| s.split_once('"'))
                .map(|(p, _)| p)
            else {
                continue;
            };
            if let Some((database, _)) = database_image(value) {
                add(&mut stack.databases, database, None, &from);
            }
        }
    }
    for (file, name) in [
        ("Dockerfile", "Docker"),
        ("gradlew", "Gradle"),
        ("gradlew.bat", "Gradle"),
    ] {
        if dir.join(file).is_file() {
            add(&mut stack.tooling, name, None, &source(file));
        }
    }
    for file in ["index.html", "ui/index.html", "public/index.html"] {
        if stack.frontend.is_empty() && dir.join(file).is_file() {
            add(&mut stack.frontend, "HTML", None, &source(file));
        }
    }
    for file in [
        "pom.xml",
        "build.gradle",
        "build.gradle.kts",
        "app/build.gradle",
        "app/build.gradle.kts",
    ] {
        if let Some(text) = read_manifest(&dir.join(file)) {
            let from = source(file);
            let language = if file.ends_with(".kts") {
                "JVM / Kotlin DSL"
            } else {
                "JVM"
            };
            add(
                &mut stack.runtime,
                language,
                xml_value(&text, "java.version"),
                &from,
            );
            if text.contains("spring-boot") || text.contains("org.springframework.boot") {
                add(&mut stack.backend, "Spring Boot", None, &from);
            }
            if text.contains("com.android.application") {
                add(&mut stack.frontend, "Android SDK", None, &from);
            }
        }
    }
    for path in fs::read_dir(dir)
        .into_iter()
        .flatten()
        .take(96)
        .flatten()
        .map(|entry| entry.path())
    {
        if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("csproj"))
            && let Some(text) = read_manifest(&path)
            && let Some(file) = path.file_name().and_then(|file| file.to_str())
        {
            let from = source(file);
            let framework = xml_value(&text, "TargetFramework");
            add(&mut stack.runtime, ".NET", framework, &from);
            if text.contains("Microsoft.NET.Sdk.Web") {
                add(&mut stack.backend, "ASP.NET Core", framework, &from);
            }
            for (provider, name) in [
                ("Npgsql", "PostgreSQL"),
                ("EntityFrameworkCore.Sqlite", "SQLite"),
                ("EntityFrameworkCore.SqlServer", "SQL Server"),
            ] {
                if text.contains(provider) {
                    add(&mut stack.databases, name, None, &from);
                }
            }
        }
    }
    for (file, runtime, frameworks) in [
        (
            "composer.json",
            "PHP",
            &[
                ("laravel/framework", "Laravel"),
                ("symfony/framework-bundle", "Symfony"),
            ][..],
        ),
        (
            "Gemfile",
            "Ruby",
            &[
                ("'rails'", "Ruby on Rails"),
                ("\"rails\"", "Ruby on Rails"),
                ("'sinatra'", "Sinatra"),
            ][..],
        ),
    ] {
        if let Some(text) = read_manifest(&dir.join(file)) {
            let from = source(file);
            add(&mut stack.runtime, runtime, None, &from);
            let json = serde_json::from_str::<Value>(&text).ok();
            for &(key, name) in frameworks {
                if let Some(manifest) = &json {
                    if let Some(version) = manifest["require"][key].as_str() {
                        add(&mut stack.backend, name, Some(version), &from);
                    }
                } else if file == "Gemfile"
                    && text
                        .lines()
                        .any(|line| line.trim_start().starts_with("gem ") && line.contains(key))
                {
                    add(&mut stack.backend, name, None, &from);
                }
            }
        }
    }
    if let Some(text) = read_manifest(&dir.join("pubspec.yaml"))
        && let Ok(documents) = YamlLoader::load_from_str(&text)
        && let Some(manifest) = documents.first()
    {
        let from = source("pubspec.yaml");
        add(
            &mut stack.runtime,
            "Dart",
            manifest["environment"]["sdk"].as_str(),
            &from,
        );
        if manifest["dependencies"]["flutter"]["sdk"].as_str() == Some("flutter") {
            add(
                &mut stack.frontend,
                "Flutter",
                manifest["environment"]["flutter"].as_str(),
                &from,
            );
        }
    }
}

fn xml_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let (_, text) = text.split_once(&format!("<{key}>"))?;
    text.split_once(&format!("</{key}>"))
        .map(|(value, _)| value.trim())
}

fn node_stack(root: &Path, dir: &Path, stack: &mut Stack, source: &impl Fn(&str) -> String) {
    let Some(manifest) = read_manifest(&dir.join("package.json"))
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    else {
        return;
    };
    let from = source("package.json");
    add(
        &mut stack.runtime,
        "Node.js",
        manifest["engines"]["node"]
            .as_str()
            .or_else(|| manifest["volta"]["node"].as_str()),
        &from,
    );
    if let Some((name, version)) = manifest["packageManager"]
        .as_str()
        .and_then(|value| value.split_once('@'))
    {
        let manager = match name {
            "npm" => Some("npm"),
            "pnpm" => Some("pnpm"),
            "yarn" => Some("Yarn"),
            "bun" => Some("Bun"),
            _ => None,
        };
        if let Some(manager) = manager {
            add(
                &mut stack.tooling,
                manager,
                Some(version.split('+').next().unwrap_or(version)),
                &from,
            );
        }
    }
    if !manifest["packageManager"].is_string() {
        for (file, name) in [
            ("pnpm-lock.yaml", "pnpm"),
            ("yarn.lock", "Yarn"),
            ("bun.lock", "Bun"),
            ("bun.lockb", "Bun"),
            ("package-lock.json", "npm"),
            ("npm-shrinkwrap.json", "npm"),
        ] {
            if dir.join(file).is_file() {
                add(&mut stack.tooling, name, None, &source(file));
            }
        }
    }
    let catalogue = if dir.join("pnpm-workspace.yaml").is_file() {
        dir
    } else {
        root
    };
    let catalog = read_manifest(&catalogue.join("pnpm-workspace.yaml"))
        .and_then(|text| YamlLoader::load_from_str(&text).ok())
        .and_then(|documents| documents.into_iter().next());
    let catalog_source = catalogue
        .join("pnpm-workspace.yaml")
        .strip_prefix(root)
        .ok()
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    let dependency = |key: &str| {
        let raw = [
            "dependencies",
            "devDependencies",
            "optionalDependencies",
            "peerDependencies",
        ]
        .into_iter()
        .find_map(|group| {
            let packages = manifest[group].as_object()?;
            packages.get(key).and_then(Value::as_str).or_else(|| {
                packages.values().filter_map(Value::as_str).find(|value| {
                    value
                        .strip_prefix("npm:")
                        .and_then(|reference| reference.rsplit_once('@'))
                        .is_some_and(|(name, _)| name == key)
                })
            })
        })?;
        if let Some(name) = raw.strip_prefix("catalog:")
            && let Some(catalog) = &catalog
        {
            let value = if name.is_empty() {
                &catalog["catalog"][key]
            } else {
                &catalog["catalogs"][name][key]
            };
            if let Some(version) = value.as_str() {
                return Some((version.to_owned(), catalog_source.as_str()));
            }
            if let Some(version) = value.as_i64() {
                return Some((version.to_string(), catalog_source.as_str()));
            }
        }
        let spec = raw
            .strip_prefix("npm:")
            .and_then(|reference| reference.rsplit_once('@'))
            .map_or(raw, |(_, version)| version);
        Some((spec.to_owned(), from.as_str()))
    };
    for (group, rules, show_version) in [
        (&mut stack.frontend, FRONTEND, true),
        (&mut stack.backend, BACKEND, true),
        (&mut stack.databases, DATABASES, false),
        (&mut stack.tooling, NODE_TOOLS, true),
    ] {
        for &(key, name) in rules {
            if let Some((version, declared_in)) = dependency(key) {
                if stack.packages.len() < 128 {
                    stack.packages.push(NodePackage {
                        name: key,
                        installed: installed_version(root, dir, key),
                        source: from.clone(),
                    });
                }
                add(
                    group,
                    name,
                    show_version.then_some(version.as_str()),
                    declared_in,
                );
            }
        }
    }
    if let Some((version, declared_in)) = dependency("next")
        && ["app/api", "src/app/api", "pages/api", "src/pages/api"]
            .iter()
            .any(|path| local_dir(&dir.join(path)))
    {
        add(
            &mut stack.backend,
            "Next.js API routes",
            Some(&version),
            declared_in,
        );
    }
}

fn toolchain_versions(dir: &Path, stack: &mut Stack, source: &impl Fn(&str) -> String) {
    for (filename, runtime) in [
        (".nvmrc", "Node.js"),
        (".node-version", "Node.js"),
        (".python-version", "Python"),
        (".ruby-version", "Ruby"),
        (".go-version", "Go"),
        (".bun-version", "Bun"),
    ] {
        if let Some(text) = read_manifest(&dir.join(filename)) {
            add(
                &mut stack.runtime,
                runtime,
                text.lines().next(),
                &source(filename),
            );
        }
    }
    if let Some(text) = read_manifest(&dir.join(".tool-versions")) {
        for line in text.lines() {
            let mut fields = line.split_whitespace();
            let runtime = match fields.next() {
                Some("nodejs") => "Node.js",
                Some("python") => "Python",
                Some("ruby") => "Ruby",
                Some("rust") => "Rust",
                Some("golang") => "Go",
                Some("java") => "JVM",
                _ => continue,
            };
            for version in fields.take_while(|field| !field.starts_with('#')).take(3) {
                add(
                    &mut stack.runtime,
                    runtime,
                    Some(version),
                    &source(".tool-versions"),
                );
            }
        }
    }
    if let Some(text) = read_manifest(&dir.join("rust-toolchain.toml"))
        && let Ok(document) = toml::from_str::<toml::Value>(&text)
    {
        let channel = document
            .get("toolchain")
            .and_then(|value| value.get("channel"))
            .and_then(toml::Value::as_str);
        if channel.is_some() {
            add(
                &mut stack.runtime,
                "Rust",
                channel,
                &source("rust-toolchain.toml"),
            );
        }
    }
    if let Some(text) = read_manifest(&dir.join("global.json"))
        && let Ok(manifest) = serde_json::from_str::<Value>(&text)
        && let Some(version) = manifest["sdk"]["version"].as_str()
    {
        add(
            &mut stack.runtime,
            ".NET SDK",
            Some(version),
            &source("global.json"),
        );
    }
}
fn python_requirement(stack: &mut Stack, line: &str, source: &str) {
    let line = line.trim();
    let end = line
        .find(|ch: char| !ch.is_ascii_alphanumeric() && !matches!(ch, '-' | '_' | '.'))
        .unwrap_or(line.len());
    let (name, spec) = line.split_at(end);
    let spec = spec
        .split_once(']')
        .map_or(spec, |(_, spec)| spec)
        .split([';', '#'])
        .next()
        .unwrap_or_default();
    python_dependency(
        stack,
        &name.to_ascii_lowercase().replace('_', "-"),
        Some(spec.trim()),
        source,
    );
}

fn python_dependency(stack: &mut Stack, key: &str, version: Option<&str>, source: &str) {
    for (group, rules, version) in [
        (&mut stack.backend, PYTHON_BACKEND, version),
        (&mut stack.databases, PYTHON_DATABASES, None),
    ] {
        if let Some(&(_, name)) = rules.iter().find(|&&(candidate, _)| candidate == key) {
            add(group, name, version, source);
        }
    }
}

fn toml_version(value: &toml::Value) -> Option<&str> {
    value
        .as_str()
        .or_else(|| value.get("version").and_then(toml::Value::as_str))
}

fn add(group: &mut Vec<Technology>, name: &'static str, version: Option<&str>, source: &str) {
    let version = version
        .filter(|value| {
            let value = value.trim();
            let channel = matches!(
                value,
                "*" | "latest"
                    | "stable"
                    | "nightly"
                    | "beta"
                    | "next"
                    | "canary"
                    | "node"
                    | "system"
                    | "workspace:*"
                    | "workspace:^"
                    | "workspace:~"
            ) || value.strip_prefix("lts/").is_some_and(|name| {
                !name.is_empty()
                    && name
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'*')
            });
            value.len() <= 60
                && (channel
                    || (value.bytes().any(|byte| byte.is_ascii_digit())
                        && value.bytes().all(|byte| {
                            byte.is_ascii_alphanumeric() || b" .~+^*<>=!,|_-".contains(&byte)
                        })))
        })
        .map(|value| value.trim().to_owned());
    if group.len() < 32
        && !group
            .iter()
            .any(|entry| entry.name == name && entry.version == version && entry.source == source)
    {
        group.push(Technology {
            name,
            version,
            source: source.into(),
        });
    }
}

pub fn compose_images(text: &str) -> Vec<(String, Option<String>)> {
    let Ok(documents) = YamlLoader::load_from_str(text) else {
        return Vec::new();
    };
    documents
        .iter()
        .filter_map(|doc| doc["services"].as_hash())
        .flatten()
        .filter_map(|(key, service)| {
            Some((
                key.as_str()?.to_owned(),
                service["image"].as_str().map(str::to_owned),
            ))
        })
        .take(64)
        .collect()
}

pub fn database_image(image: &str) -> Option<(&'static str, Option<&str>)> {
    let image = image.split('@').next()?;
    let base = image.rsplit('/').next()?;
    let (name, tag) = base
        .split_once(':')
        .map_or((base, None), |(name, tag)| (name, Some(tag)));
    let name = match name {
        "postgres" | "postgresql" | "postgis" | "timescaledb" | "timescaledb-ha"
        | "supabase-postgres" => "PostgreSQL",
        "mysql" | "mysql-server" => "MySQL",
        "mariadb" => "MariaDB",
        "mongo" | "mongodb" | "mongodb-community-server" => "MongoDB",
        "redis" | "redis-stack" | "redis-stack-server" => "Redis",
        "valkey" => "Valkey",
        "mssql" | "sqlserver" | "azure-sql-edge" => "SQL Server",
        "server" if image.starts_with("mcr.microsoft.com/mssql/") => "SQL Server",
        "cockroach" | "cockroachdb" => "CockroachDB",
        "sqlite" => "SQLite",
        "clickhouse" | "clickhouse-server" => "ClickHouse",
        "cassandra" => "Cassandra",
        "dynamodb-local" => "DynamoDB Local",
        _ => return None,
    };
    Some((name, tag))
}
