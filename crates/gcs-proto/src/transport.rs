//! Byte transports to vehicles: TCP, UDP (listen / connect), serial and
//! `.tlog` replay.
//!
//! A [`Transport`] is owned by one link task, which `select!`s between
//! [`Transport::recv`] and outgoing frames. `recv` is cancel-safe for every
//! variant, so a frame being sent never loses received bytes.

use std::io::{self, BufReader};
use std::net::SocketAddr;
use std::time::Duration;

use gcs_types::{LinkConfig, SerialPortHint, SerialPortInfo};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};
use tokio::time::{Instant, sleep, sleep_until, timeout};
use tokio_serial::{SerialPortBuilderExt, SerialPortType, SerialStream};

use crate::tlog::{TlogReader, TlogRecord};

/// How long a TCP connect may take before it counts as failed.
const TCP_CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// A UDP-listen peer that has been silent this long no longer gets our frames.
const UDP_PEER_TIMEOUT: Duration = Duration::from_secs(10);
/// Windows can end a serial read without any bytes while the port is fine, seen
/// for up to a minute after a flight controller was plugged in. A port that is
/// gone gives an error there instead.
const EMPTY_SERIAL_READS_ARE_NORMAL: bool = cfg!(windows);
/// Before reading again after an empty read, so that a port which only gives
/// empty reads can't keep a processor busy.
const EMPTY_READ_PAUSE: Duration = Duration::from_millis(20);
/// Empty reads in a row, about 2 s, after which the port is opened again.
const MAX_EMPTY_READS: u32 = 100;
/// Largest UDP datagram we expect (MAVProxy packs several frames per datagram).
pub const RECV_BUFFER_LEN: usize = 65_536;

/// Why a transport could not be opened.
#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    #[error("cannot resolve {0}")]
    Resolve(String),
    #[error("{context}: {source}")]
    Io {
        context: String,
        #[source]
        source: io::Error,
    },
    #[error("serial port {port}: {message}")]
    Serial { port: String, message: String },
}

fn io_err(context: impl Into<String>) -> impl FnOnce(io::Error) -> OpenError {
    let context = context.into();
    move |source| OpenError::Io { context, source }
}

/// An open connection.
#[derive(Debug)]
pub enum Transport {
    Tcp(TcpStream),
    UdpListen {
        socket: UdpSocket,
        peers: Vec<(SocketAddr, Instant)>,
    },
    UdpConnect {
        socket: UdpSocket,
    },
    Serial {
        stream: SerialStream,
        /// Empty reads since the last bytes.
        empty_reads: u32,
    },
    Replay(Replay),
}

impl Transport {
    /// Opens the transport described by `config`.
    pub async fn open(config: &LinkConfig) -> Result<Self, OpenError> {
        match config {
            LinkConfig::Tcp { host, port } => {
                let addr = resolve(host, *port).await?;
                let stream = timeout(TCP_CONNECT_TIMEOUT, TcpStream::connect(addr))
                    .await
                    .map_err(|_| OpenError::Io {
                        context: format!("connect to {addr}"),
                        source: io::ErrorKind::TimedOut.into(),
                    })?
                    .map_err(io_err(format!("connect to {addr}")))?;
                // MAVLink frames are small and latency-sensitive.
                stream.set_nodelay(true).map_err(io_err("set TCP_NODELAY"))?;
                Ok(Self::Tcp(stream))
            }
            LinkConfig::UdpListen { bind_host, port } => {
                let addr = resolve(bind_host, *port).await?;
                let socket = UdpSocket::bind(addr)
                    .await
                    .map_err(io_err(format!("listen on UDP {addr}")))?;
                Ok(Self::UdpListen {
                    socket,
                    peers: Vec::new(),
                })
            }
            LinkConfig::UdpConnect { host, port } => Ok(Self::UdpConnect {
                socket: udp_connect(host, *port).await?,
            }),
            LinkConfig::Serial { port, baud } => {
                let stream =
                    tokio_serial::new(port, *baud)
                        .open_native_async()
                        .map_err(|e| OpenError::Serial {
                            port: port.clone(),
                            message: serial_open_message(e, port),
                        })?;
                Ok(Self::Serial {
                    stream,
                    empty_reads: 0,
                })
            }
            LinkConfig::Replay { path, speed } => {
                let file = std::fs::File::open(path).map_err(io_err(format!("open {path}")))?;
                Ok(Self::Replay(Replay::new(BufReader::new(file), *speed)))
            }
        }
    }

