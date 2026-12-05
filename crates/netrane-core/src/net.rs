use crate::cancellation::Cancellation;
use crate::resources::{Budget, Permit};
use std::io;
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::time::Duration;

#[derive(Debug, Clone, Copy)]
pub struct SocketTimeouts {
    pub connect: Duration,
    pub read: Duration,
    pub write: Duration,
}

impl Default for SocketTimeouts {
    fn default() -> Self {
        Self {
            connect: Duration::from_secs(5),
            read: Duration::from_secs(30),
            write: Duration::from_secs(30),
        }
    }
}

impl SocketTimeouts {
    fn validate(self) -> io::Result<()> {
        if self.connect.is_zero() || self.read.is_zero() || self.write.is_zero() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "socket timeouts must be positive",
            ));
        }
        Ok(())
    }
}

pub struct ManagedTcp {
    stream: TcpStream,
    _permit: Permit,
}

impl ManagedTcp {
    pub fn stream(&mut self) -> &mut TcpStream {
        &mut self.stream
    }
}

pub struct ManagedUdp {
    socket: UdpSocket,
    _permit: Permit,
}

impl ManagedUdp {
    pub fn socket(&mut self) -> &mut UdpSocket {
        &mut self.socket
    }
}

#[derive(Clone)]
pub struct SocketManager {
    budget: Budget,
    cancellation: Cancellation,
    timeouts: SocketTimeouts,
}

impl SocketManager {
    pub fn new(
        budget: Budget,
        cancellation: Cancellation,
        timeouts: SocketTimeouts,
    ) -> io::Result<Self> {
        timeouts.validate()?;
        Ok(Self {
            budget,
            cancellation,
            timeouts,
        })
    }

    fn check_cancelled(&self) -> io::Result<()> {
        if self.cancellation.is_cancelled() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "socket operation cancelled",
            ));
        }
        Ok(())
    }

    fn acquire(&self) -> io::Result<Permit> {
        self.check_cancelled()?;
        self.budget
            .try_acquire()
            .ok_or_else(|| io::Error::new(io::ErrorKind::WouldBlock, "socket budget exhausted"))
    }

    /// Connects to an explicit address. Cancellation is checked before and after
    /// the blocking connection attempt, which is bounded by the connect timeout.
    pub fn connect_tcp(&self, address: SocketAddr) -> io::Result<ManagedTcp> {
        let permit = self.acquire()?;
        let stream = TcpStream::connect_timeout(&address, self.timeouts.connect)?;
        stream.set_read_timeout(Some(self.timeouts.read))?;
        stream.set_write_timeout(Some(self.timeouts.write))?;
        self.check_cancelled()?;
        Ok(ManagedTcp {
            stream,
            _permit: permit,
        })
    }

    pub fn bind_udp(&self, address: SocketAddr) -> io::Result<ManagedUdp> {
        let permit = self.acquire()?;
        let socket = UdpSocket::bind(address)?;
        socket.set_read_timeout(Some(self.timeouts.read))?;
        socket.set_write_timeout(Some(self.timeouts.write))?;
        self.check_cancelled()?;
        Ok(ManagedUdp {
            socket,
            _permit: permit,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn manager(budget: Budget, cancellation: Cancellation) -> SocketManager {
        SocketManager::new(budget, cancellation, SocketTimeouts::default()).unwrap()
    }

    #[test]
    fn tcp_loopback_and_resource_release() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let budget = Budget::new(1);
        let manager = manager(budget.clone(), Cancellation::default());
        let mut connection = manager.connect_tcp(address).unwrap();
        let (mut peer, _) = listener.accept().unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        connection.stream().write_all(b"test").unwrap();
        let mut bytes = [0; 4];
        peer.read_exact(&mut bytes).unwrap();
        assert_eq!(&bytes, b"test");
        assert_eq!(budget.active(), 1);
        assert_eq!(
            manager.connect_tcp(address).err().unwrap().kind(),
            io::ErrorKind::WouldBlock
        );
        drop(connection);
        assert_eq!(budget.active(), 0);
    }

    #[test]
    fn udp_loopback_shares_budget() {
        let budget = Budget::new(2);
        let manager = manager(budget.clone(), Cancellation::default());
        let address = "127.0.0.1:0".parse().unwrap();
        let mut sender = manager.bind_udp(address).unwrap();
        let mut receiver = manager.bind_udp(address).unwrap();
        let target = receiver.socket().local_addr().unwrap();
        sender.socket().send_to(b"test", target).unwrap();
        let mut bytes = [0; 4];
        let (length, _) = receiver.socket().recv_from(&mut bytes).unwrap();
        assert_eq!(length, 4);
        assert_eq!(&bytes, b"test");
        assert_eq!(budget.active(), 2);
        drop(sender);
        drop(receiver);
        assert_eq!(budget.active(), 0);
    }

    #[test]
    fn cancelled_manager_refuses_new_sockets() {
        let budget = Budget::new(1);
        let cancellation = Cancellation::default();
        let manager = manager(budget.clone(), cancellation.clone());
        cancellation.cancel();
        let address = "127.0.0.1:0".parse().unwrap();
        assert_eq!(
            manager.bind_udp(address).err().unwrap().kind(),
            io::ErrorKind::Interrupted
        );
        assert_eq!(budget.active(), 0);
    }

    #[test]
    fn zero_timeout_is_rejected() {
        let timeouts = SocketTimeouts {
            connect: Duration::ZERO,
            ..SocketTimeouts::default()
        };
        assert!(
            SocketManager::new(Budget::new(1), Cancellation::default(), timeouts).is_err()
        );
    }

    #[test]
    fn failed_bind_releases_permit() {
        let budget = Budget::new(2);
        let manager = manager(budget.clone(), Cancellation::default());
        let mut first = manager.bind_udp("127.0.0.1:0".parse().unwrap()).unwrap();
        let address = first.socket().local_addr().unwrap();
        assert!(manager.bind_udp(address).is_err());
        assert_eq!(budget.active(), 1);
    }
}
