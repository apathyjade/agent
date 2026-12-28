use async_trait::async_trait;

#[async_trait]
pub trait TransportRead: Send + 'static {
    async fn recv_line(&mut self) -> std::io::Result<Option<String>>;
}

#[async_trait]
pub trait TransportWrite: Send + 'static {
    async fn send_line(&mut self, line: String) -> std::io::Result<()>;
}

pub trait Transport: Send + 'static {
    type Read: TransportRead;
    type Write: TransportWrite;

    fn split(self) -> (Self::Read, Self::Write);
}