    /// Reads the next chunk of bytes. `Ok(0)` means the other side closed the
    /// connection (TCP) or the replay ended.
    pub async fn recv(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Tcp(stream) => stream.read(buf).await,
            Self::Serial { stream, empty_reads } => {
                read_serial(stream, buf, empty_reads, EMPTY_SERIAL_READS_ARE_NORMAL).await
            }
            Self::UdpListen { socket, peers } => {
                let (n, from) = socket.recv_from(buf).await?;
                let now = Instant::now();
                match peers.iter_mut().find(|(addr, _)| *addr == from) {
                    Some(peer) => peer.1 = now,
                    None => peers.push((from, now)),
                }
                Ok(n)
            }
            Self::UdpConnect { socket } => loop {
                match socket.recv(buf).await {
                    // ICMP "port unreachable" from an earlier send surfaces
                    // here; the far end may simply not be up yet.
                    Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => continue,
                    other => break other,
                }
            },
            Self::Replay(replay) => replay.recv(buf).await,
        }
    }

    /// Sends bytes. On a UDP listen link they go to every recently active peer.
    pub async fn send(&mut self, data: &[u8]) -> io::Result<()> {
        match self {
            Self::Tcp(stream) => stream.write_all(data).await,
            Self::Serial { stream, .. } => stream.write_all(data).await,
            Self::UdpListen { socket, peers } => {
                let now = Instant::now();
                peers.retain(|(_, seen)| now.duration_since(*seen) < UDP_PEER_TIMEOUT);
                for (addr, _) in peers.iter() {
                    socket.send_to(data, addr).await?;
                }
                Ok(())
            }
            Self::UdpConnect { socket } => match socket.send(data).await {
                Ok(_) => Ok(()),
                Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => Ok(()),
                Err(e) => Err(e),
            },
            // A replay is read-only: commands go nowhere.
            Self::Replay(_) => Ok(()),
        }
    }
}

/// The system's words, and on Windows a hint: it only says "Access is denied"
/// for a port that another program has open.
fn serial_open_message(error: tokio_serial::Error, port: &str) -> String {
    // The library gives the same kind for "denied" and "not found", and the
    // words are in the system's language. A port that is listed was denied.
    let denied = cfg!(windows)
        && error.kind == tokio_serial::ErrorKind::NoDevice
        && list_serial_ports().is_ok_and(|ports| ports.iter().any(|p| p.name.eq_ignore_ascii_case(port)));
    if denied {
        with_in_use_hint(&error.description)
    } else {
        error.description
    }
}

fn with_in_use_hint(message: &str) -> String {
    format!(
        "{}. Another program may be using this port; close it there and try again.",
        message.trim_end_matches('.')
    )
}

/// Reads from a serial port. `Ok(0)` means the port is gone; with
/// `empty_is_normal` only after [`MAX_EMPTY_READS`] in a row. Cancel-safe: the
/// count is kept outside, and nothing is read before a pause.
async fn read_serial<S: AsyncRead + Unpin>(
    stream: &mut S,
    buf: &mut [u8],
    empty_reads: &mut u32,
    empty_is_normal: bool,
) -> io::Result<usize> {
    loop {
        let n = stream.read(buf).await?;
        if n > 0 {
            *empty_reads = 0;
            return Ok(n);
        }
        *empty_reads += 1;
        if !empty_is_normal || *empty_reads >= MAX_EMPTY_READS {
            return Ok(0);
        }
        sleep(EMPTY_READ_PAUSE).await;
    }
}

async fn resolve(host: &str, port: u16) -> Result<SocketAddr, OpenError> {
    tokio::net::lookup_host((host, port))
        .await
        .map_err(|_| OpenError::Resolve(format!("{host}:{port}")))?
        .next()
        .ok_or_else(|| OpenError::Resolve(format!("{host}:{port}")))
}

