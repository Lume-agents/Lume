use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::Serialize;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use sysinfo::System;

use crate::{
    domain::{MobileScope, PairedDevice},
    protocol::PROTOCOL_VERSION,
    state::{now_millis, AppState},
};

const PAIRING_TTL_MS: i64 = 5 * 60 * 1_000;
const MAX_PAIRING_ATTEMPTS: u8 = 5;
const REQUEST_TTL_MS: i64 = 60 * 1_000;
const MOBILE_WEB_URL: &str = "https://lume-agents.github.io/Lume/";

#[derive(Clone, Debug)]
struct PairingSession {
    code_hash: [u8; 32],
    relay_secret: String,
    expires_at: i64,
    failed_attempts: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MobileRelayConfig {
    pub relay_url: String,
    pub room: String,
}

type RelayAuthorizeCallback = Arc<dyn Fn(String) + Send + Sync>;
type RelayRevokeKeyCallback = Arc<dyn Fn(String) + Send + Sync>;

#[derive(Clone, Default)]
pub struct MobileGateway {
    pairing: Arc<Mutex<Option<PairingSession>>>,
    pairing_base_url: Arc<Mutex<Option<String>>>,
    desktop_id: Arc<Mutex<String>>,
    relay_config: Arc<Mutex<Option<MobileRelayConfig>>>,
    relay_authorize: Arc<Mutex<Option<RelayAuthorizeCallback>>>,
    relay_revoke_key: Arc<Mutex<Option<RelayRevokeKeyCallback>>>,
    request_nonces: Arc<Mutex<HashMap<String, i64>>>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingOffer {
    pub protocol_version: u16,
    pub desktop_id: String,
    pub code: String,
    pub expires_at: i64,
    pub payload: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relay_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relay_room: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingCredentials {
    pub protocol_version: u16,
    pub desktop_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub desktop_name: Option<String>,
    pub token: String,
    pub device: PairedDevice,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relay: Option<MobileRelayConfig>,
}

pub fn local_desktop_name() -> Option<String> {
    let raw = System::host_name()?;
    let trimmed = raw.trim().trim_end_matches(".local").trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("unknown") || trimmed.eq_ignore_ascii_case("localhost") {
        return None;
    }
    Some(trimmed.chars().take(64).collect())
}

impl MobileGateway {
    pub fn set_pairing_base_url(&self, value: String) {
        if let Ok(mut url) = self.pairing_base_url.lock() {
            *url = Some(value);
        }
    }

    pub fn set_desktop_id(&self, value: String) {
        if let Ok(mut desktop_id) = self.desktop_id.lock() {
            *desktop_id = value;
        }
    }

    pub fn desktop_id(&self) -> String {
        self.desktop_id
            .lock()
            .map(|value| value.clone())
            .unwrap_or_default()
    }

    pub fn set_relay_config(&self, value: Option<MobileRelayConfig>) {
        if let Ok(mut config) = self.relay_config.lock() {
            *config = value;
        }
    }

    pub fn relay_config(&self) -> Option<MobileRelayConfig> {
        self.relay_config.lock().ok().and_then(|value| value.clone())
    }

    pub fn set_relay_authorize_hook(&self, hook: Option<RelayAuthorizeCallback>) {
        if let Ok(mut slot) = self.relay_authorize.lock() {
            *slot = hook;
        }
    }

    pub fn notify_relay_authorize(&self, public_key: &str) {
        if let Ok(slot) = self.relay_authorize.lock() {
            if let Some(callback) = slot.as_ref() {
                callback(public_key.to_string());
            }
        }
    }

    pub fn set_relay_revoke_key_hook(&self, hook: Option<RelayRevokeKeyCallback>) {
        if let Ok(mut slot) = self.relay_revoke_key.lock() {
            *slot = hook;
        }
    }

    pub fn notify_relay_revoke_key(&self, public_key: &str) {
        if let Ok(slot) = self.relay_revoke_key.lock() {
            if let Some(callback) = slot.as_ref() {
                callback(public_key.to_string());
            }
        }
    }

    pub fn active_relay_pairing_offer(&self) -> Option<(String, u64)> {
        let mut pairing = self.pairing.lock().ok()?;
        let active = pairing.as_ref()?;
        let remaining_ms = active.expires_at.saturating_sub(now_millis());
        if remaining_ms <= 0 {
            *pairing = None;
            return None;
        }
        let ttl_seconds = ((remaining_ms + 999) / 1000).clamp(1, 600) as u64;
        Some((active.relay_secret.clone(), ttl_seconds))
    }

    pub fn begin_pairing(&self) -> Result<PairingOffer, String> {
        let code = random_secret(18)?;
        let expires_at = now_millis() + PAIRING_TTL_MS;
        let session = PairingSession {
            code_hash: digest(&code),
            relay_secret: relay_pairing_secret(&code),
            expires_at,
            failed_attempts: 0,
        };
        *self
            .pairing
            .lock()
            .map_err(|_| "Não foi possível iniciar o pareamento".to_string())? = Some(session);
        let base_url = self
            .pairing_base_url
            .lock()
            .ok()
            .and_then(|value| value.clone());
        let relay = self.relay_config();
        let desktop_id = self.desktop_id();
        let (payload, relay_url, relay_room) = if let Some(relay) = relay {
            let mut params = Vec::new();
            if let Some(base) = base_url
                .as_deref()
                .filter(|value| value.starts_with("http://"))
            {
                params.push(format!("gateway={}", encode_query_value(base)));
            }
            params.push(format!("relay={}", encode_query_value(&relay.relay_url)));
            params.push(format!("room={}", encode_query_value(&relay.room)));
            params.push(format!("code={code}"));
            (
                format!("{MOBILE_WEB_URL}#{}", params.join("&")),
                Some(relay.relay_url),
                Some(relay.room),
            )
        } else {
            let base_url =
                base_url.ok_or_else(|| "O gateway mobile seguro não está disponível".to_string())?;
            let mobile_web_url = if base_url.starts_with("http://") {
                format!("{}/", base_url.trim_end_matches('/'))
            } else {
                MOBILE_WEB_URL.to_string()
            };
            (
                format!(
                    "{mobile_web_url}#gateway={}&code={code}",
                    encode_query_value(&base_url),
                ),
                None,
                None,
            )
        };
        Ok(PairingOffer {
            protocol_version: PROTOCOL_VERSION,
            payload,
            desktop_id,
            code,
            expires_at,
            relay_url,
            relay_room,
        })
    }

    pub fn complete_pairing(
        &self,
        state: &AppState,
        code: &str,
        device_name: &str,
    ) -> Result<PairingCredentials, String> {
        self.complete_pairing_with_key(state, &digest(code), device_name)
    }

    pub fn active_pairing_key(&self) -> Result<[u8; 32], String> {
        let mut pairing = self
            .pairing
            .lock()
            .map_err(|_| "Não foi possível validar o pareamento".to_string())?;
        let Some(active) = pairing.as_ref() else {
            return Err(
                "O pareamento não está ativo. Gere um novo QR Code no Lume Desktop.".into(),
            );
        };
        if active.expires_at < now_millis() {
            *pairing = None;
            return Err(
                "O código de pareamento expirou. Gere um novo QR Code no Lume Desktop.".into(),
            );
        }
        Ok(active.code_hash)
    }

    /// Count a failed encrypted request only against the offer that supplied
    /// its key; a newer QR code must survive an older in-flight request.
    pub(crate) fn record_failed_encrypted_pairing(&self, key: &[u8; 32]) -> Result<(), String> {
        let mut pairing = self
            .pairing
            .lock()
            .map_err(|_| "Não foi possível validar o pareamento".to_string())?;
        if let Some(active) = pairing.as_mut() {
            if active.code_hash.ct_eq(key).unwrap_u8() == 1 {
                active.failed_attempts = active.failed_attempts.saturating_add(1);
                if active.failed_attempts >= MAX_PAIRING_ATTEMPTS {
                    *pairing = None;
                }
            }
        }
        Ok(())
    }

    pub fn complete_pairing_with_key(
        &self,
        state: &AppState,
        key: &[u8; 32],
        device_name: &str,
    ) -> Result<PairingCredentials, String> {
        let name = device_name.trim();
        if name.is_empty() {
            return Err("Informe um nome para o dispositivo".into());
        }
        if name.chars().count() > 80 {
            return Err("O nome do dispositivo é muito longo".into());
        }
        let mut pairing = self
            .pairing
            .lock()
            .map_err(|_| "Não foi possível validar o pareamento".to_string())?;
        let Some(active) = pairing.as_mut() else {
            return Err(
                "O pareamento não está ativo. Gere um novo QR Code no Lume Desktop.".into(),
            );
        };
        if active.expires_at < now_millis() {
            *pairing = None;
            return Err(
                "O código de pareamento expirou. Gere um novo QR Code no Lume Desktop.".into(),
            );
        }
        if active.code_hash.ct_eq(key).unwrap_u8() != 1 {
            active.failed_attempts = active.failed_attempts.saturating_add(1);
            if active.failed_attempts >= MAX_PAIRING_ATTEMPTS {
                *pairing = None;
            }
            return Err("Código de pareamento inválido".into());
        }
        *pairing = None;
        drop(pairing);

        let token = random_secret(32)?;
        let id = random_secret(12)?;
        let device = PairedDevice {
            id,
            name: name.to_string(),
            created_at: now_millis(),
            last_seen_at: None,
            scopes: vec![MobileScope::Monitor],
        };
        state.save_mobile_device(&device, &hex_digest(&token))?;
        Ok(PairingCredentials {
            protocol_version: PROTOCOL_VERSION,
            desktop_id: self.desktop_id(),
            desktop_name: local_desktop_name(),
            token,
            device,
            relay: self.relay_config(),
        })
    }

    pub fn authenticate(
        &self,
        state: &AppState,
        token: &str,
    ) -> Result<Option<PairedDevice>, String> {
        if token.len() > 256 || token.trim().is_empty() {
            return Ok(None);
        }
        state.authenticate_mobile_device(&hex_digest(token))
    }

    pub fn authenticate_encrypted(
        &self,
        state: &AppState,
        device_id: &str,
    ) -> Result<Option<(PairedDevice, [u8; 32])>, String> {
        if device_id.len() > 128 || device_id.trim().is_empty() {
            return Ok(None);
        }
        state
            .mobile_device_with_token_hash(device_id)?
            .map(|(device, token_hash)| decode_hex_key(&token_hash).map(|key| (device, key)))
            .transpose()
    }

    /// Whether a device that connected a while ago is still paired.
    pub fn is_paired(&self, state: &AppState, device_id: &str) -> Result<bool, String> {
        Ok(state.mobile_devices()?.iter().any(|device| device.id == device_id))
    }

    pub fn accept_request_nonce(
        &self,
        device_id: &str,
        nonce: &str,
        timestamp: i64,
    ) -> Result<bool, String> {
        let now = now_millis();
        let age = now
            .checked_sub(timestamp)
            .and_then(i64::checked_abs)
            .unwrap_or(i64::MAX);
        if age > REQUEST_TTL_MS || nonce.len() < 16 || nonce.len() > 128 {
            return Ok(false);
        }
        let mut nonces = self
            .request_nonces
            .lock()
            .map_err(|_| "Não foi possível validar a solicitação mobile".to_string())?;
        // A phone whose clock is ahead signs times in the future, which stay valid for twice as long.
        nonces.retain(|_, seen_at| now.saturating_sub(*seen_at) <= 2 * REQUEST_TTL_MS);
        Ok(nonces.insert(format!("{device_id}:{nonce}"), now).is_none())
    }

    pub fn devices(&self, state: &AppState) -> Result<Vec<PairedDevice>, String> {
        state.mobile_devices()
    }

    pub fn revoke(&self, state: &AppState, id: &str) -> Result<bool, String> {
        state.revoke_mobile_device(id)
    }

    pub fn set_scopes(
        &self,
        state: &AppState,
        id: &str,
        mut scopes: Vec<MobileScope>,
    ) -> Result<bool, String> {
        if !scopes.contains(&MobileScope::Monitor) {
            scopes.insert(0, MobileScope::Monitor);
        }
        scopes.sort_by_key(|scope| match scope {
            MobileScope::Monitor => 0,
            MobileScope::Prompt => 1,
            MobileScope::Approve => 2,
            MobileScope::Terminate => 3,
        });
        scopes.dedup();
        state.set_mobile_device_scopes(id, &scopes)
    }
}

pub fn relay_pairing_secret(code: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"lume-mobile-relay-pair-v1:");
    hasher.update(code.as_bytes());
    URL_SAFE_NO_PAD.encode(hasher.finalize())
}

pub fn relay_public_key_fingerprint(public_key: &str) -> Result<String, String> {
    let decoded = URL_SAFE_NO_PAD
        .decode(public_key.trim())
        .map_err(|_| "Chave pública do Relay inválida".to_string())?;
    if decoded.len() != 32 {
        return Err("Chave pública do Relay inválida".to_string());
    }
    Ok(Sha256::digest(&decoded)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn random_secret(bytes: usize) -> Result<String, String> {
    let mut value = vec![0_u8; bytes];
    getrandom::getrandom(&mut value).map_err(|error| error.to_string())?;
    Ok(URL_SAFE_NO_PAD.encode(value))
}

fn digest(value: &str) -> [u8; 32] {
    Sha256::digest(value.as_bytes()).into()
}

fn hex_digest(value: &str) -> String {
    digest(value)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn decode_hex_key(value: &str) -> Result<[u8; 32], String> {
    if value.len() != 64 {
        return Err("Credencial mobile inválida".into());
    }
    let mut key = [0_u8; 32];
    for (index, chunk) in value.as_bytes().chunks_exact(2).enumerate() {
        let text = std::str::from_utf8(chunk).map_err(|_| "Credencial mobile inválida")?;
        key[index] =
            u8::from_str_radix(text, 16).map_err(|_| "Credencial mobile inválida".to_string())?;
    }
    Ok(key)
}

fn encode_query_value(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (byte as char).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn gateway() -> MobileGateway {
        let gateway = MobileGateway::default();
        gateway.set_pairing_base_url("https://127.0.0.1:43122".into());
        gateway.set_desktop_id("desktop-test-id".into());
        gateway
    }

    #[test]
    fn pairing_code_is_single_use_and_token_is_authenticatable() {
        let state = AppState::new(Path::new(":memory:")).expect("estado");
        let gateway = gateway();
        let offer = gateway.begin_pairing().expect("oferta");
        let credentials = gateway
            .complete_pairing(&state, &offer.code, "Telefone")
            .expect("pareamento");

        assert!(!credentials.token.is_empty());
        assert_eq!(credentials.desktop_id, "desktop-test-id");
        assert_eq!(credentials.device.scopes, vec![MobileScope::Monitor]);
        assert!(gateway
            .authenticate(&state, &credentials.token)
            .expect("autenticação")
            .is_some());
        assert!(gateway
            .complete_pairing(&state, &offer.code, "Outro")
            .is_err());
    }

    #[test]
    fn a_request_from_a_phone_whose_clock_is_ahead_cannot_be_sent_again() {
        let gateway = gateway();
        let nonce = "0123456789abcdef-ahead";
        assert!(gateway.accept_request_nonce("phone", nonce, now_millis() + 55_000).unwrap());
        // 61 seconds later the request is still recent by its own time, but it was already used.
        for seen in gateway.request_nonces.lock().unwrap().values_mut() {
            *seen -= 61_000;
        }
        assert!(!gateway.accept_request_nonce("phone", nonce, now_millis() - 6_000).unwrap());
        for seen in gateway.request_nonces.lock().unwrap().values_mut() {
            *seen -= 121_000;
        }
        gateway.accept_request_nonce("phone", "another-nonce-0123456789", now_millis()).unwrap();
        assert_eq!(gateway.request_nonces.lock().unwrap().len(), 1, "old ones are still forgotten");
    }

    #[test]
    fn encrypted_failures_expire_only_the_matching_offer() {
        let gateway = gateway();
        gateway.begin_pairing().unwrap();
        let old_key = gateway.active_pairing_key().unwrap();
        gateway.begin_pairing().unwrap();
        let current_key = gateway.active_pairing_key().unwrap();
        for _ in 0..MAX_PAIRING_ATTEMPTS {
            gateway.record_failed_encrypted_pairing(&old_key).unwrap();
        }
        assert!(
            gateway.active_pairing_key().is_ok(),
            "an old request must not invalidate a new QR code"
        );
        for _ in 0..MAX_PAIRING_ATTEMPTS - 1 {
            gateway
                .record_failed_encrypted_pairing(&current_key)
                .unwrap();
        }
        assert!(gateway.active_pairing_key().is_ok());
        gateway
            .record_failed_encrypted_pairing(&current_key)
            .unwrap();
        assert!(gateway.active_pairing_key().is_err());
    }

    #[test]
    fn pairing_offer_lasts_five_minutes() {
        let gateway = gateway();
        let started_at = now_millis();
        let offer = gateway.begin_pairing().expect("oferta");

        assert!(offer.expires_at - started_at >= 5 * 60 * 1_000);
        assert!(offer
            .payload
            .starts_with("https://lume-agents.github.io/Lume/#"));
        assert!(offer
            .payload
            .contains("gateway=https%3A%2F%2F127.0.0.1%3A43122"));
        assert!(!offer.payload.contains("desktopId="));
        assert_eq!(offer.desktop_id, "desktop-test-id");
    }

    #[test]
    fn local_pairing_offer_opens_the_local_mobile_shell() {
        let gateway = MobileGateway::default();
        gateway.set_pairing_base_url("http://192.168.1.50:43124".into());
        gateway.set_desktop_id("desktop-test-id".into());

        let offer = gateway.begin_pairing().expect("oferta");

        assert!(offer.payload.starts_with("http://192.168.1.50:43124/#"));
        assert!(offer
            .payload
            .contains("gateway=http%3A%2F%2F192.168.1.50%3A43124"));
    }

    #[test]
    fn revoked_token_stops_authenticating() {
        let state = AppState::new(Path::new(":memory:")).expect("estado");
        let gateway = gateway();
        let offer = gateway.begin_pairing().expect("oferta");
        let credentials = gateway
            .complete_pairing(&state, &offer.code, "Telefone")
            .expect("pareamento");

        assert!(gateway
            .revoke(&state, &credentials.device.id)
            .expect("revogação"));
        assert!(gateway
            .authenticate(&state, &credentials.token)
            .expect("autenticação")
            .is_none());
    }

    #[test]
    fn device_scopes_are_granted_only_by_the_desktop() {
        let state = AppState::new(Path::new(":memory:")).expect("estado");
        let gateway = gateway();
        let offer = gateway.begin_pairing().expect("oferta");
        let credentials = gateway
            .complete_pairing(&state, &offer.code, "Telefone")
            .expect("pareamento");

        assert!(gateway
            .set_scopes(
                &state,
                &credentials.device.id,
                vec![MobileScope::Prompt, MobileScope::Terminate],
            )
            .expect("escopos"));
        let device = gateway
            .authenticate(&state, &credentials.token)
            .expect("autenticação")
            .expect("dispositivo");
        assert_eq!(
            device.scopes,
            vec![
                MobileScope::Monitor,
                MobileScope::Prompt,
                MobileScope::Terminate,
            ]
        );
    }
}
