//! A device that no console of the home knows, which speaks their protocol.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use bathynomos_peer::{
    Access, PORT, PublicKey, SecretKey, Standing, Transport, TransportError, Use,
};
use tokio::time::timeout;

const ANSWER_TIMEOUT: Duration = Duration::from_secs(30);

/// It takes any device for one of its home.
struct Trusting;

impl Access for Trusting {
    fn standing(&self, _: &PublicKey) -> Standing {
        Standing::Known
    }

    fn is_pairing(&self) -> bool {
        false
    }
}

/// Checks that the console at `address` answers a stranger, and refuses it.
pub fn ensure_refused(address: IpAddr) -> Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("starting the stranger")?;
    let answer = runtime
        .block_on(async { timeout(ANSWER_TIMEOUT, call(SocketAddr::new(address, PORT))).await });
    match answer.context("the console did not refuse a stranger in time")?? {
        TransportError::Refused => {
            println!("the console at {address} refused a stranger");
            Ok(())
        }
        error => bail!("the console at {address} did not refuse a stranger: {error}"),
    }
}

/// Why the connection to the device at `address` ended.
async fn call(address: SocketAddr) -> Result<TransportError> {
    let here = SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0));
    let transport = Transport::open_at(&SecretKey::generate()?, Arc::new(Trusting), here, &[])?;
    Ok(match transport.connect(address, Use::Exchange).await {
        Ok(connection) => connection.closed().await,
        Err(error) => error,
    })
}
