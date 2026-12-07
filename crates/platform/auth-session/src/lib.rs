//! External browser authorization with PKCE S256 and one-time durable state.
use ffcrate_secrets::Secrets;
use ffcrate_storage::{Durability, Options, SharedStore, Value};
use std::{
    fmt, io,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const PENDING: &str = "oauth-pending-v1";

#[derive(Debug)]
pub enum Error {
    Configuration,
    Pending,
    InvalidCallback,
    Expired,
    Storage(io::Error),
    Secret(ffcrate_secrets::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Configuration => out.write_str("invalid OAuth client configuration"),
            Self::Pending => out.write_str("an authorization session is already pending"),
            Self::InvalidCallback => {
                out.write_str("authorization callback does not match the pending session")
            }
            Self::Expired => out.write_str("authorization session has expired"),
            Self::Storage(error) => write!(out, "could not save authorization state ({error})"),
            Self::Secret(error) => write!(out, "could not access the verifier ({error})"),
        }
    }
}
impl std::error::Error for Error {}

#[derive(Clone, Debug)]
pub struct Client {
    pub authorization_endpoint: String,
    pub client_id: String,
    pub redirect_uri: String,
    pub scopes: Vec<String>,
}

impl Client {
    fn validate(&self) -> Result<(), Error> {
        let endpoint = self
            .authorization_endpoint
            .strip_prefix("https://")
            .ok_or(Error::Configuration)?;
        let authority = endpoint.split('/').next().unwrap_or("");
        let (scheme, destination) = self
            .redirect_uri
            .split_once(':')
            .ok_or(Error::Configuration)?;
        let scheme_valid = scheme
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphabetic)
            && scheme
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"+.-".contains(&byte));
        if !valid(&self.authorization_endpoint)
            || authority.is_empty()
            || authority.contains(['@', '%'])
            || self.authorization_endpoint.contains(['?', '#', '\\'])
            || !scheme_valid
            || scheme.eq_ignore_ascii_case("http")
            || destination.is_empty()
            || !valid(&self.redirect_uri)
            || self.redirect_uri.contains(['?', '#', '\\'])
            || self.client_id.is_empty()
            || self.client_id.len() > 512
            || self.client_id.chars().any(char::is_control)
            || self.scopes.len() > 32
            || self.scopes.iter().any(|scope| !valid(scope))
        {
            return Err(Error::Configuration);
        }
        Ok(())
    }

    fn fingerprint(&self) -> String {
        base64(&ffcrate_crypto::sha256(
            format!(
                "{}\0{}\0{}",
                self.authorization_endpoint, self.client_id, self.redirect_uri
            )
            .as_bytes(),
        ))
    }
}

pub struct Session {
    /// Open using the system browser and route the registered callback back into the app.
    pub authorization_url: String,
    /// Store this attempt ID in the UI if it offers cancellation.
    pub id: String,
}

pub enum Completion {
    Code(Code),
    Denied(String),
}

/// Short-lived values for the application's code exchange. This type omits
/// Debug to keep OAuth codes and verifiers out of diagnostic logs.
pub struct Code {
    pub authorization_code: String,
    pub verifier: String,
}

impl Code {
    pub fn exchange_form(&self, client: &Client) -> String {
        form([
            ("grant_type", "authorization_code"),
            ("client_id", client.client_id.as_str()),
            ("redirect_uri", client.redirect_uri.as_str()),
            ("code", self.authorization_code.as_str()),
            ("code_verifier", self.verifier.as_str()),
        ])
    }
}

/// A pending-session slot in the app's private directory, serialized across
/// processes. The verifier lives in the platform keychain or credential store.
pub struct Sessions {
    state: SharedStore,
    keys: Secrets,
}

impl Sessions {
    pub fn new(path: impl Into<PathBuf>, application: &str) -> Result<Self, Error> {
        let keys = Secrets::new(format!("{application}.oauth")).map_err(Error::Secret)?;
        let state = SharedStore::new(
            path,
            Options {
                durability: Durability::Sync,
                ..Options::default()
            },
        );
        Ok(Self { state, keys })
    }

