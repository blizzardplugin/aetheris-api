//! Frontend offline sem confirmação interativa e sem sobrescrita de mundo.
use crate::{Catalog, CliError};
use aetheris_migration::{Format, Limits, Options};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    io::Read,
    path::PathBuf,
};
fn options(
    input: impl IntoIterator<Item = OsString>,
) -> Result<Option<(Options, bool, String)>, CliError> {
    let mut args = input.into_iter();
    if args.next().as_deref().and_then(|v| v.to_str()) != Some("world")
        || args.next().as_deref().and_then(|v| v.to_str()) != Some("migrate")
    {
        return Err(CliError::Arguments);
    }
    let (mut source, mut destination, mut format, mut identity_path) = (None, None, None, None);
    let (mut players, mut plugin_data) = (None, None);
    let (mut json, mut check) = (false, false);
    let mut language = "pt-BR".to_owned();
    let mut limits = Limits::default();
    let mut seen = BTreeSet::new();
    while let Some(arg) = args.next() {
        let name = arg.to_str().ok_or(CliError::Arguments)?;
        if name == "--help" || name == "-h" {
            return Ok(None);
        }
        if !seen.insert(name.to_owned()) || seen.len() > 12 {
            return Err(CliError::Arguments);
        }
        match name {
            "--json" => json = true,
            "--check" => check = true,
            "--source" => source = Some(PathBuf::from(args.next().ok_or(CliError::Arguments)?)),
            "--destination" => {
                destination = Some(PathBuf::from(args.next().ok_or(CliError::Arguments)?))
            }
            "--players" => players = Some(PathBuf::from(args.next().ok_or(CliError::Arguments)?)),
            "--plugins-data" => {
                plugin_data = Some(PathBuf::from(args.next().ok_or(CliError::Arguments)?))
            }
            "--identities" => {
                identity_path = Some(PathBuf::from(args.next().ok_or(CliError::Arguments)?))
            }
            "--format" => {
                format = Some(match args.next().as_deref().and_then(|v| v.to_str()) {
                    Some("aetheris") => Format::Aetheris,
                    Some("anvil") => Format::Anvil,
                    Some("leveldb") => Format::Leveldb,
                    _ => return Err(CliError::Arguments),
                });
            }
            "--language" => {
                language = args
                    .next()
                    .and_then(|v| v.into_string().ok())
                    .filter(|v| matches!(v.as_str(), "pt-BR" | "en-US"))
                    .ok_or(CliError::Arguments)?;
            }
            "--max-source-mb" | "--max-chunks" => {
                let n: u64 = args
                    .next()
                    .and_then(|v| v.into_string().ok())
                    .filter(|v| v.len() <= 10)
                    .ok_or(CliError::Arguments)?
                    .parse()
                    .map_err(|_| CliError::Arguments)?;
                if name == "--max-source-mb" {
                    limits.source_bytes = n.checked_mul(1024 * 1024).ok_or(CliError::Arguments)?;
                } else {
                    limits.chunks = n.try_into().map_err(|_| CliError::Arguments)?;
                }
            }
            _ => return Err(CliError::Arguments),
        }
    }
    let mut identities = BTreeMap::new();
    if let Some(path) = identity_path {
        let mut raw = Vec::new();
        std::fs::File::open(path)?
            .take(1024 * 1024 + 1)
            .read_to_end(&mut raw)?;
        if raw.len() > 1024 * 1024 {
            return Err(CliError::Size);
        }
        let map: BTreeMap<String, String> =
            serde_json::from_slice(&raw).map_err(|_| CliError::Arguments)?;
        for (name, key) in map {
            if key.len() != 34 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(CliError::Arguments);
            }
            let mut bytes = [0; 17];
            for (n, b) in bytes.iter_mut().enumerate() {
                *b = u8::from_str_radix(&key[n * 2..n * 2 + 2], 16)
                    .map_err(|_| CliError::Arguments)?;
            }
            identities.insert(name, bytes);
        }
    }
    let source = source
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or(CliError::Arguments)?;
    let destination = destination
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or(CliError::Arguments)?;
    Ok(Some((
        Options {
            source,
            destination,
            format: format.ok_or(CliError::Arguments)?,
            check_only: check,
            identities,
            players,
            plugin_data,
            limits,
        },
        json,
        language,
    )))
}
pub(super) fn run(input: impl IntoIterator<Item = OsString>) -> Result<u8, CliError> {
    let Some((options, json, language)) = options(input)? else {
        println!("{}", Catalog::new("pt-BR").get("migration_usage"));
        return Ok(0);
    };
    let report = aetheris_migration::migrate(&options)?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(|_| CliError::Output)?
        );
    } else {
        println!(
            "{}",
            Catalog::new(&language).get(if report.published {
                "migration_completed"
            } else {
                "migration_checked"
            })
        );
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(|_| CliError::Output)?
        );
    }
    Ok(0)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn args(s: &[&str]) -> Vec<OsString> {
        s.iter().map(OsString::from).collect()
    }
    #[test]
    fn explicit_formats_no_overwrite_flags_or_duplicate_arguments() {
        let good = [
            "world",
            "migrate",
            "--source",
            "source",
            "--destination",
            "dest",
            "--format",
            "anvil",
            "--check",
        ];
        assert!(options(args(&good)).unwrap().unwrap().0.check_only);
        for extra in ["--force", "--format", "--check"] {
            let mut a = args(&good);
            a.push(extra.into());
            assert!(options(a).is_err());
        }
        assert!(
            options(args(&["world", "migrate", "--help"]))
                .unwrap()
                .is_none()
        );
    }
}
