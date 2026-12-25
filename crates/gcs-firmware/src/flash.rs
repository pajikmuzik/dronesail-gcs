//! Finds a board on the serial ports and drives [`Machine`] with it.
//!
//! Whatever ends a flash before the erase (a test run, a cancel, a firmware
//! for another board) sends the board back to the firmware it had: a
//! bootloader that was entered on request, or was spoken to, waits for ever.

use std::collections::HashSet;
use std::future::Future;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use gcs_proto::transport::{USB_FC_BAUD, list_serial_ports};
use gcs_types::{FlashBoard, FlashError, FlashStage, FlashStatus, SerialPortHint, SerialPortInfo};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::watch;
use tokio::task::block_in_place;
use tokio::time::{Instant, sleep, timeout, timeout_at};
use tokio_serial::{SerialPortBuilderExt, SerialStream};

use crate::apj::Apj;
use crate::bootloader::{BOOT, EOC, Identity, Machine, Output};
use crate::skip_empty::SkipEmpty;

/// Between two looks at the serial ports. A bootloader waits 5 s after
/// power-up (`HAL_BOOTLOADER_TIMEOUT`), on some boards only 1 s.
const POLL_INTERVAL: Duration = Duration::from_millis(200);
/// For a board that is in its bootloader already.
const PRESENT_TIMEOUT: Duration = Duration::from_secs(3);
/// For a board that was told to restart: it leaves the bus and comes back.
const REBOOT_TIMEOUT: Duration = Duration::from_secs(15);
/// For the pilot to unplug the board and plug it in again.
const REPLUG_TIMEOUT: Duration = Duration::from_secs(180);
/// Telemetry that a running firmware left in the port is thrown away first.
const DRAIN_TIME: Duration = Duration::from_millis(50);
/// How often a bootloader that answered is asked what it is.
const IDENTIFY_ATTEMPTS: u32 = 2;
/// A board that takes no bytes for this long is gone.
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

/// The computer's serial ports; replaced in tests.
pub trait Ports: Send {
    type Stream: AsyncRead + AsyncWrite + Unpin + Send;
    fn list(&mut self) -> io::Result<Vec<SerialPortInfo>>;
    /// The error is the system's own words.
    fn open(&mut self, name: &str) -> Result<Self::Stream, String>;
}

/// The real ones. The system can take its time to list or open them, so they
/// need tokio's multi-threaded runtime.
#[derive(Debug, Default)]
pub struct SerialPorts;

impl Ports for SerialPorts {
    type Stream = SkipEmpty<SerialStream>;
    fn list(&mut self) -> io::Result<Vec<SerialPortInfo>> {
        block_in_place(list_serial_ports)
    }
    fn open(&mut self, name: &str) -> Result<Self::Stream, String> {
        // USB ignores the baud rate; the bootloader's UARTs run at this one.
        block_in_place(|| tokio_serial::new(name, USB_FC_BAUD).open_native_async())
            .map(|stream| SkipEmpty::new(stream, cfg!(windows)))
            .map_err(|e| e.description)
    }
}

/// What to flash.
#[derive(Debug, Clone)]
pub struct Job {
    pub firmware: Arc<Apj>,
    /// The port of the board; `None` waits for one to be plugged in.
    pub port: Option<String>,
    /// Stop before the erase.
    pub dry_run: bool,
}

/// Says to the caller where the flash is.
struct Report<'a> {
    to: &'a watch::Sender<FlashStatus>,
    dry_run: bool,
    stage: FlashStage,
    percent: Option<u8>,
    replug: bool,
    board: Option<FlashBoard>,
    can_cancel: bool,
}

impl Report<'_> {
    fn stage(&mut self, stage: FlashStage, percent: Option<u8>) {
        self.stage = stage;
        self.percent = percent;
        self.send();
    }

    fn send(&self) {
        self.to.send_replace(FlashStatus::Running {
            dry_run: self.dry_run,
            stage: self.stage,
            percent: self.percent,
            replug: self.replug,
            board: self.board.clone(),
            can_cancel: self.can_cancel,
        });
    }
}

/// A board whose bootloader answered.
struct Found<S> {
    stream: S,
    machine: Machine,
    identity: Identity,
    port: String,
}

/// How a search ended.
enum Search<S> {
    Found(Found<S>),
    Cancelled,
    TimedOut { open_error: Option<FlashError> },
}

