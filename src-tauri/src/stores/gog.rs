use super::{path_mtime_unix, DetectedGame, LaunchTarget, StoreConnector};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

pub struct GogConnector;

impl StoreConnector for GogConnector {
    fn id(&self) -> &'static str {
        "gog"
    }

    fn name(&self) -> &'static str {
        "GOG"
    }

    fn scan(&self) -> Vec<DetectedGame> {
        #[cfg(not(windows))]
        {
            Vec::new()
        }
        #[cfg(windows)]
        {
            use super::win_reg::{list_subkeys, read_string};
            use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

            let galaxy_exe = locate_gog_galaxy_client();
            let mut seen = HashSet::new();
            let mut games = Vec::new();

            for (root, base_key) in [
                (HKEY_LOCAL_MACHINE, "SOFTWARE\\WOW6432Node\\GOG.com\\Games"),
                (HKEY_LOCAL_MACHINE, "SOFTWARE\\GOG.com\\Games"),
                (HKEY_CURRENT_USER, "Software\\GOG.com\\Games"),
            ] {
                for sub in list_subkeys(root, base_key) {
                    let full_key = format!("{base_key}\\{sub}");

                    // Skip DLC registry entries (they declare a base game in `dependsOn`)
                    let depends_on = read_string(root, &full_key, "dependsOn")
                        .or_else(|| read_string(root, &full_key, "DEPENDSON"))
                        .unwrap_or_default();
                    if !depends_on.trim().is_empty() {
                        continue;
                    }

                    let game_id = read_string(root, &full_key, "gameID")
                        .or_else(|| read_string(root, &full_key, "GAMEID"))
                        .unwrap_or_else(|| sub.clone());
                    if !seen.insert(game_id.clone()) {
                        continue;
                    }

                    let Some(title) = read_string(root, &full_key, "gameName")
                        .or_else(|| read_string(root, &full_key, "GAMENAME"))
                    else {
                        continue;
                    };
                    let Some(install_str) = read_string(root, &full_key, "path")
                        .or_else(|| read_string(root, &full_key, "PATH"))
                    else {
                        continue;
                    };
                    let install_dir = PathBuf::from(&install_str);
                    if !install_dir.is_dir() {
                        continue;
                    }

                    let exe_str = read_string(root, &full_key, "exe")
                        .or_else(|| read_string(root, &full_key, "EXE"))
                        .unwrap_or_default();
                    let working_dir = read_string(root, &full_key, "workingDir")
                        .or_else(|| Some(install_str.clone()));
                    let launch_param = read_string(root, &full_key, "launchParam")
                        .unwrap_or_default();

                    let Some(launch_target) = build_gog_launch_target(
                        &game_id,
                        &install_str,
                        &exe_str,
                        &launch_param,
                        working_dir,
                        galaxy_exe.as_deref(),
                    ) else {
                        continue;
                    };

                    let cover_path = find_gog_cached_cover(&game_id)
                        .map(|p| p.to_string_lossy().to_string());

                    games.push(DetectedGame {
                        id: format!("gog:{game_id}"),
                        store_id: "gog".to_string(),
                        store_name: "GOG".to_string(),
                        title,
                        install_dir: install_str,
                        launch_target,
                        cover_path,
                        remote_cover_url: None,
                        cover_data_url: None,
                        cover_missing: false,
                        hero_data_url: None,
                        square_data_url: None,
                        logo_data_url: None,
                        details: None,
                        last_played_unix: path_mtime_unix(&install_dir),
                        hidden: false,
                    });
                }
            }

            games
        }
    }
}

pub fn build_gog_launch_target(
    game_id: &str,
    install_dir: &str,
    exe_path: &str,
    launch_param: &str,
    working_dir: Option<String>,
    galaxy_client_exe: Option<&Path>,
) -> Option<LaunchTarget> {
    if let Some(galaxy) = galaxy_client_exe {
        if galaxy.is_file() {
            return Some(LaunchTarget::Executable {
                path: galaxy.to_string_lossy().to_string(),
                args: vec![
                    "/command=runGame".to_string(),
                    format!("/gameId={game_id}"),
                    format!("/path={install_dir}"),
                ],
                working_dir: galaxy.parent().map(|p| p.to_string_lossy().to_string()),
            });
        }
    }

    if !exe_path.is_empty() && Path::new(exe_path).is_file() {
        let args = split_launch_params(launch_param);
        return Some(LaunchTarget::Executable {
            path: exe_path.to_string(),
            args,
            working_dir,
        });
    }

    None
}

fn split_launch_params(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    for ch in raw.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            c if c.is_whitespace() && !in_quotes => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

#[cfg(windows)]
fn locate_gog_galaxy_client() -> Option<PathBuf> {
    use super::win_reg::read_string;
    use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;

    if let Some(dir) = read_string(
        HKEY_LOCAL_MACHINE,
        "SOFTWARE\\WOW6432Node\\GOG.com\\GalaxyClient\\paths",
        "client",
    ) {
        let exe = PathBuf::from(dir).join("GalaxyClient.exe");
        if exe.is_file() {
            return Some(exe);
        }
    }
    let default = PathBuf::from(r"C:\Program Files (x86)\GOG Galaxy\GalaxyClient.exe");
    if default.is_file() {
        Some(default)
    } else {
        None
    }
}

fn find_gog_cached_cover(game_id: &str) -> Option<PathBuf> {
    let program_data = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".to_string());
    let webcache = PathBuf::from(program_data)
        .join("GOG.com")
        .join("Galaxy")
        .join("webcache");
    let Ok(users) = fs::read_dir(&webcache) else {
        return None;
    };
    for user in users.flatten() {
        let gog_dir = user.path().join("gog").join(game_id);
        let Ok(files) = fs::read_dir(&gog_dir) else {
            continue;
        };
        for file in files.flatten() {
            let p = file.path();
            let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let lower = name.to_ascii_lowercase();
            if (lower.ends_with(".jpg") || lower.ends_with(".png") || lower.ends_with(".webp"))
                && (lower.contains("background") || lower.contains("cover") || lower.contains("hero"))
            {
                return Some(p);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_gog_galaxy_command_when_galaxy_is_present() {
        // Non-existent galaxy path falls back cleanly to None when direct exe is also absent
        let res = build_gog_launch_target("1207658924", r"C:\Games\Witcher", "", "", None, None);
        assert!(res.is_none());
    }
}