/// A UDP socket bound to an ephemeral port and connected to `host:port`.
pub async fn udp_connect(host: &str, port: u16) -> Result<UdpSocket, OpenError> {
    let addr = resolve(host, port).await?;
    let local: SocketAddr = if addr.is_ipv6() { "[::]:0" } else { "0.0.0.0:0" }
        .parse()
        .map_err(|_| OpenError::Resolve(host.to_owned()))?;
    let socket = UdpSocket::bind(local).await.map_err(io_err("bind UDP socket"))?;
    socket
        .connect(addr)
        .await
        .map_err(io_err(format!("connect UDP to {addr}")))?;
    Ok(socket)
}

/// Plays a `.tlog` back in real time (scaled by `speed`).
#[derive(Debug)]
pub struct Replay {
    reader: TlogReader<BufReader<std::fs::File>>,
    speed: f32,
    /// Log time and wall-clock time of the first record.
    origin: Option<(u64, Instant)>,
    /// A record read but not yet due; kept here so a cancelled `recv`
    /// loses nothing.
    pending: Option<TlogRecord>,
}

impl Replay {
    fn new(reader: BufReader<std::fs::File>, speed: f32) -> Self {
        let speed = if speed.is_finite() && speed > 0.0 {
            speed
        } else {
            1.0
        };
        Self {
            reader: TlogReader::new(reader),
            speed,
            origin: None,
            pending: None,
        }
    }

    async fn recv(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let record = match self.pending.take() {
            Some(record) => record,
            None => loop {
                match self.reader.next() {
                    None => return Ok(0),
                    Some(Ok(record)) => break record,
                    // Skip a corrupt record; a broken file ends iteration itself.
                    Some(Err(e)) => tracing::warn!(error = %e, "skipping bad tlog record"),
                }
            },
        };
        let (log_start, wall_start) = *self.origin.get_or_insert((record.unix_time_us, Instant::now()));
        let offset_us = record.unix_time_us.saturating_sub(log_start) as f64 / f64::from(self.speed);
        let due = wall_start + Duration::from_micros(offset_us as u64);
        self.pending = Some(record);
        sleep_until(due).await;
        let Some(record) = self.pending.take() else {
            return Ok(0);
        };
        let bytes = record.frame.bytes();
        let n = bytes.len().min(buf.len());
        buf[..n].copy_from_slice(&bytes[..n]);
        Ok(n)
    }
}

/// USB vendor ids of flight controllers that run ArduPilot.
const FLIGHT_CONTROLLER_VIDS: &[u16] = &[
    0x1209, // ArduPilot (pid.codes, ChibiOS builds)
    0x2DAE, // CubePilot / Hex
    0x26AC, // 3D Robotics / PX4 FMU bootloader IDs
    0x3162, // Holybro
];
/// STMicroelectronics virtual COM port, used by many smaller FCs (Matek, …).
const STM32_VCP: (u16, u16) = (0x0483, 0x5740);
/// USB-serial chips found in SiK/RFD900 radios and ELRS modules.
const RADIO_CHIPS: &[(u16, u16)] = &[
    (0x0403, 0x6001), // FTDI FT232R (RFD900, many SiK)
    (0x0403, 0x6015), // FTDI FT231X (3DR/Holybro SiK)
    (0x10C4, 0xEA60), // Silicon Labs CP210x
];
/// SiK firmware default air/serial baud.
pub const SIK_DEFAULT_BAUD: u32 = 57_600;
/// Usual baud for a flight controller's own USB port (ignored by USB CDC).
pub const USB_FC_BAUD: u32 = 115_200;

