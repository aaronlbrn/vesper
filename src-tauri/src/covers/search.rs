//! Finds the right pictures of a game on each site.

use super::*;

/// Returns what changed for this game, if anything.
pub(super) fn refresh_game_with(
    store: &CoverStore,
    backend: &dyn ArtBackend,
    sgdb_key: Option<&str>,
    game: &DetectedGame,
    force: bool,
) -> Option<CoverReadyEvent> {
    let record = store.get_record(&game.id);
    let now = now_secs();
    let asked = game.search_title();
    // Nothing was found under another name: this one deserves its own search
    let never_asked =
        record.asked != asked && record.versions.is_empty() && record.details.is_none();
    if !force && !never_asked && now.saturating_sub(record.checked_at) < REFRESH_AFTER_SECS {
        // An earlier version found no cover, and left it at that
        let event = (!record.icon_tried && record.asked == asked).then(|| stand_in_with(store, backend, game));
        return event.flatten();
    }

    fs::create_dir_all(&store.cache_dir).ok()?;
    let mut official = backend.fetch_official(game);
    let mut event = CoverReadyEvent {
        game_id: game.id.clone(),
        ..Default::default()
    };
    let mut versions = Vec::new();
    let mut sgdb_id: Option<HttpFetch<Option<u64>>> = None;
    let mut rate_limited = false;
    let own_cover = game.store_id == "manual"
        && game
            .cover_path
            .as_deref()
            .is_some_and(|p| Path::new(p).is_file());

    for kind in ArtKind::ALL {
        if record.is_pinned(kind) || (kind == ArtKind::Poster && own_cover) {
            continue;
        }
        let saved = store.cached_art_file(&game.id, kind).is_some();
        // With a shop out of reach, the other one must not replace a picture for a few hours
        if saved && official.incomplete {
            continue;
        }
        let mut wanted = match kind {
            ArtKind::Poster => official.poster.take(),
            ArtKind::Hero => official.hero.take(),
            ArtKind::Logo => official.logo.take(),
            ArtKind::Square | ArtKind::Tile => None,
        };
        if let Some(key) = sgdb_key {
            let version = record.versions.get(kind.name());
            let saved_from_sgdb = saved && version.is_some_and(|v| v.contains("steamgriddb.com"));
            // Logos come from SteamGridDB first; for the others it only fills the gaps
            if kind == ArtKind::Logo && saved_from_sgdb {
                continue;
            }
            if kind == ArtKind::Logo || (!saved && wanted.is_none()) {
                let resolved =
                    sgdb_id.get_or_insert_with(|| backend.resolve_sgdb_game_id(key, game));
                match resolved {
                    HttpFetch::Ok(Some(id)) => match backend.find_sgdb_image(key, *id, kind) {
                        HttpFetch::Ok(Some(found)) => wanted = Some(found),
                        HttpFetch::RateLimited => rate_limited = true,
                        HttpFetch::Ok(None) | HttpFetch::NotFoundOrError => {}
                    },
                    HttpFetch::RateLimited => rate_limited = true,
                    HttpFetch::Ok(None) | HttpFetch::NotFoundOrError => {}
                }
            }
        }
        let Some(image) = wanted else { continue };
        if saved && record.versions.get(kind.name()) == Some(&image.version) {
            continue;
        }
        // The user may have chosen a picture meanwhile
        if store.get_record(&game.id).is_pinned(kind) {
            continue;
        }
        match backend.download_image(&image.url) {
            HttpFetch::Ok(downloaded) => {
                if let Some((file, file_changed)) = save_downloaded_image(
                    store,
                    &kind.stem(&game.id),
                    downloaded.ext,
                    &downloaded.bytes,
                ) {
                    if let Some(data_url) = game_art_url(&file, kind) {
                        if file_changed
                            || current_game_art_url(game, kind) != Some(data_url.as_str())
                        {
                            event.set(kind, data_url);
                        }
                        versions.push((kind, image.version));
                    }
                }
            }
            HttpFetch::RateLimited => rate_limited = true,
            HttpFetch::NotFoundOrError => {}
        }
    }

    // Nothing vertical anywhere: a wide store picture is better than an empty card
    if event.cover_data_url.is_none() && (game.cover_data_url.is_none() || game.cover_missing) {
        for url in build_fallback_cover_urls(game) {
            match backend.download_image(&url) {
                HttpFetch::Ok(downloaded) => {
                    if let Some((file, _)) = save_downloaded_image(
                        store,
                        &sanitize_id(&game.id),
                        downloaded.ext,
                        &downloaded.bytes,
                    ) {
                        if let Some(data_url) = game_art_url(&file, ArtKind::Poster) {
                            event.cover_data_url = Some(data_url);
                            break;
                        }
                    }
                }
                HttpFetch::RateLimited => {
                    rate_limited = true;
                    break;
                }
                HttpFetch::NotFoundOrError => {}
            }
        }
    }

    // An incomplete answer must not erase what a previous one gave
    let details = match (official.details, record.details) {
        (Some(_), Some(known)) if official.incomplete => Some(known),
        (found, known) => found.or(known),
    };
    if details != game.details {
        event.details = details.clone();
    }

    let complete = !official.incomplete && !rate_limited;
    store.update_record(&game.id, false, false, |record| {
        record.details = details;
        for (kind, version) in versions {
            if !record.is_pinned(kind) {
                record.versions.insert(kind.name().to_string(), version);
            }
        }
        if complete {
            record.checked_at = now;
            record.asked = asked.to_string();
        }
    });

    if complete && event.cover_data_url.is_none() {
        if let Some(icon) = stand_in_with(store, backend, game) {
            event.cover_data_url = icon.cover_data_url;
            event.cover_missing = icon.cover_missing;
        }
    }

    let changed = event.cover_data_url.is_some()
        || event.cover_missing
        || event.hero_data_url.is_some()
        || event.logo_data_url.is_some()
        || event.details.is_some();
    changed.then_some(event)
}

