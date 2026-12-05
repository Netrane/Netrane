//! Async network primitives shared by future modules.
use crate::net::SocketTimeouts;
use crate::resources::{Budget, Permit};
use crate::statistics::{NetworkSnapshot, NetworkStats};
use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};
pub use tokio_util::sync::CancellationToken;

async fn bounded<T>(
    token: &CancellationToken,
    duration: Duration,
    operation: impl Future<Output = io::Result<T>>,
) -> io::Result<T> {
    tokio::select! {
        biased;
        _ = token.cancelled() => Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled")),
        result = tokio::time::timeout(duration, operation) => {
            result.map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "socket timeout"))?
        }
    }
}

#[derive(Clone)]
pub struct AsyncSocketManager {
    budget: Budget,
    token: CancellationToken,
    timeouts: SocketTimeouts,
    stats: NetworkStats,
}

impl AsyncSocketManager {
    pub fn new(
        budget: Budget,
        token: CancellationToken,
        timeouts: SocketTimeouts,
    ) -> io::Result<Self> {
        if timeouts.connect.is_zero() || timeouts.read.is_zero() || timeouts.write.is_zero() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "zero timeout"));
        }
        Ok(Self {
            budget,
            token,
            timeouts,
            stats: NetworkStats::default(),
        })
    }

    pub fn statistics(&self) -> NetworkSnapshot {
        self.stats.snapshot()
    }

    fn acquire(&self) -> io::Result<Permit> {
        if self.token.is_cancelled() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        self.budget
            .try_acquire()
            .ok_or_else(|| io::Error::new(io::ErrorKind::WouldBlock, "socket budget exhausted"))
    }

    pub async fn connect_tcp(&self, address: SocketAddr) -> io::Result<AsyncTcp> {
        let permit = self.acquire()?;
        let stream = bounded(
            &self.token,
            self.timeouts.connect,
            TcpStream::connect(address),
        )
        .await?;
        self.stats.tcp_opened();
        Ok(AsyncTcp {
            stream,
            token: self.token.clone(),
            timeouts: self.timeouts,
            stats: self.stats.clone(),
            _permit: permit,
        })
    }

    pub async fn bind_udp(&self, address: SocketAddr) -> io::Result<AsyncUdp> {
        let permit = self.acquire()?;
        let socket = bounded(&self.token, self.timeouts.connect, UdpSocket::bind(address)).await?;
        self.stats.udp_opened();
        Ok(AsyncUdp {
            socket,
            token: self.token.clone(),
            timeouts: self.timeouts,
            stats: self.stats.clone(),
            _permit: permit,
        })
    }
}

pub struct AsyncTcp {
    stream: TcpStream,
    token: CancellationToken,
    timeouts: SocketTimeouts,
    stats: NetworkStats,
    _permit: Permit,
}

impl AsyncTcp {
    pub async fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let bytes = bounded(&self.token, self.timeouts.read, self.stream.read(buffer)).await?;
        self.stats.read(bytes);
        Ok(bytes)
    }

    /// May write only part of the buffer. Callers must handle partial writes.
    pub async fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let bytes = bounded(&self.token, self.timeouts.write, self.stream.write(buffer)).await?;
        self.stats.written(bytes);
        Ok(bytes)
    }
}

pub struct AsyncUdp {
    socket: UdpSocket,
    token: CancellationToken,
    timeouts: SocketTimeouts,
    stats: NetworkStats,
    _permit: Permit,
}

impl AsyncUdp {
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    pub async fn recv_from(&self, buffer: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
        let result = bounded(
            &self.token,
            self.timeouts.read,
            self.socket.recv_from(buffer),
        )
        .await?;
        self.stats.read(result.0);
        Ok(result)
    }

