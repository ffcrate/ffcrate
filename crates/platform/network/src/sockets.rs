//! Bounded worker-backed TCP and UDP sockets for native hosts.

use std::{
    io::{self, Read, Write},
    net::{SocketAddr, TcpStream, UdpSocket},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    thread::{self, Thread},
    time::Duration,
};

const MAX_DATAGRAM: usize = 65_507;
const MAX_FRAME: usize = 65_536;
const POLL: Duration = Duration::from_millis(12);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Protocol {
    Tcp,
    Udp,
}

#[derive(Clone, Copy, Debug)]
pub struct Retry {
    pub attempts: u16,
    pub initial: Duration,
    pub maximum: Duration,
}

impl Default for Retry {
    fn default() -> Self {
        Self {
            attempts: 0,
            initial: Duration::from_millis(250),
            maximum: Duration::from_secs(8),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SocketOptions {
    pub protocol: Protocol,
    pub remote: SocketAddr,
    pub local: Option<SocketAddr>,
    pub connect_timeout: Duration,
    pub retry: Retry,
    pub queue_capacity: usize,
}

impl SocketOptions {
    pub fn new(protocol: Protocol, remote: SocketAddr) -> Self {
        Self {
            protocol,
            remote,
            local: None,
            connect_timeout: Duration::from_secs(5),
            retry: Retry::default(),
            queue_capacity: 32,
        }
    }
}

#[derive(Debug)]
pub enum SocketEvent {
    Connected {
        local: SocketAddr,
        remote: SocketAddr,
    },
    Data(Vec<u8>),
    Disconnected {
        error: Option<io::Error>,
        retrying: bool,
    },
}

/// One connection and its ordered receive events. TCP `Data` values are byte chunks;
/// UDP values retain datagram boundaries. A retry opens a new connection.
/// The application owns acknowledgement and replay of writes across connections.
pub struct Socket {
    writes: SyncSender<(u32, Vec<u8>)>,
    events: Receiver<SocketEvent>,
    alive: Arc<AtomicBool>,
    connected: Arc<AtomicU32>,
    worker: Thread,
    max_write: usize,
}

impl Socket {
    pub fn open(options: SocketOptions) -> io::Result<Self> {
        if options.queue_capacity == 0
            || options.queue_capacity > 256
            || options.connect_timeout.is_zero()
            || options.connect_timeout > Duration::from_secs(120)
            || options.retry.initial.is_zero()
            || options.retry.maximum < options.retry.initial
            || (options.protocol == Protocol::Tcp && options.local.is_some())
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid socket options",
            ));
        }
        let capacity = options.queue_capacity;
        let (writes_tx, writes_rx) = mpsc::sync_channel(capacity);
        let (events_tx, events_rx) = mpsc::sync_channel(capacity);
        let alive = Arc::new(AtomicBool::new(true));
        let connected = Arc::new(AtomicU32::new(0));
        let stop = Arc::clone(&alive);
        let ready = Arc::clone(&connected);
        let worker = thread::Builder::new()
            .name("ffcrate-socket".into())
            .spawn(move || {
                run(options, &stop, &ready, &writes_rx, &events_tx);
            })?;
        Ok(Self {
            writes: writes_tx,
            events: events_rx,
            alive,
            connected,
            worker: worker.thread().clone(),
            max_write: if options.protocol == Protocol::Udp {
                MAX_DATAGRAM
            } else {
                MAX_FRAME
            },
        })
    }

    /// Adds one write to the bounded queue. `WouldBlock` means the caller can retry.
    pub fn send(&self, bytes: Vec<u8>) -> io::Result<()> {
        if bytes.len() > self.max_write {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "socket write exceeds its size limit",
            ));
        }
        let generation = self.connected.load(Ordering::Acquire);
        if generation == 0 {
            return Err(io::ErrorKind::NotConnected.into());
        }
        self.writes
            .try_send((generation, bytes))
            .map_err(|error| match error {
                TrySendError::Full(_) => io::ErrorKind::WouldBlock,
                TrySendError::Disconnected(_) => io::ErrorKind::BrokenPipe,
            })?;
        self.worker.unpark();
        Ok(())
    }

    pub fn events(&self) -> &Receiver<SocketEvent> {
        &self.events
    }

    pub fn close(&self) {
        self.alive.store(false, Ordering::Release);
        self.connected.store(0, Ordering::Release);
        self.worker.unpark();
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        self.close();
    }
}

enum Connection {
    Tcp(TcpStream),
    Udp(UdpSocket),
}

impl Connection {
    fn open(options: SocketOptions) -> io::Result<Self> {
        match options.protocol {
            Protocol::Tcp => {
                let socket = TcpStream::connect_timeout(&options.remote, options.connect_timeout)?;
                socket.set_nodelay(true)?;
                socket.set_nonblocking(true)?;
                Ok(Self::Tcp(socket))
            }
            Protocol::Udp => {
                let bind = options.local.unwrap_or_else(|| {
                    if options.remote.is_ipv4() {
                        SocketAddr::from(([0, 0, 0, 0], 0))
                    } else {
                        SocketAddr::from(([0; 8], 0))
                    }
                });
                let socket = UdpSocket::bind(bind)?;
                socket.connect(options.remote)?;
                socket.set_nonblocking(true)?;
                Ok(Self::Udp(socket))
            }
        }
    }

    fn local(&self) -> io::Result<SocketAddr> {
        match self {
            Self::Tcp(socket) => socket.local_addr(),
            Self::Udp(socket) => socket.local_addr(),
        }
    }