/// Nothing found anywhere: the icon of the game stands in for its cover. `None` when nothing changes on screen.
fn stand_in_with(store: &CoverStore, backend: &dyn ArtBackend, game: &DetectedGame) -> Option<CoverReadyEvent> {
    // The user may also have chosen a picture meanwhile
    let has_cover = || {
        (game.cover_data_url.is_some() && !game.cover_missing)
            || store.cached_art_file(&game.id, ArtKind::Poster).is_some()
    };
    if has_cover() {
        return None;
    }
    let icon = backend
        .draw_icon(game)
        .and_then(|bytes| save_downloaded_image(store, &icon_stem(&game.id), "jpg", &bytes))
        .and_then(|(file, _)| game_art_url(&file, ArtKind::Poster));
    store.update_record(&game.id, false, false, |record| record.icon_tried = true);
    let same = game.cover_missing && (icon.is_none() || icon == game.cover_data_url);
    if same || has_cover() {
        return None;
    }
    Some(CoverReadyEvent { game_id: game.id.clone(), cover_data_url: icon, cover_missing: true, ..Default::default() })
}

/// Looks for the square cover of a game that has none. Shops do not have them: only SteamGridDB does.
pub(super) fn refresh_square_with(
    store: &CoverStore,
    backend: &dyn ArtBackend,
    key: &str,
    game: &DetectedGame,
    force: bool,
) -> Option<CoverReadyEvent> {
    let kind = ArtKind::Square;
    let record = store.get_record(&game.id);
    let known = record.versions.contains_key(kind.name()) && store.cached_art_file(&game.id, kind).is_some();
    let asked_lately = now_secs().saturating_sub(record.no_square_at) < SQUARE_AGAIN_AFTER_SECS;
    if record.is_pinned(kind) || known || (asked_lately && !force) {
        return None;
    }
    let found = match backend.resolve_sgdb_game_id(key, game) {
        HttpFetch::Ok(Some(id)) => backend.find_sgdb_image(key, id, kind),
        HttpFetch::Ok(None) => HttpFetch::Ok(None),
        HttpFetch::RateLimited | HttpFetch::NotFoundOrError => return None,
    };
    let image = match found {
        HttpFetch::Ok(Some(image)) => image,
        HttpFetch::Ok(None) => {
            store.update_record(&game.id, false, false, |record| record.no_square_at = now_secs());
            return None;
        }
        HttpFetch::RateLimited | HttpFetch::NotFoundOrError => return None,
    };
    let HttpFetch::Ok(downloaded) = backend.download_image(&image.url) else { return None };
    // The user may have chosen one meanwhile
    if store.get_record(&game.id).is_pinned(kind) {
        return None;
    }
    fs::create_dir_all(&store.cache_dir).ok()?;
    let (file, _) = save_downloaded_image(store, &kind.stem(&game.id), downloaded.ext, &downloaded.bytes)?;
    let url = game_art_url(&file, kind)?;
    store.update_record(&game.id, false, false, |record| {
        record.versions.insert(kind.name().to_string(), image.version);
    });
    let mut event = CoverReadyEvent { game_id: game.id.clone(), ..Default::default() };
    event.set(kind, url);
    Some(event)
}