/// Flashes a board, or tries it with `dry_run`. The last status is returned
/// and also left in `status`.
///
/// `reboot` brings a connected vehicle into its bootloader and closes the
/// link to it. `cancel` counts until the erase, not after.
pub async fn run<P: Ports>(
    mut ports: P,
    job: Job,
    reboot: Option<impl Future<Output = Result<(), FlashError>> + Send>,
    status: &watch::Sender<FlashStatus>,
    cancel: watch::Receiver<bool>,
) -> FlashStatus {
    let mut report = Report {
        to: status,
        dry_run: job.dry_run,
        stage: FlashStage::WaitingForBoard,
        percent: None,
        replug: false,
        board: None,
        can_cancel: true,
    };
    let mut erased = false;
    let end = match flash(&mut ports, &job, reboot, &mut report, &cancel, &mut erased).await {
        Ok(end) => end,
        Err(error) => FlashStatus::Failed {
            dry_run: job.dry_run,
            error,
            board: report.board.take(),
            erased,
        },
    };
    status.send_replace(end.clone());
    end
}

async fn flash<P: Ports>(
    ports: &mut P,
    job: &Job,
    reboot: Option<impl Future<Output = Result<(), FlashError>> + Send>,
    report: &mut Report<'_>,
    cancel: &watch::Receiver<bool>,
    erased: &mut bool,
) -> Result<FlashStatus, FlashError> {
    // Without it neither a radio nor a board that was there before is known.
    let before = ports.list().map_err(|e| FlashError::NoPortList {
        message: e.to_string(),
    })?;
    if let Some(port) = &job.port
        && let Some(info) = before.iter().find(|p| p.name == *port)
        && info.hint == Some(SerialPortHint::TelemetryRadio)
    {
        return Err(FlashError::RadioPort);
    }
    let rebooted = reboot.is_some();
    if let Some(reboot) = reboot {
        report.stage(FlashStage::Rebooting, None);
        reboot.await?;
    }
    report.stage(FlashStage::WaitingForBoard, None);
    let mut found = match &job.port {
        Some(port) => {
            // A board that was sent into its bootloader stays there, so it is
            // looked for even after a cancel: to send it back.
            let (patience, cancel) = if rebooted {
                (REBOOT_TIMEOUT, None)
            } else {
                (PRESENT_TIMEOUT, Some(cancel))
            };
            let wanted = Wanted::same_board(port, &before);
            search(ports, wanted, patience, cancel).await?
        }
        None => Search::TimedOut { open_error: None },
    };
    if let Search::TimedOut { open_error } = found {
        // Another program holds the port: plugging in again does not help,
        // unless the board now waits in its bootloader.
        if let Some(error) = open_error.filter(|_| !rebooted) {
            return Err(error);
        }
        report.replug = true;
        report.send();
        let wanted = Wanted::PluggedIn { before: None };
        found = search(ports, wanted, REPLUG_TIMEOUT, Some(cancel)).await?;
        report.replug = false;
    }
    let mut board = match found {
        Search::Found(board) => board,
        Search::Cancelled => return Ok(FlashStatus::Cancelled),
        Search::TimedOut { open_error } => return Err(open_error.unwrap_or(FlashError::NoBoard)),
    };
    let info = FlashBoard {
        port: board.port.clone(),
        board_id: board.identity.board_id,
        board_rev: board.identity.board_rev,
        bootloader_rev: board.identity.bootloader_rev,
        flash_bytes: board.identity.flash_bytes,
        ext_flash_bytes: board.identity.ext_flash_bytes,
    };
    report.board = Some(info.clone());
    report.stage(FlashStage::Identifying, None);

    if let Err(error) = Machine::check(&board.identity, &job.firmware) {
        board.restart().await;
        return Err(error);
    }
    if *cancel.borrow() {
        board.restart().await;
        return Ok(FlashStatus::Cancelled);
    }
    if job.dry_run {
        report.stage(FlashStage::Restarting, None);
        let restarted = board.restart().await;
        return Ok(FlashStatus::Done {
            dry_run: true,
            board: info,
            restarted,
        });
    }

    // From here on the old firmware is gone.
    report.can_cancel = false;
    let first = board.machine.program(job.firmware.clone(), Instant::now());
    let end = board
        .talk(first, |stage, percent| report.stage(stage, percent))
        .await;
    *erased = board.machine.erased();
    match end? {
        End::Started(restarted) => Ok(FlashStatus::Done {
            dry_run: false,
            board: info,
            restarted,
        }),
        End::Identified(_) => Err(FlashError::BadReply { stage: report.stage }),
    }
}

/// How a conversation ended.
enum End {
    Identified(Identity),
    Started(bool),
}

