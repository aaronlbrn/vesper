use super::*;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "vesper_emu_test_{label}_{}_{}_{n}",
            std::process::id(),
            ts
        ));
        fs::create_dir_all(&path).expect("create temp test dir");
        Self { path }
    }

    fn write(&self, rel: &str, bytes: &[u8]) -> PathBuf {
        let full = self.path.join(rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).expect("create parent dirs");
        }
        fs::write(&full, bytes).expect("write test file");
        full
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn build_fake_pfs0(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut string_table = Vec::new();
    let mut name_offsets = Vec::new();
    for (name, _) in entries {
        name_offsets.push(string_table.len() as u32);
        string_table.extend_from_slice(name.as_bytes());
        string_table.push(0);
    }

    let mut out = Vec::new();
    out.extend_from_slice(b"PFS0");
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    out.extend_from_slice(&(string_table.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    let mut data_offset = 0u64;
    for (idx, (_, data)) in entries.iter().enumerate() {
        out.extend_from_slice(&data_offset.to_le_bytes());
        out.extend_from_slice(&(data.len() as u64).to_le_bytes());
        out.extend_from_slice(&name_offsets[idx].to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        data_offset += data.len() as u64;
    }
    out.extend_from_slice(&string_table);
    for (_, data) in entries {
        out.extend_from_slice(data);
    }
    out
}

fn build_fake_iso9660(system_id: &str, volume_id: &str) -> Vec<u8> {
    let mut buf = vec![0u8; 0x8080];
    buf[0x8000] = 0x01;
    buf[0x8001..0x8006].copy_from_slice(b"CD001");
    let sys_bytes = system_id.as_bytes();
    buf[0x8008..0x8008 + sys_bytes.len().min(32)]
        .copy_from_slice(&sys_bytes[..sys_bytes.len().min(32)]);
    let vol_bytes = volume_id.as_bytes();
    buf[0x8028..0x8028 + vol_bytes.len().min(32)]
        .copy_from_slice(&vol_bytes[..vol_bytes.len().min(32)]);
    buf
}

#[test]
fn systems_contains_all_expected_consoles() {
    let map: HashMap<&str, &str> = systems().iter().copied().collect();
    for id in [
        "ds",
        "3ds",
        "switch",
        "gamecube-wii",
        "wiiu",
        "gb-gbc-gba",
        "nes",
        "snes",
        "n64",
        "ps1",
        "ps2",
        "psp",
        "ps3",
    ] {
        assert!(map.contains_key(id), "missing system {id}");
    }
    assert_eq!(map["gamecube-wii"], "GameCube et Wii");
    assert_eq!(map["gb-gbc-gba"], "Game Boy");
}

#[test]
fn emulator_recognition_and_launch_arguments() {
    assert_eq!(
        emulator_for(r"A:\Emulateurs\Citra\citra-qt.exe")
            .unwrap()
            .name,
        "Citra"
    );
    assert!(emulator_for(r"A:\Emulateurs\Citra\citra-room.exe").is_none());
    assert!(emulator_for(r"D:\Jeux\dolphin\Dolphin-x64\DolphinTool.exe").is_none());
    assert_eq!(
        emulator_for(r"A:\Emulateurs\DeSmuME\DeSmuME_0.9.13_x64.exe")
            .unwrap()
            .systems,
        vec!["ds"]
    );
    assert_eq!(
        emulator_for(r"C:\Emu\duckstation-qt-x64-ReleaseLTCG.exe")
            .unwrap()
            .name,
        "DuckStation"
    );
    assert_eq!(
        emulator_for(r"C:\Emu\pcsx2-qtx64-avx2.exe").unwrap().name,
        "PCSX2"
    );

    assert_eq!(
        build_launch_args(r"C:\citra-qt.exe", r"D:\g.3ds"),
        vec!["-f", r"D:\g.3ds"]
    );
    assert_eq!(
        build_launch_args(r"C:\azahar.exe", r"D:\g.3ds"),
        vec!["-f", r"D:\g.3ds"]
    );
    assert_eq!(
        build_launch_args(r"C:\eden.exe", r"D:\g.nsp"),
        vec!["-f", "-g", r"D:\g.nsp"]
    );
    assert_eq!(
        build_launch_args(r"C:\yuzu.exe", r"D:\g.nsp"),
        vec!["-f", "-g", r"D:\g.nsp"]
    );
    assert_eq!(
        build_launch_args(r"C:\Ryujinx.exe", r"D:\g.nsp"),
        vec!["--fullscreen", r"D:\g.nsp"]
    );
    assert_eq!(
        build_launch_args(r"C:\Dolphin.exe", r"D:\g.iso"),
        vec![
            "-b",
            "-C",
            "Dolphin.Display.Fullscreen=True",
            "-e",
            r"D:\g.iso"
        ]
    );
    assert_eq!(
        build_launch_args(r"C:\DeSmuME_0.9.13_x64.exe", r"D:\g.nds"),
        vec!["--windowed-fullscreen", r"D:\g.nds"]
    );
    assert_eq!(
        emulator_for(r"A:\Emulateurs\Pokémon-Widescreen\pokemon-ds-wide\Pokemon Fulldex.exe")
            .unwrap()
            .name,
        "Pokémon FullDex"
    );
    assert_eq!(
        emulator_for(r"A:\Emulateurs\Pokémon-Widescreen\pokemon-ds-wide\Pokemon Fulldex.exe")
            .unwrap()
            .systems,
        vec!["ds", "gb-gbc-gba", "3ds"]
    );
    assert_eq!(
        build_launch_args(
            r"A:\Emulateurs\Pokémon-Widescreen\pokemon-ds-wide\Pokemon Fulldex.exe",
            r"D:\g.nds"
        ),
        vec!["--rom", r"D:\g.nds"]
    );

    assert_eq!(
        build_launch_args(r"C:\melonDS.exe", r"D:\g.nds"),
        vec!["-f", r"D:\g.nds"]
    );
    assert_eq!(
        build_launch_args(r"C:\mGBA.exe", r"D:\g.gba"),
        vec!["-f", r"D:\g.gba"]
    );
    assert_eq!(
        build_launch_args(r"C:\Cemu.exe", r"D:\g.wua"),
        vec!["-f", "-g", r"D:\g.wua"]
    );
    assert_eq!(
        build_launch_args(r"C:\duckstation-qt.exe", r"D:\g.cue"),
        vec!["-batch", "-fullscreen", "--", r"D:\g.cue"]
    );
    assert_eq!(
        build_launch_args(r"C:\pcsx2-qt.exe", r"D:\g.iso"),
        vec!["-batch", "-fullscreen", "--", r"D:\g.iso"]
    );
    assert_eq!(
        build_launch_args(r"C:\PPSSPPWindows64.exe", r"D:\g.cso"),
        vec!["--fullscreen", r"D:\g.cso"]
    );
    assert_eq!(
        build_launch_args(r"C:\rpcs3.exe", r"D:\EBOOT.BIN"),
        vec!["--no-gui", "--fullscreen", r"D:\EBOOT.BIN"]
    );
    assert_eq!(
        build_launch_args(r"C:\snes9x-x64.exe", r"D:\g.sfc"),
        vec!["-fullscreen", r"D:\g.sfc"]
    );
    assert_eq!(
        build_launch_args(r"C:\Project64.exe", r"D:\g.z64"),
        vec![r"D:\g.z64"]
    );
}

#[test]
fn find_emulators_prefers_gui_and_skips_room_and_cli() {
    let tmp = TempDir::new("emus");
    tmp.write(r"Emulateurs\Citra\citra-qt.exe", b"mz");
    tmp.write(r"Emulateurs\Citra\citra.exe", b"mz");
    tmp.write(r"Emulateurs\Citra\citra-room.exe", b"mz");
    tmp.write(r"Emulateurs\Eden\eden.exe", b"mz");
    tmp.write(r"Emulateurs\Eden\eden-cli.exe", b"mz");
    tmp.write(r"Emulateurs\Yuzu\yuzu.exe", b"mz");
    tmp.write(r"Emulateurs\Yuzu\yuzu-cmd.exe", b"mz");
    tmp.write(r"Emulateurs\Yuzu\yuzu-room.exe", b"mz");
    tmp.write(r"Emulateurs\Dolphin\Dolphin.exe", b"mz");
    tmp.write(r"Emulateurs\Dolphin\DolphinTool.exe", b"mz");
    tmp.write(r"Emulateurs\DeSmuME\DeSmuME_0.9.13_x64.exe", b"mz");
    tmp.write(r"Emulateurs\PPSSPP\PPSSPPWindows64.exe", b"mz");
    tmp.write(r"Emulateurs\PPSSPP\PPSSPPWindows.exe", b"mz");

    let found = find_emulators(std::slice::from_ref(&tmp.path));
    let names_and_files: Vec<(String, String)> = found
        .iter()
        .map(|e| {
            (
                e.name.clone(),
                Path::new(&e.path)
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .to_string(),
            )
        })
        .collect();

    assert_eq!(
        names_and_files,
        vec![
            ("Citra".to_string(), "citra-qt.exe".to_string()),
            ("DeSmuME".to_string(), "DeSmuME_0.9.13_x64.exe".to_string()),
            ("Dolphin".to_string(), "Dolphin.exe".to_string()),
            ("Eden".to_string(), "eden.exe".to_string()),
            ("PPSSPP".to_string(), "PPSSPPWindows64.exe".to_string()),
            ("Yuzu".to_string(), "yuzu.exe".to_string()),
        ]
    );
}

#[test]
fn clean_title_handles_real_naming_patterns() {
    assert_eq!(
        clean_title(Path::new(
            r"D:\Jeux\3DS\0451 - Pokemon Y (Europe) (En,Ja,Fr,De,Es,It,Ko)-decrypted.3ds"
        )),
        "Pokemon Y"
    );
    assert_eq!(
        clean_title(Path::new(
            r"D:\Jeux\3DS\3DS1773 - Pokemon Ultra Sun (Europe)(M8)-decrypted.3ds"
        )),
        "Pokemon Ultra Sun"
    );
    assert_eq!(
        clean_title(Path::new(
            r"D:\Jeux\Switch\Pokemon Legends Arceus[01001F5010DFA000][US][v0].nsp"
        )),
        "Pokemon Legends Arceus"
    );
    assert_eq!(
        clean_title(Path::new(
            r"D:\Jeux\3DS\Pokémon Saphir Alpha\250211_CTR_CARTDUMP_00.3ds"
        )),
        "Pokémon Saphir Alpha"
    );
    assert_eq!(
        clean_title(Path::new(
            r"D:\Jeux\3DS\Pokémon Rubis Oméga Randomize Nuzlocke\RubisOmega-randomized.cxi"
        )),
        "RubisOmega-randomized"
    );
    assert_eq!(
        clean_title(Path::new(
            r"D:\Jeux\3DS\Yo-Kai Watch 2\Yo-Kai Watch 2 - Fleshy Souls (Europe).3ds"
        )),
        "Yo-Kai Watch 2 - Fleshy Souls"
    );
    assert_eq!(
        clean_title(Path::new(
            r"D:\Jeux\Switch\Paper Mario\Paper Mario The Thousand-Year Door v0 (0100ECD018EBE000][v0].xci"
        )),
        "Paper Mario The Thousand-Year Door"
    );
    assert_eq!(
        clean_title(Path::new(
            r"D:\Jeux\DS\Carte SD 4\5279 - Michael Jackson The Experience.nds"
        )),
        "Michael Jackson The Experience"
    );
    assert_eq!(
        clean_title(Path::new(
            r"D:\Jeux\DS\Carte SD 3\Best of Card Games.............nds"
        )),
        "Best of Card Games"
    );
    assert_eq!(
        clean_title(Path::new(r"D:\Jeux\DS\Carte SD 4\[NDS]Metal_Slug_7].nds")),
        "Metal Slug 7"
    );
    assert_eq!(
        clean_title(Path::new(
            r"D:\Jeux\DS\Carte SD 4\100 Classic Games -EURO-MULTI-IND.nds"
        )),
        "100 Classic Games"
    );
}

#[test]
fn switch_filtering_pfs0_and_deduplication() {
    let tmp = TempDir::new("switch");
    let emu = tmp.write(r"Emu\eden.exe", b"mz");

    // Base + update + DLC via filename Title IDs.
    tmp.write(
        r"Switch\Smash\Super Smash Bros. Ultimate [01006A800016E000][v0].nsp",
        b"dummy",
    );
    tmp.write(
        r"Switch\Smash\Super Smash Bros. Ultimate [01006A800016E800][v1835008].nsp",
        b"dummy",
    );
    tmp.write(
        r"Switch\Smash\Super Smash Bros. Ultimate [DLC][01006A800016F001][v0].nsp",
        b"dummy",
    );

    // Missing title ID in filename: update identified via PFS0 `.tik`, base via `.cnmt.xml`.
    let update_pfs0 = build_fake_pfs0(&[
        ("0100abf008968800000000000000000a.tik", b"ticket"),
        ("abc.nca", b"nca"),
    ]);
    tmp.write(r"Switch\Sword\Pokemon_Sword_Update.nsp", &update_pfs0);
    tmp.write(
        r"Switch\Sword\Pokemon Sword[0100ABF008968000][US][v0].nsp",
        b"base",
    );

    let za_xml = b"<ContentMeta><Type>Application</Type><Id>0x0100f43008c44000</Id></ContentMeta>";
    let za_pfs0 = build_fake_pfs0(&[("meta.cnmt.xml", za_xml), ("prog.nca", b"data")]);
    tmp.write(r"Switch\ZA\Pokémon Legends Z-A.nsp", &za_pfs0);
    tmp.write(
        r"Switch\ZA\Pokmon Legends ZA [0100F43008C44800][v65536][Update].nsp",
        b"upd",
    );

    // Same Title ID present as both `.nsp` and `.xci` -> appears once.
    tmp.write(
        r"Switch\Shield\Pokémon Bouclier [01008DB008C2C000].xci",
        b"xci-full",
    );
    tmp.write(
        r"Switch\Shield\Pokémon Bouclier [01008DB008C2C000] (trimmed).xci",
        b"xci-trim",
    );
    tmp.write(
        r"Switch\Shield\Pokemon Shield [01008DB008C2C000].nsp",
        b"nsp-copy",
    );

    // Small homebrew NSP with 000 title ID stays.
    tmp.write(
        r"Switch\Pokemon Pokopia [0100289584648000][v0].nsp",
        b"tiny-hb",
    );

    // CFW system NSPs under atmosphere/contents are always ignored.
    tmp.write(r"Switch\atmosphere\hbl.nsp", b"hbl");
    tmp.write(r"Switch\atmosphere\contents\01000000\exefs.nsp", b"exefs");

    let mut emulators = BTreeMap::new();
    emulators.insert("switch".to_string(), emu.to_string_lossy().to_string());
    let settings = EmulationSettings {
        emulators,
        folders: vec![tmp.path.join("Switch").to_string_lossy().to_string()],
        ..Default::default()
    };

    let games = scan_games(&settings);
    let titles: Vec<&str> = games.iter().map(|g| g.title.as_str()).collect();
    assert_eq!(titles.len(), 5, "got titles: {titles:?}");
    assert!(titles.contains(&"Super Smash Bros. Ultimate"));
    assert!(titles.contains(&"Pokemon Sword"));
    assert!(titles.contains(&"Pokémon Legends Z-A"));
    assert!(titles.contains(&"Pokemon Pokopia"));
    // Shield deduplicated across 3 copies (preferred .nsp copy).
    let shield = games
        .iter()
        .find(|g| g.title.contains("Shield") || g.title.contains("Bouclier"))
        .unwrap();
    assert!(
        matches!(&shield.launch_target, LaunchTarget::Executable { args, .. } if args.last().unwrap().ends_with(".nsp"))
    );
}

#[test]
fn threeds_ignores_cia_and_keeps_modified_editions_distinct() {
    let tmp = TempDir::new("3ds");
    let emu = tmp.write(r"Emu\citra-qt.exe", b"mz");
    tmp.write(
        r"3DS\Rubis\3DS1129 - Pokemon Omega Ruby (Europe)-decrypted.3ds",
        b"rom",
    );
    tmp.write(r"3DS\RubisMod\RubisOmega-randomized.cxi", b"rom");
    tmp.write(r"3DS\RubisOrig\RubisOmega.3ds", b"rom");
    tmp.write(r"3DS\Installable\Game.cia", b"cia");
    tmp.write(r"3DS\O3DSUpdate\0004001000022000.cia", b"cia");
    tmp.write(r"3DS\Extracted\HeaderNCCH.bin", b"bin");

    let mut emulators = BTreeMap::new();
    emulators.insert("3ds".to_string(), emu.to_string_lossy().to_string());
    let settings = EmulationSettings {
        emulators,
        folders: vec![tmp.path.join("3DS").to_string_lossy().to_string()],
        ..Default::default()
    };

    let games = scan_games(&settings);
    let titles: Vec<&str> = games.iter().map(|g| g.title.as_str()).collect();
    assert_eq!(
        titles,
        vec!["Pokemon Omega Ruby", "RubisOmega", "RubisOmega-randomized"]
    );
    for g in &games {
        assert_eq!(g.store_id, "emu-3ds");
        assert_eq!(g.store_name, "Nintendo 3DS");
        assert!(g.id.starts_with("emu:3ds:"));
        assert!(g.cover_path.is_none());
        assert!(g.cover_data_url.is_none());
        assert!(g.hero_data_url.is_none());
        assert!(g.logo_data_url.is_none());
    }
}

#[test]
fn ambiguous_disc_formats_cue_bin_iso_cso_chd() {
    let tmp = TempDir::new("discs");
    let dolphin = tmp.write(r"Emu\Dolphin.exe", b"mz");
    let duck = tmp.write(r"Emu\duckstation-qt.exe", b"mz");
    let ppsspp = tmp.write(r"Emu\PPSSPPWindows64.exe", b"mz");
    let pcsx2 = tmp.write(r"Emu\pcsx2-qt.exe", b"mz");

    // GameCube ISO identified purely by magic word at 0x1C (even in neutral folder).
    let mut gc_iso = vec![0u8; 64];
    gc_iso[0x1C..0x20].copy_from_slice(&[0xC2, 0x33, 0x9F, 0x3D]);
    tmp.write(r"Mixed\Super Mario Sunshine.iso", &gc_iso);

    // Software Linux ISO must be ignored even inside a PS2 folder.
    let linux_iso = build_fake_iso9660("LINUX", "UBUNTU 24.04");
    tmp.write(r"PS2\ubuntu-24.04.iso", &linux_iso);

    // Unidentified ISO in a neutral folder must be ignored.
    tmp.write(r"Mixed\mystery.iso", b"not an iso");

    // `.cue` replaces its `.bin` tracks.
    let ps1_bin = build_fake_iso9660("PLAYSTATION", "CRASH");
    tmp.write(r"PS1\Crash Bandicoot (Track 1).bin", &ps1_bin);
    tmp.write(r"PS1\Crash Bandicoot (Track 2).bin", b"audio");
    tmp.write(
        r"PS1\Crash Bandicoot.cue",
        b"FILE \"Crash Bandicoot (Track 1).bin\" BINARY\n  TRACK 01 MODE2/2352\nFILE \"Crash Bandicoot (Track 2).bin\" BINARY\n",
    );

    // Valid PSP `.cso` vs DirectX shader `.cso`.
    let mut psp_cso = vec![0u8; 24];
    psp_cso[0..4].copy_from_slice(b"CISO");
    psp_cso[8..16].copy_from_slice(&10_000_000u64.to_le_bytes());
    psp_cso[16..20].copy_from_slice(&2048u32.to_le_bytes());
    tmp.write(r"Mixed\LittleBigPlanet.cso", &psp_cso);
    tmp.write(r"Mixed\pixel_shader.cso", b"DXBC\x00\x00\x00\x00shader");

    // Valid CHD in PS2 folder vs invalid CHD.
    tmp.write(r"PS2\Final Fantasy X.chd", b"MComprHD\x00\x00\x00\x05");
    tmp.write(r"PS2\broken.chd", b"NOTACHD!");

    let mut emulators = BTreeMap::new();
    emulators.insert(
        "gamecube-wii".to_string(),
        dolphin.to_string_lossy().to_string(),
    );
    emulators.insert("ps1".to_string(), duck.to_string_lossy().to_string());
    emulators.insert("ps2".to_string(), pcsx2.to_string_lossy().to_string());
    emulators.insert("psp".to_string(), ppsspp.to_string_lossy().to_string());

    let settings = EmulationSettings {
        emulators,
        folders: vec![
            tmp.path.join("Mixed").to_string_lossy().to_string(),
            tmp.path.join("PS1").to_string_lossy().to_string(),
            tmp.path.join("PS2").to_string_lossy().to_string(),
        ],
        ..Default::default()
    };

    let games = scan_games(&settings);
    let summary: Vec<(&str, &str)> = games
        .iter()
        .map(|g| (g.store_id.as_str(), g.title.as_str()))
        .collect();
    assert_eq!(
        summary,
        vec![
            ("emu-gamecube-wii", "Super Mario Sunshine"),
            ("emu-ps1", "Crash Bandicoot"),
            ("emu-ps2", "Final Fantasy X"),
            ("emu-psp", "LittleBigPlanet"),
        ]
    );
}

#[test]
fn find_game_folders_groups_under_useful_parents_and_demotes_modding() {
    let tmp = TempDir::new("folders");
    tmp.write(r"Jeux\3DS\GameA\a.3ds", b"rom");
    tmp.write(r"Jeux\3DS\GameB\b.3ds", b"rom");
    tmp.write(r"Jeux\Switch\Mario\Mario [0100152000022000][v0].nsp", b"rom");
    tmp.write(
        r"Jeux\Switch\Mario\Mario [0100152000022800][v65536].nsp",
        b"upd",
    );
    tmp.write(r"Jeux\Switch\Zelda\Zelda [0100F2C0115B6000][v0].nsp", b"rom");
    tmp.write(r"Jeux\DS\SD1\Mario Kart DS.nds", b"rom");
    tmp.write(r"Jeux\DS\SD2\Mario Kart DS.nds", b"rom");
    tmp.write(r"Jeux\DS\SD2\Tetris DS.nds", b"rom");
    tmp.write(r"Modding consoles\Backup R4\jeux\Mario Kart DS.nds", b"rom");
    tmp.write(r"Modding consoles\Backup R4\moonshl2\moonshl2.nds", b"sys");
    tmp.write(
        r"Modding consoles\Homebrew Switch\atmosphere\hbl.nsp",
        b"sys",
    );

    let folders = find_game_folders(std::slice::from_ref(&tmp.path));
    assert_eq!(folders.len(), 4, "got folders: {folders:?}");

    let top3: Vec<String> = folders[..3]
        .iter()
        .map(|f| {
            Path::new(&f.path)
                .strip_prefix(&tmp.path)
                .unwrap()
                .to_string_lossy()
                .to_string()
        })
        .collect();
    assert!(top3.contains(&r"Jeux\3DS".to_string()));
    assert!(top3.contains(&r"Jeux\DS".to_string()));
    assert!(top3.contains(&r"Jeux\Switch".to_string()));
    // Modding backup folder is ranked last, never first.
    assert!(folders[3].path.contains("Modding consoles"));
    assert!(!folders.iter().any(|f| f.path.contains("moonshl2")));
    assert!(!folders.iter().any(|f| f.path.contains("atmosphere")));

    let sw = folders
        .iter()
        .find(|f| f.path.ends_with(r"Jeux\Switch"))
        .unwrap();
    assert_eq!(sw.count, 2);
    assert_eq!(sw.systems, vec!["switch"]);

    let ds = folders
        .iter()
        .find(|f| f.path.ends_with(r"Jeux\DS"))
        .unwrap();
    assert_eq!(ds.count, 2);
}

#[test]
fn scan_games_skips_unconfigured_or_missing_emulators_and_hashes_stably() {
    let tmp = TempDir::new("stable");
    let emu = tmp.write(r"Emu\melonDS.exe", b"mz");
    let rom = tmp.write(r"DS\Mario Kart DS.nds", b"rom");
    tmp.write(r"DS2\Mario Kart DS (EU).nds", b"rom");
    tmp.write(r"3DS\Pokemon Y.3ds", b"rom");

    let mut emulators = BTreeMap::new();
    emulators.insert("ds".to_string(), emu.to_string_lossy().to_string());
    emulators.insert("3ds".to_string(), r"Z:\does_not_exist\citra-qt.exe".to_string());

    let settings = EmulationSettings {
        emulators,
        folders: vec![
            tmp.path.join("DS").to_string_lossy().to_string(),
            tmp.path.join("DS2").to_string_lossy().to_string(),
            tmp.path.join("3DS").to_string_lossy().to_string(),
        ],
        ..Default::default()
    };

    let games = scan_games(&settings);
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].title, "Mario Kart DS");
    assert_eq!(games[0].id, stable_game_id("ds", &rom));
    // Normalized path hash is stable across case and slash differences.
    let alt_path = PathBuf::from(rom.to_string_lossy().replace('\\', "/").to_uppercase());
    assert_eq!(stable_game_id("ds", &rom), stable_game_id("ds", &alt_path));
}

#[test]
fn consoles_without_a_choice_get_the_plain_copy() {
    let emu = |name: &str, path: &str, system: &str| FoundEmulator {
        name: name.to_string(),
        path: path.to_string(),
        systems: vec![system.to_string()],
    };
    let found = [
        emu("Citra", r"A:\Citra Artic Base\citra-qt.exe", "3ds"),
        emu("Citra", r"A:\Citra\citra-qt.exe", "3ds"),
        emu("Eden", r"A:\Emulateurs\Eden\eden.exe", "switch"),
        emu("Yuzu", r"A:\Yuzu\yuzu.exe", "switch"),
        emu("DeSmuME", r"A:\DeSmuME\DeSmuME.exe", "ds"),
    ];
    let mut settings = EmulationSettings::default();
    settings.emulators.insert("ds".to_string(), String::new());
    settings.choose_missing(&found);
    assert_eq!(settings.emulators["3ds"], r"A:\Citra\citra-qt.exe");
    assert_eq!(settings.emulators["switch"], r"A:\Emulateurs\Eden\eden.exe");
    assert_eq!(settings.emulators["ds"], "", "« Aucun » is a choice");
    assert_eq!(settings.emulators.len(), 3);
}

#[test]
fn settings_serde_defaults_and_round_trip() {
    let empty: EmulationSettings = serde_json::from_str("{}").unwrap();
    assert_eq!(empty, EmulationSettings::default());

    let mut s = EmulationSettings::default();
    s.emulators
        .insert("3ds".to_string(), r"A:\Emulateurs\Citra\citra-qt.exe".to_string());
    s.folders.push(r"D:\Jeux\3DS".to_string());
    let json = serde_json::to_string(&s).unwrap();
    let decoded: EmulationSettings = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, s);
}