    pub fn begin(&self, client: &Client, lifetime: Duration) -> Result<Session, Error> {
        client.validate()?;
        if lifetime.is_zero() || lifetime > Duration::from_secs(30 * 60) {
            return Err(Error::Configuration);
        }
        let mut random = [0; 64];
        ffcrate_crypto::secure_random(&mut random).map_err(Error::Storage)?;
        let id = base64(&random[..32]);
        let verifier = base64(&random[32..]);
        random.fill(0);
        let challenge = base64(&ffcrate_crypto::sha256(verifier.as_bytes()));
        let now = now()?;
        let expires = now.saturating_add(lifetime.as_secs().max(1));
        let record = format!("{id}\n{expires}\n{}", client.fingerprint());
        self.state
            .with(|store| {
                if let Some((old, deadline, _)) = record_at(store) {
                    if deadline > now {
                        return Ok(Err(Error::Pending));
                    }
                    let _ = self.keys.remove(old);
                }
                if let Err(error) = self.keys.set(&id, verifier.as_bytes()) {
                    return Ok(Err(Error::Secret(error)));
                }
                if let Err(error) = store.set(PENDING, Value::Text(&record)) {
                    let _ = self.keys.remove(&id);
                    return Err(error);
                }
                Ok(Ok(()))
            })
            .map_err(Error::Storage)??;
        let scope = client.scopes.join(" ");
        let query = form([
            ("response_type", "code"),
            ("client_id", client.client_id.as_str()),
            ("redirect_uri", client.redirect_uri.as_str()),
            ("scope", scope.as_str()),
            ("state", id.as_str()),
            ("code_challenge", challenge.as_str()),
            ("code_challenge_method", "S256"),
        ]);
        Ok(Session {
            authorization_url: format!("{}?{query}", client.authorization_endpoint),
            id,
        })
    }

    pub fn cancel(&self, id: &str) -> Result<bool, Error> {
        self.state
            .with(|store| {
                if !record_at(store).is_some_and(|(current, _, _)| current == id) {
                    return Ok(false);
                }
                let removed = store.remove(PENDING)?;
                let _ = self.keys.remove(id);
                Ok(removed)
            })
            .map_err(Error::Storage)
    }

    pub fn complete(&self, client: &Client, callback: &str) -> Result<Completion, Error> {
        client.validate()?;
        let resume = Callback::parse(&client.redirect_uri, callback)?;
        let now = now()?;
        let owner = client.fingerprint();
        self.state
            .with(|store| {
                let result = match record_at(store) {
                    Some((id, _, fingerprint)) if id == resume.state && fingerprint == owner => {
                        if record_at(store).is_some_and(|(_, expires, _)| expires <= now) {
                            store.remove(PENDING)?;
                            let _ = self.keys.remove(&resume.state);
                            return Ok(Err(Error::Expired));
                        }
                        if let Some(reason) = resume.error {
                            Completion::Denied(reason)
                        } else {
                            match self.keys.get(&resume.state, "Complete authorization") {
                                Ok(Some(bytes)) => {
                                    let verifier = String::from_utf8(bytes)
                                        .map_err(|_| io::Error::other("invalid stored verifier"))?;
                                    Completion::Code(Code {
                                        authorization_code: resume.code.unwrap_or_default(),
                                        verifier,
                                    })
                                }
                                Ok(None) => return Ok(Err(Error::InvalidCallback)),
                                Err(error) => return Ok(Err(Error::Secret(error))),
                            }
                        }
                    }
                    _ => return Ok(Err(Error::InvalidCallback)),
                };
                // Commit consumption before returning the code, including after a cold start.
                store.remove(PENDING)?;
                let _ = self.keys.remove(&resume.state);
                Ok(Ok(result))
            })
            .map_err(Error::Storage)?
    }
}