    fn send(&mut self, data: &[u8]) -> io::Result<usize> {
        match self {
            Self::Tcp(socket) => socket.write(data),
            Self::Udp(socket) => socket.send(data),
        }
    }

    fn receive(&mut self, data: &mut [u8]) -> io::Result<Option<usize>> {
        match self {
            Self::Tcp(socket) => socket
                .read(data)
                .map(|size| if size == 0 { None } else { Some(size) }),
            Self::Udp(socket) => socket.recv(data).map(Some),
        }
    }
}

fn run(
    options: SocketOptions,
    alive: &AtomicBool,
    connected: &AtomicU32,
    writes: &Receiver<(u32, Vec<u8>)>,
    events: &SyncSender<SocketEvent>,
) {
    let mut retries = options.retry.attempts;
    let mut generation = 0;
    let mut delay = options.retry.initial;
    while alive.load(Ordering::Acquire) {
        let result = Connection::open(options).and_then(|mut connection| {
            let local = connection.local()?;
            if !alive.load(Ordering::Acquire) {
                return Ok(());
            }
            generation += 1;
            connected.store(generation, Ordering::Release);
            emit(
                alive,
                events,
                SocketEvent::Connected {
                    local,
                    remote: options.remote,
                },
            );
            pump(&mut connection, alive, generation, writes, events)
        });
        connected.store(0, Ordering::Release);
        while writes.try_recv().is_ok() {}
        if !alive.load(Ordering::Acquire) {
            break;
        }
        let retrying = retries > 0;
        emit(
            alive,
            events,
            SocketEvent::Disconnected {
                error: result.err(),
                retrying,
            },
        );
        if !retrying {
            break;
        }
        retries -= 1;
        thread::park_timeout(delay);
        delay = delay.saturating_mul(2).min(options.retry.maximum);
    }
}

fn pump(
    connection: &mut Connection,
    alive: &AtomicBool,
    generation: u32,
    writes: &Receiver<(u32, Vec<u8>)>,
    events: &SyncSender<SocketEvent>,
) -> io::Result<()> {
    let mut inbound = vec![0; MAX_FRAME];
    let mut pending = None;
    let mut offset = 0;
    while alive.load(Ordering::Acquire) {
        if pending.is_none() {
            pending = writes
                .try_iter()
                .take(256)
                .find_map(|(id, data)| (id == generation).then_some(data));
            offset = 0;
        }
        let mut worked = false;
        if let Some(data) = &pending {
            match connection.send(&data[offset..]) {
                Ok(0) if offset != data.len() => return Err(io::ErrorKind::WriteZero.into()),
                Ok(sent) => {
                    offset += sent;
                    if offset == data.len() {
                        pending = None;
                    } else if matches!(connection, Connection::Udp(_)) {
                        return Err(io::ErrorKind::WriteZero.into());
                    }
                    worked = true;
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) => {}
                Err(error) => return Err(error),
            }
        }
        match connection.receive(&mut inbound) {
            Ok(None) => return Ok(()),
            Ok(Some(size)) => {
                emit(alive, events, SocketEvent::Data(inbound[..size].to_vec()));
                worked = true;
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) => {}
            Err(error) => return Err(error),
        }
        if !worked {
            thread::park_timeout(POLL);
        }
    }
    Ok(())
}

fn emit(alive: &AtomicBool, events: &SyncSender<SocketEvent>, mut event: SocketEvent) {
    while alive.load(Ordering::Acquire) {
        match events.try_send(event) {
            Ok(()) | Err(TrySendError::Disconnected(_)) => return,
            Err(TrySendError::Full(pending)) => {
                event = pending;
                thread::park_timeout(POLL);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn loopback_stream_and_datagram_preserve_their_transport_semantics() {
        let local = SocketAddr::from(([127, 0, 0, 1], 0));
        let listener = TcpListener::bind(local).unwrap();
        let options = SocketOptions::new(Protocol::Tcp, listener.local_addr().unwrap());
        let client = Socket::open(options).unwrap();
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let wait = || {
            client
                .events()
                .recv_timeout(Duration::from_secs(2))
                .unwrap()
        };
        assert!(matches!(wait(), SocketEvent::Connected { .. }));
        client.send(b"staged TCP".to_vec()).unwrap();
        let mut bytes = [0; 10];
        stream.read_exact(&mut bytes).unwrap();
        assert_eq!(&bytes, b"staged TCP");
        stream.write_all(b"echo").unwrap();
        let mut streamed = Vec::new();
        while streamed.len() < 4 {
            match wait() {
                SocketEvent::Data(chunk) => streamed.extend(chunk),
                event => panic!("{event:?}"),
            }
        }
        assert_eq!(streamed, b"echo");
        client.close();

        let server = UdpSocket::bind(local).unwrap();
        server
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let udp = Socket::open(SocketOptions::new(
            Protocol::Udp,
            server.local_addr().unwrap(),
        ))
        .unwrap();
        let wait = || udp.events().recv_timeout(Duration::from_secs(2)).unwrap();
        let SocketEvent::Connected { local, .. } = wait() else {
            panic!("UDP did not connect");
        };
        udp.send(vec![11, 0, 3]).unwrap();
        let (len, from) = server.recv_from(&mut bytes).unwrap();
        assert_eq!(from, local);
        assert_eq!(&bytes[..len], &[11, 0, 3]);
        server.send_to(&[255, 0], local).unwrap();
        server.send_to(&[8, 3, 4], local).unwrap();
        assert!(matches!(wait(), SocketEvent::Data(bytes) if bytes == [255, 0]));
        assert!(matches!(wait(), SocketEvent::Data(bytes) if bytes == [8, 3, 4]));
    }
}
