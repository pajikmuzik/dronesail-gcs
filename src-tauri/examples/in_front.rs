//! Checks on a real desktop that the app notices when its window is no longer
//! the one in front, because a motor test must stop then (ADR 0033). Opens two
//! windows for a few seconds and connects to nothing.
//!
//! ```sh
//! cargo run -p dronesail-gcs --example in_front
//! ```
#![allow(clippy::print_stdout)]

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread::sleep;
use std::time::{Duration, Instant};

use dronesail_gcs_lib::in_front::in_front;
use tauri::{AppHandle, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

/// A held motor test is renewed every 0.3 s, so the answer must be right by then.
const NOTICED_WITHIN: Duration = Duration::from_millis(1000);
const OPENED_WITHIN: Duration = Duration::from_secs(20);

fn open(app: &AppHandle, label: &str) -> tauri::Result<WebviewWindow> {
    WebviewWindowBuilder::new(
        app,
        label,
        WebviewUrl::External("about:blank".parse().expect("a fixed address")),
    )
    .title(label)
    .inner_size(600.0, 400.0)
    .focused(true)
    .build()
}

fn wait_until(what: &str, within: Duration, ok: impl Fn() -> bool) -> bool {
    let from = Instant::now();
    while from.elapsed() < within {
        if ok() {
            println!("ok      {what} after {} ms", from.elapsed().as_millis());
            return true;
        }
        sleep(Duration::from_millis(10));
    }
    println!("FAILED  {what}: not within {} ms", within.as_millis());
    false
}

/// What the page itself is told, for comparison only.
fn page_says_hidden(window: &WebviewWindow) -> String {
    let (tx, rx) = mpsc::channel();
    let asked = window.eval_with_callback("document.hidden", move |answer| {
        let _ = tx.send(answer);
    });
    match asked {
        Ok(()) => rx
            .recv_timeout(Duration::from_secs(2))
            .unwrap_or_else(|_| "no answer".into()),
        Err(err) => err.to_string(),
    }
}

fn check(app: &AppHandle) -> tauri::Result<bool> {
    let window = open(app, "first")?;
    let lost = Arc::new(AtomicU32::new(0));
    let counter = lost.clone();
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Focused(false)) {
            counter.fetch_add(1, Ordering::Relaxed);
        }
    });
    let events = || lost.load(Ordering::Relaxed);
    let mut ok = wait_until("opened: in front", OPENED_WITHIN, || in_front(&window));
    // As after a click: the page has the focus, not the window around it.
    window.as_ref().set_focus()?;
    sleep(Duration::from_secs(1));
    ok &= wait_until("the page has the focus: still in front", NOTICED_WITHIN, || {
        in_front(&window)
    });

    let before = events();
    window.minimize()?;
    ok &= wait_until("minimised: not in front", NOTICED_WITHIN, || !in_front(&window));
    sleep(Duration::from_secs(1));
    ok &= wait_until("minimised: stays so", NOTICED_WITHIN, || !in_front(&window));
    println!(
        "        focus-lost events: {}, the page says hidden: {}",
        events() - before,
        page_says_hidden(&window)
    );

    window.unminimize()?;
    window.set_focus()?;
    ok &= wait_until("back: in front", OPENED_WITHIN, || in_front(&window));
    window.as_ref().set_focus()?;
    sleep(Duration::from_secs(1));

    let before = events();
    let second = open(app, "second")?;
    ok &= wait_until("another window: in front", OPENED_WITHIN, || in_front(&second));
    ok &= wait_until("another window: the first is not", NOTICED_WITHIN, || {
        !in_front(&window)
    });
    sleep(Duration::from_secs(1));
    println!(
        "        focus-lost events: {}, the page says hidden: {}",
        events() - before,
        page_says_hidden(&window)
    );
    Ok(ok)
}

fn main() {
    let mut context = dronesail_gcs_lib::context();
    context.config_mut().app.windows.clear();
    let app = tauri::Builder::default()
        .setup(|app| {
            let app = app.handle().clone();
            std::thread::spawn(move || {
                let code = match check(&app) {
                    Ok(true) => 0,
                    Ok(false) => 1,
                    Err(err) => {
                        println!("FAILED  {err}");
                        1
                    }
                };
                println!("{}", if code == 0 { "PASSED" } else { "FAILED" });
                app.exit(code);
            });
            Ok(())
        })
        .build(context)
        .expect("the test app starts");
    // Not `run`'s own exit: the code must reach the caller.
    let code = app.run_return(|_, _| {});
    std::process::exit(code);
}