fn record_at(store: &ffcrate_storage::Store) -> Option<(&str, u64, &str)> {
    let Value::Text(value) = store.get(PENDING)? else {
        return None;
    };
    let mut fields = value.split('\n');
    let id = fields.next()?;
    let deadline = fields.next()?.parse().ok()?;
    Some((id, deadline, fields.next()?))
}

struct Callback {
    state: String,
    code: Option<String>,
    error: Option<String>,
}

impl Callback {
    fn parse(expected: &str, address: &str) -> Result<Self, Error> {
        if !valid(address) || address.contains('#') {
            return Err(Error::InvalidCallback);
        }
        let (route, query) = address.split_once('?').ok_or(Error::InvalidCallback)?;
        if route != expected {
            return Err(Error::InvalidCallback);
        }
        let (mut state, mut code, mut error) = (None, None, None);
        for field in query.split('&') {
            let (key, value) = field.split_once('=').ok_or(Error::InvalidCallback)?;
            let slot = match decode(key)?.as_str() {
                "state" => &mut state,
                "code" => &mut code,
                "error" => &mut error,
                _ => continue,
            };
            let value = decode(value)?;
            if value.is_empty()
                || value.len() > 2048
                || value.chars().any(char::is_control)
                || slot.replace(value).is_some()
            {
                return Err(Error::InvalidCallback);
            }
        }
        if code.is_some() == error.is_some() {
            return Err(Error::InvalidCallback);
        }
        Ok(Self {
            state: state.ok_or(Error::InvalidCallback)?,
            code,
            error,
        })
    }
}

fn now() -> Result<u64, Error> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|error| Error::Storage(io::Error::other(error)))
}
fn valid(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 8192
        && !value
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
}

fn form<const N: usize>(fields: [(&str, &str); N]) -> String {
    fn escaped(value: &str) -> String {
        use fmt::Write;
        let mut output = String::new();
        for byte in value.bytes() {
            if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
                output.push(byte as char);
            } else {
                write!(output, "%{byte:02X}").unwrap();
            }
        }
        output
    }
    fields
        .into_iter()
        .map(|(key, value)| format!("{key}={}", escaped(value)))
        .collect::<Vec<_>>()
        .join("&")
}

fn decode(value: &str) -> Result<String, Error> {
    let mut bytes = value.bytes();
    let mut output = Vec::new();
    while let Some(byte) = bytes.next() {
        match byte {
            b'+' => output.push(b' '),
            b'%' => {
                let mut digit = || {
                    bytes
                        .next()
                        .and_then(|byte| (byte as char).to_digit(16))
                        .ok_or(Error::InvalidCallback)
                };
                output.push((digit()? * 16 + digit()?) as u8);
            }
            _ => output.push(byte),
        }
    }
    String::from_utf8(output).map_err(|_| Error::InvalidCallback)
}

fn base64(bytes: &[u8]) -> String {
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut text = String::new();
    for pair in bytes.chunks(3) {
        let a = usize::from(pair[0]);
        let b = usize::from(*pair.get(1).unwrap_or(&0));
        let c = usize::from(*pair.get(2).unwrap_or(&0));
        text.push(alphabet[a >> 2] as char);
        text.push(alphabet[(a & 3) << 4 | b >> 4] as char);
        if pair.len() > 1 {
            text.push(alphabet[(b & 15) << 2 | c >> 6] as char);
        }
        if pair.len() > 2 {
            text.push(alphabet[c & 63] as char);
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pkce_rfc_vector_and_exact_callback() {
        let verifier = b"dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            base64(&ffcrate_crypto::sha256(verifier)),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        let uri = "dev.example.app:/oauth";
        assert!(Callback::parse(uri, "dev.example.app:/oauth?state=nonce&code=sample").is_ok());
        assert!(Callback::parse(uri, "dev.example.app:/oauth2?state=nonce&code=sample").is_err());
        assert!(
            Callback::parse(
                uri,
                "dev.example.app:/oauth?state=nonce&%73tate=other&code=sample"
            )
            .is_err()
        );
    }
}