#[test]
#[ignore = "reads real drives on this PC in read-only mode"]
fn real_pc_discovery_and_scan() {
    let drives = fixed_drives();
    println!("Fixed drives: {drives:?}");
    for d in &drives {
        assert!(
            !d.to_string_lossy().starts_with("Y:") && !d.to_string_lossy().starts_with("Z:"),
            "network drive leaked into fixed_drives: {d:?}"
        );
    }

    let t0 = std::time::Instant::now();
    let emus = find_emulators(&drives);
    println!(
        "find_emulators ({} found in {:.2}s):",
        emus.len(),
        t0.elapsed().as_secs_f64()
    );
    for e in &emus {
        println!("  {} | {:?} | {}", e.name, e.systems, e.path);
    }

    let t1 = std::time::Instant::now();
    let folders = find_game_folders(&drives);
    println!(
        "find_game_folders ({} found in {:.2}s):",
        folders.len(),
        t1.elapsed().as_secs_f64()
    );
    for f in &folders {
        println!("  {} | count={} | {:?}", f.path, f.count, f.systems);
    }

    // Configure detected emulators and the main D:\Jeux folders for a real scan check.
    let mut chosen = BTreeMap::new();
    for (sys, preferred_name) in [
        ("3ds", "Citra"),
        ("switch", "Eden"),
        ("ds", "DeSmuME"),
        ("gamecube-wii", "Dolphin"),
    ] {
        if let Some(e) = emus
            .iter()
            .find(|e| e.name == preferred_name && e.systems.iter().any(|s| s == sys))
        {
            chosen.insert(sys.to_string(), e.path.clone());
        }
    }

    let scan_folders: Vec<String> = [r"D:\Jeux\3DS", r"D:\Jeux\DS", r"D:\Jeux\Switch"]
        .into_iter()
        .filter(|p| Path::new(p).is_dir())
        .map(|p| p.to_string())
        .collect();

    let t2 = std::time::Instant::now();
    let games = scan_games(&EmulationSettings {
        emulators: chosen,
        folders: scan_folders,
        ..Default::default()
    });
    println!(
        "scan_games ({} total in {:.2}s):",
        games.len(),
        t2.elapsed().as_secs_f64()
    );
    let mut by_store: BTreeMap<String, usize> = BTreeMap::new();
    for g in &games {
        *by_store.entry(g.store_id.clone()).or_default() += 1;
        println!("  [{}] {} | {} | {:?}", g.store_id, g.title, g.id, g.launch_target);
    }
    println!("Counts per console: {by_store:?}");
}