/// Lets the machine and the board talk until one of the two ends is reached.
async fn talk<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    machine: &mut Machine,
    port: &str,
    mut outputs: Vec<Output>,
    mut progress: impl FnMut(FlashStage, Option<u8>),
) -> Result<End, FlashError> {
    let mut buf = [0u8; 512];
    loop {
        let mut lost = None;
        for output in std::mem::take(&mut outputs) {
            match output {
                Output::Send(bytes) => {
                    let sent = timeout(WRITE_TIMEOUT, async {
                        stream.write_all(&bytes).await?;
                        stream.flush().await
                    });
                    lost = match sent.await {
                        Ok(Ok(())) => None,
                        Ok(Err(e)) => Some(e.to_string()),
                        Err(_) => Some(io::Error::from(io::ErrorKind::TimedOut).to_string()),
                    };
                }
                Output::Progress { stage, percent } => progress(stage, percent),
                Output::Identified(identity) => return Ok(End::Identified(identity)),
                Output::Started(confirmed) => return Ok(End::Started(confirmed)),
                Output::Failed(error) => return Err(error),
            }
        }
        if lost.is_none() {
            let Some(deadline) = machine.deadline() else {
                return Err(FlashError::BadReply {
                    stage: machine.stage(),
                });
            };
            match timeout_at(deadline, stream.read(&mut buf)).await {
                Err(_) => outputs = machine.on_deadline(Instant::now()),
                Ok(Ok(0)) => lost = Some(io::Error::from(io::ErrorKind::UnexpectedEof).to_string()),
                Ok(Ok(n)) => outputs = machine.on_bytes(&buf[..n], Instant::now()),
                Ok(Err(e)) => lost = Some(e.to_string()),
            }
        }
        if let Some(message) = lost {
            // A board that starts its firmware leaves the bus, sometimes
            // before its answer is read.
            if machine.stage() == FlashStage::Restarting {
                return match machine.unconfirmed_start() {
                    Output::Failed(error) => Err(error),
                    _ => Ok(End::Started(false)),
                };
            }
            return Err(FlashError::Port {
                port: port.to_owned(),
                message,
            });
        }
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> Found<S> {
    async fn talk(
        &mut self,
        first: Vec<Output>,
        progress: impl FnMut(FlashStage, Option<u8>),
    ) -> Result<End, FlashError> {
        talk(&mut self.stream, &mut self.machine, &self.port, first, progress).await
    }

    /// Starts the firmware the board had. `false` if it did not confirm.
    async fn restart(&mut self) -> bool {
        let first = self.machine.restart(Instant::now());
        match self.talk(first, |_, _| {}).await {
            Ok(End::Started(confirmed)) => confirmed,
            Ok(End::Identified(_)) => false,
            Err(error) => {
                tracing::warn!(port = %self.port, ?error, "the board did not leave its bootloader");
                false
            }
        }
    }
}

/// Which ports may be the board.
enum Wanted {
    /// The port it was on, the same USB serial number, or a port that was not
    /// there before: a bootloader can come up under another name.
    SameBoard {
        port: String,
        serial_number: Option<String>,
        before: HashSet<String>,
    },
    /// Ports that appear after the first look at them.
    PluggedIn { before: Option<HashSet<String>> },
}

fn names(ports: &[SerialPortInfo]) -> HashSet<String> {
    ports.iter().map(|p| p.name.clone()).collect()
}

impl Wanted {
    fn same_board(port: &str, before: &[SerialPortInfo]) -> Self {
        Self::SameBoard {
            port: port.to_owned(),
            serial_number: before
                .iter()
                .find(|p| p.name == port)
                .and_then(|p| p.serial_number.clone()),
            before: names(before),
        }
    }

    fn pick(&mut self, now: &[SerialPortInfo]) -> Vec<String> {
        // Never a radio: what is on its other end is not a bootloader.
        let new_board = |p: &SerialPortInfo, before: &HashSet<String>| {
            p.usb_vid.is_some() && p.hint != Some(SerialPortHint::TelemetryRadio) && !before.contains(&p.name)
        };
        let picked = |fits: &dyn Fn(&SerialPortInfo) -> bool| {
            now.iter().filter(|p| fits(p)).map(|p| p.name.clone()).collect()
        };
        match self {
            Self::SameBoard {
                port,
                serial_number,
                before,
            } => picked(&|p| {
                p.name == *port
                    || (serial_number.is_some() && p.serial_number == *serial_number)
                    || new_board(p, before)
            }),
            Self::PluggedIn { before } => {
                // A port that went away counts as new when it comes back.
                let present = names(now);
                let before = before.get_or_insert_with(|| present.clone());
                before.retain(|name| present.contains(name));
                picked(&|p| new_board(p, before))
            }
        }
    }
}

/// Asks every wanted port for a bootloader until one answers.
async fn search<P: Ports>(
    ports: &mut P,
    mut wanted: Wanted,
    patience: Duration,
    cancel: Option<&watch::Receiver<bool>>,
) -> Result<Search<P::Stream>, FlashError> {
    let end = Instant::now() + patience;
    let mut open_error = None;
    loop {
        if cancel.is_some_and(|c| *c.borrow()) {
            return Ok(Search::Cancelled);
        }
        let mut found = Vec::new();
        // A failed look says nothing. Taken as "no ports", it would make every
        // board count as just plugged in.
        let wanted_ports = match ports.list() {
            Ok(now) => wanted.pick(&now),
            Err(err) => {
                tracing::warn!(%err, "serial ports not listed");
                Vec::new()
            }
        };
        for port in wanted_ports {
            match ports.open(&port) {
                Ok(stream) => {
                    open_error = None;
                    found.extend(identify(stream, port).await);
                }
                Err(message) => open_error = Some(FlashError::Port { port, message }),
            }
        }
        if found.len() > 1 {
            let count = found.len() as u32;
            for board in &mut found {
                board.restart().await;
            }
            return Err(FlashError::SeveralBoards { count });
        }
        if let Some(board) = found.pop() {
            return Ok(Search::Found(board));
        }
        if Instant::now() >= end {
            return Ok(Search::TimedOut { open_error });
        }
        sleep(POLL_INTERVAL).await;
    }
}

/// `None` if no bootloader answers on this port.
async fn identify<S: AsyncRead + AsyncWrite + Unpin>(mut stream: S, port: String) -> Option<Found<S>> {
    for _ in 0..IDENTIFY_ATTEMPTS {
        let mut old = [0u8; 512];
        let drained = Instant::now() + DRAIN_TIME;
        while let Ok(Ok(1..)) = timeout_at(drained, stream.read(&mut old)).await {}
        let (mut machine, first) = Machine::identify(Instant::now());
        match talk(&mut stream, &mut machine, &port, first, |_, _| {}).await {
            Ok(End::Identified(identity)) => {
                return Some(Found {
                    stream,
                    machine,
                    identity,
                    port,
                });
            }
            Ok(End::Started(_)) => return None,
            Err(error) => tracing::debug!(%port, ?error, "no bootloader"),
        }
        if !machine.synced() {
            return None;
        }
    }
    // A bootloader that does not say what it is must not be left waiting.
    tracing::warn!(%port, "the bootloader does not say which board it is; starting its firmware");
    let start = async {
        stream.write_all(&[BOOT, EOC]).await?;
        stream.flush().await
    };
    if !matches!(timeout(WRITE_TIMEOUT, start).await, Ok(Ok(()))) {
        tracing::warn!(%port, "the board did not take the start");
    }
    None
}

#[cfg(test)]
mod tests {
    use std::future::Ready;
    use std::pin::Pin;
    use std::sync::Mutex;
    use std::task::{Context, Poll};

    use tokio::io::{DuplexStream, ReadBuf};

    use super::*;
    use crate::fake::{FakeBoard, Fault, firmware, ramp};

    type Board = Arc<Mutex<FakeBoard>>;
    type NoReboot = Option<Ready<Result<(), FlashError>>>;

    struct Device {
        info: SerialPortInfo,
        board: Board,
        /// In the bootloader. Otherwise it sends telemetry.
        bootloader: bool,
        busy: bool,
    }

    /// How many looks at the ports succeed, then fail, before all succeed.
    type FailedLists = Arc<Mutex<(u32, u32)>>;

    /// Empty reads before each real one, and whether they are skipped.
    #[derive(Clone, Copy, Default)]
    struct EmptyReads {
        each: u32,
        skip: bool,
    }

    #[derive(Clone, Default)]
    struct Bus(Arc<Mutex<Vec<Device>>>, FailedLists, EmptyReads);

    /// A port that, like one on Windows, ends reads without bytes. With
    /// `u32::MAX` it never gives any.
    struct Hiccup {
        inner: DuplexStream,
        each: u32,
        left: u32,
    }

    impl AsyncRead for Hiccup {
        fn poll_read(
            mut self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            buf: &mut ReadBuf<'_>,
        ) -> Poll<io::Result<()>> {
            if self.left > 0 {
                if self.each != u32::MAX {
                    self.left -= 1;
                }
                return Poll::Ready(Ok(()));
            }
            std::task::ready!(Pin::new(&mut self.inner).poll_read(cx, buf))?;
            self.left = self.each;
            Poll::Ready(Ok(()))
        }
    }

    impl AsyncWrite for Hiccup {
        fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
            Pin::new(&mut self.inner).poll_write(cx, buf)
        }
        fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
            Pin::new(&mut self.inner).poll_flush(cx)
        }
        fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
            Pin::new(&mut self.inner).poll_shutdown(cx)
        }
    }

    fn info(name: &str, serial: &str) -> SerialPortInfo {
        SerialPortInfo {
            name: name.into(),
            usb_vid: Some(0x1209),
            usb_pid: Some(0x5741),
            manufacturer: None,
            product: None,
            serial_number: Some(serial.into()),
            hint: Some(SerialPortHint::FlightController),
            suggested_baud: None,
        }
    }

    impl Bus {
        fn plug(&self, name: &str, board: &Board, bootloader: bool) {
            let device = Device {
                info: info(name, "S1"),
                board: board.clone(),
                bootloader,
                busy: false,
            };
            self.0.lock().unwrap().push(device);
        }
        fn unplug(&self, name: &str) {
            self.0.lock().unwrap().retain(|d| d.info.name != name);
        }
        fn change(&self, change: impl FnOnce(&mut Device)) {
            change(&mut self.0.lock().unwrap()[0]);
        }
    }

    impl Ports for Bus {
        type Stream = SkipEmpty<Hiccup>;
        fn list(&mut self) -> io::Result<Vec<SerialPortInfo>> {
            let mut lists = self.1.lock().unwrap();
            match *lists {
                (0, 0) => {}
                (0, _) => {
                    lists.1 -= 1;
                    return Err(io::Error::other("no ports"));
                }
                _ => lists.0 -= 1,
            }
            Ok(self.0.lock().unwrap().iter().map(|d| d.info.clone()).collect())
        }
        fn open(&mut self, name: &str) -> Result<Self::Stream, String> {
            let devices = self.0.lock().unwrap();
            let device = devices.iter().find(|d| d.info.name == name).ok_or("gone")?;
            if device.busy {
                return Err("Resource busy".into());
            }
            let (ours, mut theirs) = tokio::io::duplex(4096);
            let (board, bootloader) = (device.board.clone(), device.bootloader);
            tokio::spawn(async move {
                let mut buf = [0u8; 512];
                while let Ok(n @ 1..) = theirs.read(&mut buf).await {
                    let answer = if bootloader {
                        board.lock().unwrap().feed(&buf[..n])
                    } else {
                        vec![0xFD, 9, 0, 0]
                    };
                    if theirs.write_all(&answer).await.is_err() {
                        break;
                    }
                }
            });
            let EmptyReads { each, skip } = self.2;
            let port = Hiccup {
                inner: ours,
                each,
                left: each,
            };
            Ok(SkipEmpty::new(port, skip))
        }
    }

    fn board(id: u32) -> Board {
        Arc::new(Mutex::new(FakeBoard::new(id, 4096)))
    }

    fn job(port: Option<&str>, dry_run: bool) -> Job {
        Job {
            firmware: Arc::new(firmware(1063, &ramp(1000), &[])),
            port: port.map(Into::into),
            dry_run,
        }
    }

    struct Watch {
        status: watch::Sender<FlashStatus>,
        cancel: watch::Sender<bool>,
    }

    fn watch() -> Watch {
        Watch {
            status: watch::channel(FlashStatus::Idle).0,
            cancel: watch::channel(false).0,
        }
    }

    async fn run_job(bus: &Bus, job: Job) -> FlashStatus {
        let w = watch();
        let end = run(
            bus.clone(),
            job,
            None as NoReboot,
            &w.status,
            w.cancel.subscribe(),
        )
        .await;
        assert_eq!(*w.status.borrow(), end);
        end
    }

    #[tokio::test(start_paused = true)]
    async fn flashes_a_board_in_its_bootloader() {
        let (bus, fc) = (Bus::default(), board(1063));
        bus.plug("cu.1", &fc, true);
        let end = run_job(&bus, job(Some("cu.1"), false)).await;
        assert!(
            matches!(&end, FlashStatus::Done { dry_run: false, restarted: true, board } if board.port == "cu.1" && board.board_id == 1063),
            "{end:?}"
        );
        let fc = fc.lock().unwrap();
        assert!(fc.booted);
        assert_eq!(fc.flash[..1000], ramp(1000)[..]);
    }

    #[tokio::test(start_paused = true)]
    async fn empty_reads_do_not_stop_a_flash_on_windows() {
        for each in [1, 3, 30] {
            let (mut bus, fc) = (Bus::default(), board(1063));
            bus.2 = EmptyReads { each, skip: true };
            bus.plug("COM4", &fc, true);
            let end = run_job(&bus, job(Some("COM4"), false)).await;
            assert!(
                matches!(end, FlashStatus::Done { restarted: true, .. }),
                "{each}: {end:?}"
            );
            let fc = fc.lock().unwrap();
            assert!(fc.booted);
            assert_eq!(fc.flash[..1000], ramp(1000)[..]);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_port_with_only_empty_reads_runs_into_the_time_limit() {
        let (mut bus, fc) = (Bus::default(), board(1063));
        bus.2 = EmptyReads {
            each: u32::MAX,
            skip: true,
        };
        bus.plug("COM4", &fc, true);
        let end = run_job(&bus, job(Some("COM4"), false)).await;
        assert!(
            matches!(end, FlashStatus::Failed { erased: false, .. }),
            "{end:?}"
        );
        assert!(!fc.lock().unwrap().erased);
    }

    #[tokio::test(start_paused = true)]
    async fn elsewhere_an_empty_read_still_means_the_port_is_gone() {
        let (mut bus, fc) = (Bus::default(), board(1063));
        bus.2 = EmptyReads { each: 1, skip: false };
        bus.plug("cu.1", &fc, true);
        let end = run_job(&bus, job(Some("cu.1"), false)).await;
        assert!(
            matches!(end, FlashStatus::Failed { erased: false, .. }),
            "{end:?}"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_dry_run_changes_nothing() {
        let (bus, fc) = (Bus::default(), board(1063));
        let before = fc.lock().unwrap().flash.clone();
        bus.plug("cu.1", &fc, true);
        let end = run_job(&bus, job(Some("cu.1"), true)).await;
        assert!(
            matches!(
                end,
                FlashStatus::Done {
                    dry_run: true,
                    restarted: true,
                    ..
                }
            ),
            "{end:?}"
        );
        let fc = fc.lock().unwrap();
        assert!(fc.booted && !fc.erased);
        assert_eq!(fc.flash, before);
    }

    #[tokio::test(start_paused = true)]
    async fn sends_a_board_the_firmware_is_not_for_back_unchanged() {
        for dry_run in [true, false] {
            let (bus, fc) = (Bus::default(), board(140));
            bus.plug("cu.1", &fc, true);
            let end = run_job(&bus, job(Some("cu.1"), dry_run)).await;
            assert!(
                matches!(
                    end,
                    FlashStatus::Failed {
                        error: FlashError::WrongBoard {
                            board_id: 140,
                            firmware_board_id: 1063
                        },
                        erased: false,
                        board: Some(_),
                        ..
                    }
                ),
                "{end:?}"
            );
            let fc = fc.lock().unwrap();
            assert!(fc.booted && !fc.erased);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn finds_a_rebooted_board_under_another_name() {
        let (bus, fc, other) = (Bus::default(), board(1063), board(7));
        bus.plug("cu.1", &fc, false);
        bus.plug("cu.other", &other, true);
        bus.0.lock().unwrap()[1].info.serial_number = Some("S2".into());
        let (away, back) = (bus.clone(), fc.clone());
        let reboot = async move {
            away.unplug("cu.1");
            tokio::spawn(async move {
                sleep(Duration::from_secs(4)).await;
                away.plug("cu.9", &back, true);
            });
            Ok(())
        };
        let w = watch();
        let end = run(
            bus,
            job(Some("cu.1"), false),
            Some(reboot),
            &w.status,
            w.cancel.subscribe(),
        )
        .await;
        assert!(
            matches!(&end, FlashStatus::Done { board, .. } if board.port == "cu.9"),
            "{end:?}"
        );
        assert!(!other.lock().unwrap().booted, "another board is left alone");
    }

    #[tokio::test(start_paused = true)]
    async fn a_cancel_after_the_reboot_still_sends_the_board_back() {
        let (bus, fc) = (Bus::default(), board(1063));
        bus.plug("cu.1", &fc, false);
        let w = watch();
        let (later, cancel) = (bus.clone(), w.cancel.clone());
        let reboot = async move {
            cancel.send_replace(true);
            tokio::spawn(async move {
                sleep(Duration::from_secs(3)).await;
                later.change(|d| d.bootloader = true);
            });
            Ok(())
        };
        let end = run(
            bus,
            job(Some("cu.1"), false),
            Some(reboot),
            &w.status,
            w.cancel.subscribe(),
        )
        .await;
        assert_eq!(end, FlashStatus::Cancelled);
        let fc = fc.lock().unwrap();
        assert!(fc.booted && !fc.erased);
    }

    #[tokio::test(start_paused = true)]
    async fn a_refused_reboot_ends_it() {
        let (bus, fc) = (Bus::default(), board(1063));
        bus.plug("cu.1", &fc, true);
        let w = watch();
        let reboot = std::future::ready(Err(FlashError::Armed));
        let end = run(
            bus,
            job(Some("cu.1"), false),
            Some(reboot),
            &w.status,
            w.cancel.subscribe(),
        )
        .await;
        assert!(matches!(
            end,
            FlashStatus::Failed {
                error: FlashError::Armed,
                erased: false,
                ..
            }
        ));
        assert!(!fc.lock().unwrap().erased);
    }

    #[tokio::test(start_paused = true)]
    async fn asks_for_a_replug_when_the_board_does_not_answer() {
        let (bus, fc) = (Bus::default(), board(1063));
        bus.plug("cu.1", &fc, false);
        let w = watch();
        let (hand, mut seen) = (bus.clone(), w.status.subscribe());
        let again = fc.clone();
        tokio::spawn(async move {
            seen.wait_for(|s| matches!(s, FlashStatus::Running { replug: true, .. }))
                .await
                .unwrap();
            sleep(Duration::from_secs(20)).await;
            hand.unplug("cu.1");
            sleep(Duration::from_secs(2)).await;
            hand.plug("cu.1", &again, true);
        });
        let end = run(
            bus,
            job(Some("cu.1"), false),
            None as NoReboot,
            &w.status,
            w.cancel.subscribe(),
        )
        .await;
        assert!(matches!(end, FlashStatus::Done { .. }), "{end:?}");
        assert!(fc.lock().unwrap().booted);
    }

    #[tokio::test(start_paused = true)]
    async fn waits_only_for_boards_that_are_plugged_in_now() {
        let (bus, old) = (Bus::default(), board(1063));
        bus.plug("cu.1", &old, true);
        let end = run_job(&bus, job(None, false)).await;
        assert!(
            matches!(
                end,
                FlashStatus::Failed {
                    error: FlashError::NoBoard,
                    erased: false,
                    ..
                }
            ),
            "{end:?}"
        );
        assert!(!old.lock().unwrap().erased);
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_look_at_the_ports_makes_no_board_new() {
        for (good, bad) in [(1, 1), (1, 5), (3, 1)] {
            let (bus, old) = (Bus::default(), board(1063));
            bus.plug("cu.1", &old, true);
            *bus.1.lock().unwrap() = (good, bad);
            let end = run_job(&bus, job(None, false)).await;
            assert!(
                matches!(
                    end,
                    FlashStatus::Failed {
                        error: FlashError::NoBoard,
                        ..
                    }
                ),
                "{end:?}"
            );
            let old = old.lock().unwrap();
            assert!(!old.erased && !old.booted);
        }
        // Without the first look nothing starts, not even the restart.
        let (bus, fc) = (Bus::default(), board(1063));
        bus.plug("cu.1", &fc, true);
        *bus.1.lock().unwrap() = (0, 1);
        let end = run_job(&bus, job(Some("cu.1"), false)).await;
        assert!(
            matches!(
                end,
                FlashStatus::Failed {
                    error: FlashError::NoPortList { .. },
                    erased: false,
                    ..
                }
            ),
            "{end:?}"
        );
        assert!(!fc.lock().unwrap().erased);
    }

    #[tokio::test(start_paused = true)]
    async fn a_bootloader_that_does_not_say_what_it_is_gets_started_again() {
        let (bus, fc) = (Bus::default(), board(1063));
        fc.lock().unwrap().fault = Some(Fault::SilentDevice);
        bus.plug("cu.1", &fc, true);
        let end = run_job(&bus, job(Some("cu.1"), false)).await;
        assert!(
            matches!(end, FlashStatus::Failed { erased: false, .. }),
            "{end:?}"
        );
        let fc = fc.lock().unwrap();
        assert!(fc.booted && !fc.erased);
    }

    #[tokio::test(start_paused = true)]
    async fn a_start_that_gets_lost_is_no_success() {
        let (bus, fc) = (Bus::default(), board(1063));
        fc.lock().unwrap().fault = Some(Fault::SilentBoot);
        bus.plug("cu.1", &fc, true);
        let end = run_job(&bus, job(Some("cu.1"), false)).await;
        assert!(
            matches!(
                end,
                FlashStatus::Failed {
                    error: FlashError::StartUnconfirmed,
                    erased: true,
                    ..
                }
            ),
            "{end:?}"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_restarted_board_on_a_busy_port_can_be_replugged() {
        let (bus, fc) = (Bus::default(), board(1063));
        bus.plug("cu.1", &fc, true);
        bus.change(|d| d.busy = true);
        let w = watch();
        let (hand, mut seen, again) = (bus.clone(), w.status.subscribe(), fc.clone());
        tokio::spawn(async move {
            seen.wait_for(|s| matches!(s, FlashStatus::Running { replug: true, .. }))
                .await
                .unwrap();
            sleep(Duration::from_secs(5)).await;
            hand.unplug("cu.1");
            sleep(Duration::from_secs(2)).await;
            hand.plug("cu.1", &again, true);
        });
        let end = run(
            bus,
            job(Some("cu.1"), false),
            Some(std::future::ready(Ok(()))),
            &w.status,
            w.cancel.subscribe(),
        )
        .await;
        assert!(matches!(end, FlashStatus::Done { .. }), "{end:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn never_talks_to_a_new_radio() {
        let (bus, fc) = (Bus::default(), board(1063));
        let late = (bus.clone(), fc.clone());
        tokio::spawn(async move {
            sleep(Duration::from_secs(1)).await;
            late.0.plug("cu.radio", &late.1, true);
            late.0
                .change(|d| d.info.hint = Some(SerialPortHint::TelemetryRadio));
        });
        let end = run_job(&bus, job(None, false)).await;
        assert!(matches!(
            end,
            FlashStatus::Failed {
                error: FlashError::NoBoard,
                ..
            }
        ));
        assert!(!fc.lock().unwrap().booted);
    }

    #[tokio::test(start_paused = true)]
    async fn refuses_the_port_of_a_radio() {
        let (bus, fc) = (Bus::default(), board(1063));
        bus.plug("cu.radio", &fc, true);
        bus.change(|d| d.info.hint = Some(SerialPortHint::TelemetryRadio));
        let end = run_job(&bus, job(Some("cu.radio"), false)).await;
        assert!(matches!(
            end,
            FlashStatus::Failed {
                error: FlashError::RadioPort,
                erased: false,
                ..
            }
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn does_not_guess_between_two_boards() {
        let (bus, a, b) = (Bus::default(), board(1063), board(1063));
        let hand = (bus.clone(), a.clone(), b.clone());
        tokio::spawn(async move {
            sleep(Duration::from_secs(1)).await;
            hand.0.plug("cu.1", &hand.1, true);
            hand.0.plug("cu.2", &hand.2, true);
        });
        let end = run_job(&bus, job(None, false)).await;
        assert!(
            matches!(
                end,
                FlashStatus::Failed {
                    error: FlashError::SeveralBoards { count: 2 },
                    erased: false,
                    ..
                }
            ),
            "{end:?}"
        );
        for board in [a, b] {
            let board = board.lock().unwrap();
            assert!(board.booted && !board.erased);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn says_when_another_program_holds_the_port() {
        let (bus, fc) = (Bus::default(), board(1063));
        bus.plug("cu.1", &fc, true);
        bus.change(|d| d.busy = true);
        let end = run_job(&bus, job(Some("cu.1"), false)).await;
        assert!(
            matches!(&end, FlashStatus::Failed { error: FlashError::Port { message, .. }, .. } if message == "Resource busy"),
            "{end:?}"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_cancel_ends_the_wait() {
        let w = watch();
        let cancel = w.cancel.clone();
        tokio::spawn(async move {
            sleep(Duration::from_secs(5)).await;
            cancel.send_replace(true);
        });
        let started = Instant::now();
        let end = run(
            Bus::default(),
            job(None, false),
            None as NoReboot,
            &w.status,
            w.cancel.subscribe(),
        )
        .await;
        assert_eq!(end, FlashStatus::Cancelled);
        assert!(started.elapsed() < Duration::from_secs(6));
    }

    #[tokio::test(start_paused = true)]
    async fn an_interrupted_flash_is_said_so_and_can_be_repeated() {
        let (bus, fc) = (Bus::default(), board(1063));
        fc.lock().unwrap().fault = Some(Fault::SilentAfter(504));
        bus.plug("cu.1", &fc, true);
        let w = watch();
        // A cancel after the erase is too late and must not stop the writing.
        let (cancel, mut seen) = (w.cancel.clone(), w.status.subscribe());
        tokio::spawn(async move {
            seen.wait_for(|s| {
                matches!(
                    s,
                    FlashStatus::Running {
                        can_cancel: false,
                        ..
                    }
                )
            })
            .await
            .unwrap();
            cancel.send_replace(true);
        });
        let first = run(
            bus.clone(),
            job(Some("cu.1"), false),
            None as NoReboot,
            &w.status,
            w.cancel.subscribe(),
        )
        .await;
        assert!(
            matches!(
                first,
                FlashStatus::Failed {
                    error: FlashError::NoReply {
                        stage: FlashStage::Writing
                    },
                    erased: true,
                    ..
                }
            ),
            "{first:?}"
        );
        assert!(!fc.lock().unwrap().booted);
        fc.lock().unwrap().fault = None;
        let second = run_job(&bus, job(Some("cu.1"), false)).await;
        assert!(matches!(second, FlashStatus::Done { .. }), "{second:?}");
    }
}