/// Lists serial ports with a guess of what is connected.
pub fn list_serial_ports() -> io::Result<Vec<SerialPortInfo>> {
    let ports = tokio_serial::available_ports().map_err(|e| io::Error::other(e.description))?;
    let mut out: Vec<SerialPortInfo> = ports
        .into_iter()
        .filter(|p| usable_port_name(&p.port_name))
        .map(|p| {
            let mut info = SerialPortInfo {
                name: p.port_name,
                usb_vid: None,
                usb_pid: None,
                manufacturer: None,
                product: None,
                serial_number: None,
                hint: None,
                suggested_baud: None,
            };
            if let SerialPortType::UsbPort(usb) = p.port_type {
                info.usb_vid = Some(usb.vid);
                info.usb_pid = Some(usb.pid);
                info.manufacturer = usb.manufacturer;
                info.product = usb.product;
                info.serial_number = usb.serial_number;
                info.hint = hint_for(usb.vid, usb.pid);
                info.suggested_baud = info.hint.map(|h| match h {
                    SerialPortHint::FlightController => USB_FC_BAUD,
                    SerialPortHint::TelemetryRadio => SIK_DEFAULT_BAUD,
                });
            }
            info
        })
        .collect();
    out.sort_by(|a, b| {
        a.hint
            .is_none()
            .cmp(&b.hint.is_none())
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(out)
}

/// Guesses the device type from its USB ids.
pub fn hint_for(vid: u16, pid: u16) -> Option<SerialPortHint> {
    if FLIGHT_CONTROLLER_VIDS.contains(&vid) || (vid, pid) == STM32_VCP {
        Some(SerialPortHint::FlightController)
    } else if RADIO_CHIPS.contains(&(vid, pid)) {
        Some(SerialPortHint::TelemetryRadio)
    } else {
        None
    }
}

/// Hides ports that are never a vehicle. On macOS each device appears twice;
/// only the `cu.*` "callout" device opens without waiting for carrier detect.
fn usable_port_name(name: &str) -> bool {
    !(name.starts_with("/dev/tty.")
        || name.contains("Bluetooth-Incoming-Port")
        || name.contains("debug-console")
        || name.contains("wlan-debug"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::{FrameHeader, encode};
    use crate::dialect::{MavMessage, SYSTEM_TIME_DATA};
    use crate::tlog::TlogWriter;
    use mavlink::MavlinkVersion;

    #[test]
    fn recognises_common_devices() {
        assert_eq!(hint_for(0x2DAE, 0x1016), Some(SerialPortHint::FlightController)); // CubeOrange
        assert_eq!(hint_for(0x1209, 0x5741), Some(SerialPortHint::FlightController));
        assert_eq!(hint_for(0x0403, 0x6015), Some(SerialPortHint::TelemetryRadio));
        assert_eq!(hint_for(0x0483, 0x5740), Some(SerialPortHint::FlightController));
        assert_eq!(hint_for(0x046D, 0xC52B), None); // a Logitech receiver
    }

    /// Ends every read at once: with the next of its chunks, or with nothing.
    struct Chunks(Vec<&'static [u8]>);

    impl AsyncRead for Chunks {
        fn poll_read(
            mut self: std::pin::Pin<&mut Self>,
            _: &mut std::task::Context<'_>,
            buf: &mut tokio::io::ReadBuf<'_>,
        ) -> std::task::Poll<io::Result<()>> {
            if !self.0.is_empty() {
                buf.put_slice(self.0.remove(0));
            }
            std::task::Poll::Ready(Ok(()))
        }
    }

    #[tokio::test(start_paused = true)]
    async fn empty_serial_reads_on_windows_do_not_end_the_link() {
        let mut port = Chunks(vec![b"ab", b"", b"", b"cd"]);
        let (mut buf, mut empty) = ([0; 8], 0);
        assert_eq!(
            read_serial(&mut port, &mut buf, &mut empty, true).await.unwrap(),
            2
        );
        assert_eq!(
            read_serial(&mut port, &mut buf, &mut empty, true).await.unwrap(),
            2
        );
        assert_eq!(&buf[..2], b"cd");
        assert_eq!(empty, 0, "bytes start the count again");
        // Nothing but empty reads: the port is given up, but not at once.
        let start = Instant::now();
        assert_eq!(
            read_serial(&mut port, &mut buf, &mut empty, true).await.unwrap(),
            0
        );
        assert!(start.elapsed() >= Duration::from_millis(1900));
    }

    #[test]
    fn a_denied_port_says_that_another_program_may_use_it() {
        assert_eq!(
            with_in_use_hint("Access is denied."),
            "Access is denied. Another program may be using this port; close it there and try again."
        );
    }

    #[tokio::test]
    async fn an_empty_serial_read_elsewhere_means_the_port_is_gone() {
        let mut port = Chunks(vec![b"", b"ab"]);
        assert_eq!(
            read_serial(&mut port, &mut [0; 8], &mut 0, false).await.unwrap(),
            0
        );
    }

    #[test]
    fn hides_duplicate_and_system_ports() {
        assert!(usable_port_name("/dev/cu.usbmodem1101"));
        assert!(usable_port_name("COM5"));
        assert!(usable_port_name("/dev/ttyACM0"));
        assert!(!usable_port_name("/dev/tty.usbmodem1101"));
        assert!(!usable_port_name("/dev/cu.Bluetooth-Incoming-Port"));
    }

    #[tokio::test]
    async fn tcp_transport_exchanges_bytes() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            sock.write_all(b"ping").await.unwrap();
            let mut buf = [0u8; 4];
            sock.read_exact(&mut buf).await.unwrap();
            buf
        });
        let mut t = Transport::open(&LinkConfig::Tcp {
            host: "127.0.0.1".into(),
            port,
        })
        .await
        .unwrap();
        let mut buf = [0u8; 16];
        let n = t.recv(&mut buf).await.unwrap();
        assert_eq!(&buf[..n], b"ping");
        t.send(b"pong").await.unwrap();
        assert_eq!(&server.await.unwrap(), b"pong");
    }

    #[tokio::test]
    async fn udp_listen_replies_to_the_sender() {
        let mut t = Transport::open(&LinkConfig::UdpListen {
            bind_host: "127.0.0.1".into(),
            port: 0,
        })
        .await
        .unwrap();
        let Transport::UdpListen { socket, .. } = &t else {
            unreachable!()
        };
        let port = socket.local_addr().unwrap().port();
        let vehicle = udp_connect("127.0.0.1", port).await.unwrap();
        // Before anyone has sent, there is nobody to reply to: no error.
        t.send(b"early").await.unwrap();
        vehicle.send(b"hello").await.unwrap();
        let mut buf = [0u8; 16];
        let n = t.recv(&mut buf).await.unwrap();
        assert_eq!(&buf[..n], b"hello");
        t.send(b"reply").await.unwrap();
        let n = vehicle.recv(&mut buf).await.unwrap();
        assert_eq!(&buf[..n], b"reply");
    }

    #[tokio::test(start_paused = true)]
    async fn replay_paces_frames_by_their_timestamps() {
        let dir = std::env::temp_dir().join(format!("gcs-proto-replay-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("two.tlog");
        let mut w = TlogWriter::new(std::fs::File::create(&path).unwrap());
        for (i, t_us) in [(0u8, 1_000_000u64), (1, 3_000_000)] {
            let msg = MavMessage::SYSTEM_TIME(SYSTEM_TIME_DATA {
                time_unix_usec: 0,
                time_boot_ms: 0,
            });
            w.write_frame(
                t_us,
                &encode(
                    FrameHeader {
                        system_id: 1,
                        component_id: 1,
                        sequence: i,
                    },
                    &msg,
                    MavlinkVersion::V2,
                ),
            )
            .unwrap();
        }
        w.flush().unwrap();
        drop(w);

        let config = LinkConfig::Replay {
            path: path.to_string_lossy().into_owned(),
            speed: 2.0,
        };
        let mut t = Transport::open(&config).await.unwrap();
        let mut buf = [0u8; 300];
        let start = Instant::now();
        assert!(t.recv(&mut buf).await.unwrap() > 0);
        assert!(t.recv(&mut buf).await.unwrap() > 0);
        // 2 s of log time at 2× speed.
        assert_eq!(start.elapsed().as_millis(), 1000);
        assert_eq!(t.recv(&mut buf).await.unwrap(), 0, "end of replay");
        std::fs::remove_dir_all(dir).ok();
    }
}