#[test]
fn fulldex_roms_launch_with_sibling_fulldex_even_when_ds_emulator_is_desmume() {
    let tmp = TempDir::new("fulldex_launch");
    let desmume = tmp.write(r"Emulateurs\DeSmuME\DeSmuME_0.9.13_x64.exe", b"mz");
    let fulldex = tmp.write(
        r"Emulateurs\Pokémon-Widescreen\pokemon-ds-wide\Pokemon Fulldex.exe",
        b"mz",
    );
    let fulldex_rom = tmp.write(
        r"Emulateurs\Pokémon-Widescreen\pokemon-ds-wide\roms\Pokemon - Version Blanche 2 (France).nds",
        b"rom",
    );
    // Duplicate of the same Pokémon ROM in a generic DS folder + a non-Pokémon DS game.
    tmp.write(r"DS\Pokemon - Version Blanche 2 (France).nds", b"rom");
    let mario_rom = tmp.write(r"DS\Mario Kart DS.nds", b"rom");

    let mut emulators = BTreeMap::new();
    emulators.insert("ds".to_string(), desmume.to_string_lossy().to_string());

    let settings = EmulationSettings {
        emulators,
        folders: vec![
            tmp.path.join("DS").to_string_lossy().to_string(),
            tmp.path
                .join(r"Emulateurs\Pokémon-Widescreen\pokemon-ds-wide")
                .to_string_lossy()
                .to_string(),
        ],
        per_game: BTreeMap::new(),
    };

    let games = scan_games(&settings);
    assert_eq!(games.len(), 2);

    let pokemon = games
        .iter()
        .find(|g| g.title.contains("Blanche 2"))
        .expect("Pokemon game found");
    assert_eq!(
        pokemon.launch_target,
        LaunchTarget::Executable {
            path: fulldex.to_string_lossy().to_string(),
            args: vec![
                "--rom".to_string(),
                fulldex_rom.to_string_lossy().to_string(),
            ],
            working_dir: Some(fulldex.parent().unwrap().to_string_lossy().to_string()),
        }
    );

    let mario = games
        .iter()
        .find(|g| g.title == "Mario Kart DS")
        .expect("Mario Kart DS found");
    assert_eq!(
        mario.launch_target,
        LaunchTarget::Executable {
            path: desmume.to_string_lossy().to_string(),
            args: vec![
                "--windowed-fullscreen".to_string(),
                mario_rom.to_string_lossy().to_string(),
            ],
            working_dir: Some(desmume.parent().unwrap().to_string_lossy().to_string()),
        }
    );

    // Explicit per_game override still takes precedence over sibling FullDex.
    let mut overridden = settings.clone();
    overridden
        .per_game
        .insert(pokemon.id.clone(), desmume.to_string_lossy().to_string());
    let games_overridden = scan_games(&overridden);
    let pokemon_overridden = games_overridden
        .iter()
        .find(|g| g.id == pokemon.id)
        .expect("overridden Pokemon game found");
    assert!(matches!(
        &pokemon_overridden.launch_target,
        LaunchTarget::Executable { path, .. } if path == &desmume.to_string_lossy()
    ));

    // FullDex ROMs still work even if no global DS emulator is configured.
    let no_global_ds = EmulationSettings {
        emulators: BTreeMap::new(),
        folders: vec![tmp
            .path
            .join(r"Emulateurs\Pokémon-Widescreen\pokemon-ds-wide")
            .to_string_lossy()
            .to_string()],
        per_game: BTreeMap::new(),
    };
    let games_no_ds = scan_games(&no_global_ds);
    assert_eq!(games_no_ds.len(), 1);
    assert!(matches!(
        &games_no_ds[0].launch_target,
        LaunchTarget::Executable { path, args, .. }
            if path == &fulldex.to_string_lossy()
                && args == &vec!["--rom".to_string(), fulldex_rom.to_string_lossy().to_string()]
    ));
}
