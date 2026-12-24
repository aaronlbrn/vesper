//! Script added to the YouTube TV page before it loads (`youtube_tv.ts`): without it YouTube takes Chrome
//! for a small TV and stops at 720p. Chrome no longer loads extensions from its command line, so this goes
//! through its DevTools pipe: private to both processes, no port is opened. Chrome closes with Vesper.

use serde_json::{json, Value};
use std::io::{self, BufRead, BufReader, PipeReader, PipeWriter, Write};
use std::process::{Child, Command};

const SCRIPT: &str = include_str!("../generated/youtube_tv.js");

/// Starts the browser with the script in every page of `site`.
pub fn spawn(cmd: &mut Command, site: String) -> io::Result<Child> {
    let (their_reader, our_writer) = io::pipe()?;
    let (our_reader, their_writer) = io::pipe()?;
    cmd.arg("--remote-debugging-pipe").arg(format!(
        "--remote-debugging-io-pipes={},{}",
        inherit(&their_reader)?,
        inherit(&their_writer)?
    ));
    let child = cmd.spawn()?;
    // Our copies of its ends are closed here: the reading below stops when the browser does
    drop((their_reader, their_writer));
    std::thread::spawn(move || {
        let _ = drive(BufReader::new(our_reader), our_writer, &site);
    });
    Ok(child)
}

#[cfg(windows)]
fn inherit(end: &impl std::os::windows::io::AsRawHandle) -> io::Result<usize> {
    use windows::Win32::Foundation::{SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT};
    let handle = end.as_raw_handle();
    unsafe { SetHandleInformation(HANDLE(handle), HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT) }?;
    Ok(handle as usize)
}

#[cfg(not(windows))]
fn inherit<T>(_end: &T) -> io::Result<usize> {
    Err(io::ErrorKind::Unsupported.into())
}

fn drive(mut from: BufReader<PipeReader>, mut to: PipeWriter, site: &str) -> io::Result<()> {
    let mut id = 0;
    let mut send = |mut message: Value| {
        id += 1;
        message["id"] = id.into();
        to.write_all(format!("{message}\0").as_bytes())
    };
    send(json!({"method": "Target.setAutoAttach", "params": {
        "autoAttach": true, "waitForDebuggerOnStart": false, "flatten": true,
        "filter": [{"type": "page"}]
    }}))?;
    let mut line = Vec::new();
    loop {
        line.clear();
        if from.read_until(0, &mut line)? == 0 {
            return Ok(());
        }
        line.pop();
        let Ok(message) = serde_json::from_slice::<Value>(&line) else {
            continue;
        };
        for reply in answers(&message, site) {
            send(reply)?;
        }
    }
}

/// A page has just opened: the script is added, then the page starts again with it.
fn answers(message: &Value, site: &str) -> Vec<Value> {
    let params = &message["params"];
    if message["method"] != "Target.attachedToTarget" || params["targetInfo"]["type"] != "page" {
        return Vec::new();
    }
    let session = &params["sessionId"];
    vec![
        json!({"method": "Page.enable", "sessionId": session}),
        json!({"method": "Page.addScriptToEvaluateOnNewDocument", "sessionId": session, "params": {"source": SCRIPT}}),
        json!({"method": "Page.navigate", "sessionId": session, "params": {"url": site}}),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const TV: &str = "https://www.youtube.com/tv";

    #[test]
    fn a_new_page_gets_the_script_before_it_loads() {
        let opened = json!({"method": "Target.attachedToTarget", "params": {
            "sessionId": "S1", "targetInfo": {"type": "page", "url": TV}
        }});
        let sent = answers(&opened, TV);
        let methods: Vec<_> = sent.iter().map(|m| m["method"].as_str().unwrap()).collect();
        assert_eq!(
            methods,
            ["Page.enable", "Page.addScriptToEvaluateOnNewDocument", "Page.navigate"]
        );
        assert!(sent.iter().all(|m| m["sessionId"] == "S1"));
        assert!(sent[1]["params"]["source"].as_str().unwrap().contains("isTypeSupported"));
        assert_eq!(sent[2]["params"]["url"], TV);
    }

    #[test]
    fn nothing_is_sent_for_the_rest() {
        for message in [
            json!({"id": 1, "result": {}}),
            json!({"method": "Page.loadEventFired", "sessionId": "S1"}),
            json!({"method": "Target.attachedToTarget", "params": {
                "sessionId": "S2", "targetInfo": {"type": "service_worker"}
            }}),
        ] {
            assert!(answers(&message, TV).is_empty(), "{message}");
        }
    }

    /// Opens a hidden Chrome: `cargo test -- --ignored the_browser_starts_with_the_pipe`
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn the_browser_starts_with_the_pipe_and_stays_open() {
        let profile = std::env::temp_dir().join(format!("vesper-tv-page-{}", std::process::id()));
        let mut cmd = Command::new(r"C:\Program Files\Google\Chrome\Application\chrome.exe");
        cmd.args(["--headless=new", "--no-first-run", "about:blank"])
            .arg(format!("--user-data-dir={}", profile.display()));
        let mut child = spawn(&mut cmd, TV.to_string()).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(4));
        assert!(child.try_wait().unwrap().is_none());
        child.kill().unwrap();
        let _ = child.wait();
        let _ = std::fs::remove_dir_all(profile);
    }
}