    pub async fn send_to(&self, buffer: &[u8], target: SocketAddr) -> io::Result<usize> {
        let bytes = bounded(
            &self.token,
            self.timeouts.write,
            self.socket.send_to(buffer, target),
        )
        .await?;
        self.stats.written(bytes);
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn tcp_read_and_cancel_pending_read() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let budget = Budget::new(1);
        let token = CancellationToken::new();
        let manager =
            AsyncSocketManager::new(budget.clone(), token.clone(), SocketTimeouts::default())
                .unwrap();
        let mut connection = manager
            .connect_tcp(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (mut peer, _) = listener.accept().await.unwrap();
        peer.write_all(b"x").await.unwrap();
        let mut buffer = [0; 1];
        assert_eq!(connection.read(&mut buffer).await.unwrap(), 1);
        assert_eq!(&buffer, b"x");
        assert_eq!(connection.write(b"y").await.unwrap(), 1);
        assert_eq!(manager.statistics().tcp_opened, 1);
        assert_eq!(manager.statistics().bytes_read, 1);
        assert_eq!(manager.statistics().bytes_written, 1);
        let read = connection.read(&mut buffer);
        tokio::pin!(read);
        tokio::select! {
            biased;
            result = &mut read => panic!("read completed early: {result:?}"),
            _ = tokio::task::yield_now() => {}
        }
        token.cancel();
        assert_eq!(read.await.unwrap_err().kind(), io::ErrorKind::Interrupted);
        assert_eq!(budget.active(), 1);
    }

    #[tokio::test]
    async fn udp_exchange_and_budget_release() {
        let budget = Budget::new(2);
        let manager = AsyncSocketManager::new(
            budget.clone(),
            CancellationToken::new(),
            SocketTimeouts::default(),
        )
        .unwrap();
        let address = "127.0.0.1:0".parse().unwrap();
        let sender = manager.bind_udp(address).await.unwrap();
        let receiver = manager.bind_udp(address).await.unwrap();
        assert_eq!(
            sender
                .send_to(b"x", receiver.local_addr().unwrap())
                .await
                .unwrap(),
            1
        );
        let mut buffer = [0; 1];
        assert_eq!(receiver.recv_from(&mut buffer).await.unwrap().0, 1);
        assert_eq!(&buffer, b"x");
        assert!(manager.bind_udp(address).await.is_err());
        drop(sender);
        drop(receiver);
        assert_eq!(budget.active(), 0);
        assert_eq!(
            manager.statistics(),
            NetworkSnapshot {
                udp_opened: 2,
                bytes_read: 1,
                bytes_written: 1,
                ..NetworkSnapshot::default()
            }
        );
    }

    #[tokio::test]
    async fn ipv6_loopback_if_available() {
        let listener = match TcpListener::bind("[::1]:0").await {
            Ok(listener) => listener,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::AddrNotAvailable | io::ErrorKind::Unsupported
                ) =>
            {
                return;
            }
            Err(error) => panic!("IPv6 bind failed: {error}"),
        };
        let manager = AsyncSocketManager::new(
            Budget::new(1),
            CancellationToken::new(),
            SocketTimeouts::default(),
        )
        .unwrap();
        let mut connection = manager
            .connect_tcp(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (mut peer, _) = listener.accept().await.unwrap();
        peer.write_all(b"6").await.unwrap();
        let mut buffer = [0; 1];
        assert_eq!(connection.read(&mut buffer).await.unwrap(), 1);
        assert_eq!(&buffer, b"6");
    }

    #[tokio::test]
    async fn pending_udp_read_times_out() {
        let manager = AsyncSocketManager::new(
            Budget::new(1),
            CancellationToken::new(),
            SocketTimeouts {
                read: Duration::from_millis(20),
                ..SocketTimeouts::default()
            },
        )
        .unwrap();
        let receiver = manager
            .bind_udp("127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        assert_eq!(
            receiver.recv_from(&mut [0; 1]).await.unwrap_err().kind(),
            io::ErrorKind::TimedOut
        );
    }

    #[tokio::test]
    async fn cancelled_manager_refuses_new_connections() {
        let token = CancellationToken::new();
        let budget = Budget::new(1);
        let manager =
            AsyncSocketManager::new(budget.clone(), token.clone(), SocketTimeouts::default())
                .unwrap();
        token.cancel();
        assert_eq!(
            manager
                .connect_tcp("127.0.0.1:1".parse().unwrap())
                .await
                .err()
                .unwrap()
                .kind(),
            io::ErrorKind::Interrupted
        );
        assert_eq!(budget.active(), 0);
    }
}