pub(super) fn find_sgdb_image_with(
    agent: &ureq::Agent,
    rate_limiter: &RateLimiter,
    key: &str,
    sgdb_id: u64,
    kind: ArtKind,
) -> HttpFetch<Option<RemoteImage>> {
    let query = match kind {
        ArtKind::Poster => format!("grids/game/{sgdb_id}?{POSTER_QUERY}"),
        ArtKind::Hero => format!("heroes/game/{sgdb_id}?types=static"),
        // Black logos would be unreadable on the dark interface
        ArtKind::Logo => format!("logos/game/{sgdb_id}?types=static&styles=official,white"),
        // Without the title of the game on it, a square cover would not say which one it is
        ArtKind::Square => format!("grids/game/{sgdb_id}?{SQUARE_QUERY}&styles=alternate,blurred,white_logo,material"),
        ArtKind::Tile => return HttpFetch::Ok(None),
    };
    let found = match fetch_sgdb_media_with(
        agent,
        rate_limiter,
        key,
        &format!("{SGDB_API_BASE}/{query}"),
    ) {
        HttpFetch::Ok(list) => list,
        HttpFetch::RateLimited => return HttpFetch::RateLimited,
        HttpFetch::NotFoundOrError => return HttpFetch::Ok(None),
    };
    let Some(best) = found
        .iter()
        .find(|m| kind != ArtKind::Logo || (500..=2600).contains(&m.width))
        .or_else(|| found.first())
    else {
        return HttpFetch::Ok(None);
    };
    HttpFetch::Ok(Some(RemoteImage {
        url: best.url.clone(),
        version: best.url.clone(),
    }))
}

pub(super) fn resolve_sgdb_game_id_with(
    agent: &ureq::Agent,
    rate_limiter: &RateLimiter,
    api_key: &str,
    game: &DetectedGame,
) -> HttpFetch<Option<u64>> {
    resolve_sgdb_game_id_at(SGDB_API_BASE, agent, rate_limiter, api_key, game)
}

pub(super) fn resolve_sgdb_game_id_at(
    base: &str,
    agent: &ureq::Agent,
    rate_limiter: &RateLimiter,
    api_key: &str,
    game: &DetectedGame,
) -> HttpFetch<Option<u64>> {
    let auth = format!("Bearer {api_key}");

    if let Some(appid) = crate::stores::steam_appid(&game.id) {
        let url = format!("{base}/games/steam/{appid}");
        match get_string_with_retry(agent, &url, Some(&auth), rate_limiter) {
            HttpFetch::Ok(body) => {
                if let Ok(parsed) = serde_json::from_str::<SgdbSingleGameResp>(&body) {
                    if parsed.success {
                        if let Some(d) = parsed.data {
                            return HttpFetch::Ok(Some(d.id));
                        }
                    }
                }
            }
            HttpFetch::RateLimited => return HttpFetch::RateLimited,
            HttpFetch::NotFoundOrError => {}
        }
    }

    let emulated = crate::emulation::is_emulated(&game.store_id);
    let clean = if emulated {
        title_words(game.search_title()).join(" ")
    } else {
        humanize_compact_title(game.search_title())
    };
    let url = format!("{base}/search/autocomplete/{}", url_encode(&clean));
    let body = match get_string_with_retry(agent, &url, Some(&auth), rate_limiter) {
        HttpFetch::Ok(b) => b,
        HttpFetch::RateLimited => return HttpFetch::RateLimited,
        HttpFetch::NotFoundOrError => return HttpFetch::Ok(None),
    };
    let Ok(parsed) = serde_json::from_str::<SgdbSearchResp>(&body) else {
        return HttpFetch::Ok(None);
    };
    if !parsed.success || parsed.data.is_empty() {
        return HttpFetch::Ok(None);
    }

    let target = normalize_alnum(&clean);
    if let Some(exact) = parsed
        .data
        .iter()
        .find(|item| normalize_alnum(&item.name) == target)
    {
        return HttpFetch::Ok(Some(exact.id));
    }
    if emulated {
        return HttpFetch::Ok(closest_emulated(&clean, &parsed.data));
    }
    // Closest name, but never another episode: FC 24 is not FC 27
    HttpFetch::Ok(
        parsed
            .data
            .iter()
            .find(|item| numbers_in(&item.name) == numbers_in(&clean))
            .map(|item| item.id),
    )
}

/// Names of files are free: a game missing a word of the title would be another one
/// ("Pokémon Pinball" for "Pokémon Bouclier"), and no picture is better than a wrong one.
pub(super) fn closest_emulated(title: &str, found: &[SgdbGameObj]) -> Option<u64> {
    let wanted = title_words(title);
    found
        .iter()
        .map(|item| (title_words(&item.name), item))
        .filter(|(words, item)| {
            numbers_in(&item.name) == numbers_in(title) && wanted.iter().all(|w| words.contains(w))
        })
        .min_by_key(|(words, _)| words.len())
        .map(|(_, item)| item.id)
}

/// Words of a title without accents, with the French names of the Pokémon games in English.
pub(crate) fn title_words(title: &str) -> Vec<String> {
    let plain: String = title
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' | 'ō' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    let mut plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let is_pokemon = plain.contains("pokemon");
    if is_pokemon {
        for (french, english) in [
            ("or heartgold", "heartgold"),
            ("or heart gold", "heartgold"),
            ("argent soulsilver", "soulsilver"),
            ("argent soul silver", "soulsilver"),
            ("rouge feu", "firered"),
            ("vert feuille", "leafgreen"),
            ("diamant etincelant", "brilliant diamond"),
            ("perle scintillante", "shining pearl"),
            ("legendes pokemon", "pokemon legends"),
        ] {
            plain = plain.replace(french, english);
        }
    }
    plain
        .split(' ')
        .filter(|w| !matches!(*w, "" | "version" | "the" | "and" | "et"))
        .map(|w| if is_pokemon { pokemon_word(w) } else { w }.to_string())
        .collect()
}

pub(super) fn pokemon_word(french: &str) -> &str {
    match french {
        "noire" => "black",
        "blanche" => "white",
        "or" => "gold",
        "diamant" => "diamond",
        "perle" => "pearl",
        "platine" => "platinum",
        "bouclier" => "shield",
        "epee" => "sword",
        "ecarlate" => "scarlet",
        "soleil" => "sun",
        "lune" => "moon",
        "rubis" => "ruby",
        "saphir" => "sapphire",
        "emeraude" => "emerald",
        "rouge" => "red",
        "bleu" | "bleue" => "blue",
        "jaune" => "yellow",
        "argent" => "silver",
        "cristal" => "crystal",
        "legendes" => "legends",
        other => other,
    }
}

pub(super) fn numbers_in(title: &str) -> Vec<&str> {
    title
        .split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .collect()
}

pub(super) fn fetch_sgdb_media_with(
    agent: &ureq::Agent,
    rate_limiter: &RateLimiter,
    api_key: &str,
    url: &str,
) -> HttpFetch<Vec<SgdbArtworkChoice>> {
    let auth = format!("Bearer {api_key}");
    let body = match get_string_with_retry(agent, url, Some(&auth), rate_limiter) {
        HttpFetch::Ok(b) => b,
        HttpFetch::RateLimited => return HttpFetch::RateLimited,
        HttpFetch::NotFoundOrError => return HttpFetch::Ok(Vec::new()),
    };
    let Ok(parsed) = serde_json::from_str::<SgdbMediaListResp>(&body) else {
        return HttpFetch::Ok(Vec::new());
    };
    if !parsed.success {
        return HttpFetch::Ok(Vec::new());
    }
    HttpFetch::Ok(
        parsed
            .data
            .into_iter()
            .filter(|m| m.url.starts_with("https://"))
            .take(12)
            .map(|m| SgdbArtworkChoice {
                thumb: if m.thumb.starts_with("https://") {
                    m.thumb
                } else {
                    m.url.clone()
                },
                url: m.url,
                width: m.width,
                height: m.height,
            })
            .collect(),
    )
}

pub(super) fn build_fallback_cover_urls(game: &DetectedGame) -> Vec<String> {
    let mut urls = Vec::new();

    if let Some(ref direct) = game.remote_cover_url {
        if direct.contains("epicgames.com") && !direct.contains('?') {
            urls.push(format!("{direct}?h=720&resize=1&w=1280"));
        }
        urls.push(direct.clone());
    }

    if let Some(appid) = crate::stores::steam_appid(&game.id) {
        urls.push(format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_hero.jpg"
        ));
        urls.push(format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/capsule_616x353.jpg"
        ));
        urls.push(format!(
            "https://cdn.akamai.steamstatic.com/steam/apps/{appid}/header.jpg"
        ));
    }

    urls
}

/// `Err` when Steam could not be reached. Exact titles only: "Minecraft" is not "Minecraft Dungeons".
pub(crate) fn lookup_steam_appid_by_title(
    agent: &ureq::Agent,
    title: &str,
) -> Result<Option<u64>, ()> {
    let clean = humanize_compact_title(title);
    let encoded = url_encode(&clean);
    let url =
        format!("https://store.steampowered.com/api/storesearch/?term={encoded}&l=english&cc=US");

    let parsed: SteamStoreSearchResponse =
        serde_json::from_str(&get_text(agent, &url)?).map_err(|_| ())?;

    let wanted = normalize_alnum(&clean);
    Ok(parsed
        .items
        .iter()
        .find(|item| !wanted.is_empty() && normalize_alnum(&item.name) == wanted)
        .map(|item| item.id))
}

pub(crate) fn normalize_alnum(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

pub(crate) fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.' {
            out.push(b as char);
        } else if b == b' ' {
            out.push_str("%20");
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub(super) fn fetch_image_bytes(
    agent: &ureq::Agent,
    rate_limiter: &RateLimiter,
    url: &str,
) -> HttpFetch<DownloadedImage> {
    let mut resp = match get_response_with_retry(agent, url, None, rate_limiter) {
        HttpFetch::Ok(resp) => resp,
        HttpFetch::NotFoundOrError => return HttpFetch::NotFoundOrError,
        HttpFetch::RateLimited => return HttpFetch::RateLimited,
    };
    let content_type = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("image/jpeg")
        .to_ascii_lowercase();

    if !content_type.starts_with("image/") {
        return HttpFetch::NotFoundOrError;
    }

    let ext = if content_type.contains("png") {
        "png"
    } else if content_type.contains("webp") {
        "webp"
    } else {
        "jpg"
    };

    let mut bytes = Vec::new();
    if resp
        .body_mut()
        .as_reader()
        .take(MAX_DOWNLOAD_BYTES + 1)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return HttpFetch::NotFoundOrError;
    }

    // Too big means cut short: an unreadable file must not replace a good one
    if bytes.len() < 1024 || bytes.len() as u64 > MAX_DOWNLOAD_BYTES {
        return HttpFetch::NotFoundOrError;
    }

    HttpFetch::Ok(DownloadedImage { ext, bytes })
}

pub(super) fn save_downloaded_image(
    store: &CoverStore,
    stem: &str,
    ext: &str,
    bytes: &[u8],
) -> Option<(PathBuf, bool)> {
    fs::create_dir_all(&store.cache_dir).ok()?;
    let dest = store.cache_dir.join(format!("{stem}.{ext}"));

    let same_bytes = fs::metadata(&dest)
        .ok()
        .is_some_and(|m| m.is_file() && m.len() == bytes.len() as u64)
        && fs::read(&dest)
            .ok()
            .is_some_and(|existing| existing == bytes);

    let mut removed_other = false;
    if !same_bytes {
        let partial = store.cache_dir.join(format!("{stem}.part"));
        fs::write(&partial, bytes).ok()?;
        if fs::rename(&partial, &dest).is_err() {
            let _ = fs::remove_file(&partial);
            return None;
        }
    }
    for other in ART_EXTENSIONS {
        if other != ext {
            let old = store.cache_dir.join(format!("{stem}.{other}"));
            if fs::remove_file(&old).is_ok() {
                removed_other = true;
            }
        }
    }
    store.record_cached_file(stem, ext);
    Some((dest, !same_bytes || removed_other))
}
